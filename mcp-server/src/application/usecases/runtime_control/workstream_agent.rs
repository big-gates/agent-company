use std::{collections::HashSet, path::Path};

use chrono::Utc;
use tokio::sync::broadcast;

use crate::application::ports::outbound::{RuntimePaths, RuntimeRepository, RuntimeUserAgent};

use super::{WsPushEvent, push_log_message};

// ──────────────────────────────────────────────────────────────────────────────
// 공개 진입점
// ──────────────────────────────────────────────────────────────────────────────

/// WORK 단계 시작 전, chief의 execution-plan.md에 명시된 Workstream Owner role을
/// agents 목록과 대조한다. 미등록 role은 다음 순서로 에이전트를 자동 생성한다:
///   1. `.agentCompany/knowledge-base/agents/roles/{role}.md` 존재 → 해당 내용 사용
///   2. 없으면 `role-template.md` 기반으로 role doc 생성 후 사용
///
/// 생성된 에이전트는 agents 메모리 목록에 추가되고 agents.json에 영구 저장된다.
pub(super) async fn ensure_work_agents_from_plan(
    paths: &RuntimePaths,
    active_work_id: &str,
    agents: &mut Vec<RuntimeUserAgent>,
    workdir_key: &str,
    push_tx: &broadcast::Sender<WsPushEvent>,
    repository: &dyn RuntimeRepository,
) -> HashSet<String> {
    // 1. plan/ 디렉토리에서 execution-plan.md 탐색
    let plan_dir = paths
        .company_dir
        .join("work")
        .join(active_work_id)
        .join("plan");
    let Some(plan_content) = read_execution_plan(&plan_dir).await else {
        return HashSet::new();
    };

    // 2. Workstream 테이블에서 Owner role 추출
    let required_roles = parse_workstream_owners(&plan_content)
        .into_iter()
        .map(|raw| normalise_role_name(&raw))
        .filter(|role| !role.is_empty())
        .collect::<Vec<_>>();
    let required_role_set: HashSet<String> = required_roles.iter().cloned().collect();
    if required_roles.is_empty() {
        return required_role_set;
    }

    // 3. 기존 role_name 집합
    let existing_roles: std::collections::HashSet<String> =
        agents.iter().map(|a| a.role_name.to_lowercase()).collect();

    // 4. reports_to 기본값 결정 (lead 우선, 없으면 chief)
    let chief_id = agents
        .iter()
        .find(|a| a.org_level == "chief")
        .map(|a| a.id.clone());
    let existing_lead_id = agents
        .iter()
        .find(|a| a.org_level == "lead")
        .map(|a| a.id.clone());
    let Some(parent_id) = existing_lead_id.clone().or_else(|| chief_id.clone()) else {
        return required_role_set;
    };

    // 5. 신규 에이전트에 사용할 type (chief 제외 기존 에이전트에서 상속)
    let default_type = agents
        .iter()
        .find(|a| a.org_level != "chief")
        .or_else(|| agents.first())
        .map(|a| a.r#type.clone())
        .unwrap_or_else(|| "claude".to_string());

    let kb_roles_dir = paths
        .company_dir
        .join("knowledge-base")
        .join("agents")
        .join("roles");

    let mut newly_created: Vec<RuntimeUserAgent> = Vec::new();

    // 6. AUTO-LEAD: 워크스트림이 2개 이상이지만 lead가 없으면 delivery-lead 자동 생성.
    //    멤버들은 이 lead에게 reporting하므로 올바른 계층(chief→lead→members)이 형성된다.
    let effective_member_parent_id =
        if required_roles.len() >= 2 && existing_lead_id.is_none() {
            let lead_id = uuid::Uuid::new_v4().to_string();
            let lead_agent = RuntimeUserAgent {
                id: lead_id.clone(),
                r#type: default_type.clone(),
                display_name: "Tech Lead (auto)".to_string(),
                persona_summary:
                    "워크스트림 분할·멤버 위임을 담당하는 자동 생성 lead".to_string(),
                org_level: "lead".to_string(),
                role_name: "delivery-lead".to_string(),
                primary_goal:
                    "execution-plan.md를 기반으로 work-breakdown.md를 작성하고 각 멤버에게 파일 범위를 위임한다."
                        .to_string(),
                reports_to: chief_id.clone(),
                created_at: Utc::now().to_rfc3339(),
                tone: None,
                strengths: vec![],
                limitations: vec![],
                primary_kpis: vec![],
            };
            push_log_message(
                push_tx,
                workdir_key,
                "stdout",
                &format!(
                    "[work-agent-provisioner] 워크스트림 {}개 감지 → lead 없음 \
→ delivery-lead 자동 생성 (id={} type={} reportsTo={})",
                    required_roles.len(),
                    lead_id,
                    default_type,
                    chief_id.as_deref().unwrap_or("none")
                ),
            );
            newly_created.push(lead_agent);
            lead_id
        } else {
            parent_id.clone()
        };

    for role_name in &required_roles {
        let role_name = role_name.to_string();

        // delivery-lead / chief 계열은 이미 별도 에이전트로 처리됨
        if role_name.contains("lead") || role_name.contains("chief") {
            continue;
        }
        if existing_roles.contains(&role_name) {
            continue;
        }
        // 이번 루프에서 이미 생성한 role 중복 방지
        if newly_created.iter().any(|a| a.role_name == role_name) {
            continue;
        }

        let profile = load_role_profile(&kb_roles_dir, &role_name).await;

        // member 이외 org_level이 파싱되면 skip
        if profile.org_level != "member" {
            continue;
        }

        let new_agent = RuntimeUserAgent {
            id: uuid::Uuid::new_v4().to_string(),
            r#type: default_type.clone(),
            display_name: format!("{} (auto)", profile.display_name),
            persona_summary: profile.persona_summary.clone(),
            org_level: profile.org_level.clone(),
            role_name: role_name.clone(),
            primary_goal: profile.primary_goal.clone(),
            reports_to: Some(effective_member_parent_id.clone()),
            created_at: Utc::now().to_rfc3339(),
            tone: None,
            strengths: vec![],
            limitations: vec![],
            primary_kpis: vec![],
        };

        let log_msg = format!(
            "[work-agent-provisioner] 미등록 role '{}' → 에이전트 자동 생성 (id={} type={} reportsTo={})",
            role_name, new_agent.id, new_agent.r#type, effective_member_parent_id
        );
        push_log_message(push_tx, workdir_key, "stdout", &log_msg);

        newly_created.push(new_agent);
    }

    if newly_created.is_empty() {
        return required_role_set;
    }

    // 6. 메모리 목록 업데이트
    agents.extend(newly_created.clone());

    // 7. agents.json 영구 저장
    let Ok(mut user_agents) = repository.read_user_agents().await else {
        return required_role_set;
    };
    let bucket = user_agents
        .workdirs
        .entry(workdir_key.to_string())
        .or_default();
    for new_agent in &newly_created {
        if !bucket.iter().any(|a| a.role_name == new_agent.role_name) {
            bucket.push(new_agent.clone());
        }
    }
    let _ = repository.write_user_agents(&user_agents).await;

    required_role_set
}

// ──────────────────────────────────────────────────────────────────────────────
// 내부 헬퍼
// ──────────────────────────────────────────────────────────────────────────────

/// plan/ 디렉토리의 첫 번째 하위 폴더에서 execution-plan.md를 읽는다.
async fn read_execution_plan(plan_dir: &Path) -> Option<String> {
    let mut dir = tokio::fs::read_dir(plan_dir).await.ok()?;
    while let Ok(Some(entry)) = dir.next_entry().await {
        let sub = entry.path();
        if !sub.is_dir() {
            continue;
        }
        let plan_file = sub.join("execution-plan.md");
        if let Ok(content) = tokio::fs::read_to_string(&plan_file).await {
            return Some(content);
        }
    }
    None
}

/// execution-plan.md의 Workstream 테이블 Owner 열 값을 추출한다.
/// 테이블 형식: `| Workstream | Owner | ... |`
fn parse_workstream_owners(content: &str) -> Vec<String> {
    let mut roles = Vec::new();
    let mut in_table = false;
    let mut owner_col_idx: Option<usize> = None;
    let mut saw_divider = false;

    let mut push_owner_roles = |raw_owner: &str| {
        for role in split_owner_roles(raw_owner) {
            let normalized = normalise_role_name(&role);
            if !normalized.is_empty() {
                roles.push(normalized);
            }
        }
    };

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(raw_owner) = extract_owner_line_value(trimmed) {
            push_owner_roles(raw_owner);
        }

        if !in_table {
            // Workstream 테이블 헤더 감지
            if trimmed.starts_with('|')
                && trimmed.to_lowercase().contains("workstream")
                && trimmed.contains('|')
            {
                let headers = parse_markdown_table_cells(trimmed);
                owner_col_idx = headers
                    .iter()
                    .position(|cell| cell.trim().eq_ignore_ascii_case("owner"))
                    .or_else(|| {
                        headers
                            .iter()
                            .position(|cell| cell.to_lowercase().contains("owner"))
                    });
                in_table = true;
                saw_divider = false;
                continue;
            }
            continue;
        }

        if !trimmed.starts_with('|') {
            in_table = false;
            owner_col_idx = None;
            saw_divider = false;
            continue;
        }

        if is_markdown_table_divider(trimmed) {
            saw_divider = true;
            continue;
        }

        if !saw_divider {
            continue;
        }

        let cols = parse_markdown_table_cells(trimmed);
        let idx = owner_col_idx.unwrap_or(1);
        if idx < cols.len() {
            let owner = cols[idx].trim();
            if !owner.is_empty() && !owner.starts_with('-') {
                push_owner_roles(owner);
            }
        }
    }

    roles.dedup();
    roles
}

fn extract_owner_line_value(line: &str) -> Option<&str> {
    let compact = line
        .trim_start()
        .trim_start_matches(|ch: char| ch == '-' || ch == '*' || ch == '+' || ch.is_whitespace())
        .trim_start();
    let (label, value) = compact.split_once(':')?;
    if !label.trim().eq_ignore_ascii_case("owner") {
        return None;
    }
    Some(value.trim())
}

fn parse_markdown_table_cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn is_markdown_table_divider(line: &str) -> bool {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .all(|cell| {
            cell.trim()
                .chars()
                .all(|ch| ch == '-' || ch == ':' || ch == ' ')
        })
}

fn split_owner_roles(raw_owner: &str) -> Vec<String> {
    raw_owner
        .replace('`', " ")
        .replace("·", ",")
        .replace('/', ",")
        .split(',')
        .map(|token| token.trim())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_string())
        .collect()
}

/// knowledge-base/agents/roles/{role}.md 를 읽어 RoleProfile을 반환한다.
/// 파일이 없으면 role-template.md 기반으로 role doc를 생성(KB에 저장)하고 반환한다.
async fn load_role_profile(kb_roles_dir: &Path, role_name: &str) -> RoleProfile {
    let role_file = kb_roles_dir.join(format!("{}.md", role_name));

    if let Ok(content) = tokio::fs::read_to_string(&role_file).await {
        return parse_role_doc(&content, role_name);
    }

    // role doc가 없으면 template 기반으로 scaffold
    scaffold_role_doc(role_name, kb_roles_dir).await
}

fn parse_role_doc(content: &str, role_name: &str) -> RoleProfile {
    let mut org_level = "member".to_string();
    let mut responsibilities: Vec<String> = Vec::new();
    let mut in_org = false;
    let mut in_resp = false;

    for line in content.lines() {
        let trimmed = line.trim();

        if trimmed == "## Org Level" {
            in_org = true;
            in_resp = false;
            continue;
        }
        if trimmed == "## Responsibilities" {
            in_resp = true;
            in_org = false;
            continue;
        }
        if trimmed.starts_with("## ") {
            in_org = false;
            in_resp = false;
            continue;
        }

        if in_org && trimmed.starts_with('`') {
            let raw = trimmed.trim_matches('`').trim().to_lowercase();
            if raw.contains("chief") {
                org_level = "chief".to_string();
            } else if raw.contains("lead") {
                org_level = "lead".to_string();
            } else {
                org_level = "member".to_string();
            }
            in_org = false;
        }

        if in_resp && trimmed.starts_with("- ") {
            responsibilities.push(trimmed.trim_start_matches("- ").to_string());
        }
    }

    let persona_summary = responsibilities
        .first()
        .cloned()
        .unwrap_or_else(|| format!("{} 역할 수행", role_name));
    let primary_goal = if responsibilities.is_empty() {
        format!("chief/lead 지시에 따라 {} 담당 범위를 구현한다.", role_name)
    } else {
        responsibilities.join("; ")
    };

    RoleProfile {
        display_name: role_name_to_display(role_name),
        org_level,
        persona_summary,
        primary_goal,
    }
}

/// role doc가 없는 경우 role-template.md 구조를 기반으로 기본 내용을 생성하고 KB에 저장한다.
async fn scaffold_role_doc(role_name: &str, kb_roles_dir: &Path) -> RoleProfile {
    let display_name = role_name_to_display(role_name);
    let content = format!(
        "# {role_name}\n\n\
## Role Name\n\n\
`{role_name}`\n\n\
## Org Level\n\n\
`member`\n\n\
## Responsibilities\n\n\
- {display_name} 역할 수행\n\
- chief/lead 지시에 따른 실행\n\n\
## Decision Scope\n\n\
- 단독 결정 가능: 세부 구현\n\
- 승인 필요: 범위 변경, 아키텍처 경계 수정\n\n\
## Input Contract\n\n\
- 입력 문서: lead의 work-breakdown.md\n\
- 선행 조건: 범위 및 DoD 승인 완료\n\n\
## Output Contract\n\n\
- 산출물: 담당 범위 구현 결과, 검증 로그\n\
- 완료 기준(DoD): 합의된 검증 명령 통과\n\n\
## Handoff Rules\n\n\
- 다음 담당: delivery-lead\n\
- 전달 필수 항목: 변경 파일 목록, 검증 결과, 남은 리스크\n",
        role_name = role_name,
        display_name = display_name,
    );

    let role_file = kb_roles_dir.join(format!("{}.md", role_name));
    let _ = tokio::fs::write(&role_file, &content).await;

    RoleProfile {
        display_name,
        org_level: "member".to_string(),
        persona_summary: format!("{} 역할 수행", role_name),
        primary_goal: format!("chief/lead 지시에 따라 {} 담당 범위를 구현한다.", role_name),
    }
}

/// role-name 문자열을 Display Name으로 변환한다. (kebab-case → Title Case)
fn role_name_to_display(role_name: &str) -> String {
    role_name
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// role 이름을 소문자 kebab-case로 정규화한다.
fn normalise_role_name(raw: &str) -> String {
    raw.trim()
        .trim_matches(|ch: char| {
            matches!(
                ch,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | '.' | ';' | ':'
            )
        })
        .replace('_', "-")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}

struct RoleProfile {
    display_name: String,
    org_level: String,
    persona_summary: String,
    primary_goal: String,
}

#[cfg(test)]
mod tests {
    use super::parse_workstream_owners;

    #[test]
    fn parse_workstream_owners_supports_bullet_owner_lines_with_multi_roles() {
        let content = r#"
### WS-D Dashboard 반영 경로 점검
- Owner: `dashboard-member`, `telemetry-member`
- Delegated by: `runtime-platform-lead`
"#;
        let roles = parse_workstream_owners(content);
        assert_eq!(
            roles,
            vec![
                "dashboard-member".to_string(),
                "telemetry-member".to_string()
            ]
        );
    }

    #[test]
    fn parse_workstream_owners_supports_markdown_table_owner_column() {
        let content = r#"
| Workstream | Owner | Delegated by | 상태 |
|---|---|---|---|
| WS-1 | `runtime-refactor-member` | `runtime-platform-lead` | 진행 |
| WS-2 | `dashboard-member`, `telemetry-member` | `runtime-platform-lead` | 진행 |
"#;
        let roles = parse_workstream_owners(content);
        assert_eq!(
            roles,
            vec![
                "runtime-refactor-member".to_string(),
                "dashboard-member".to_string(),
                "telemetry-member".to_string(),
            ]
        );
    }
}
