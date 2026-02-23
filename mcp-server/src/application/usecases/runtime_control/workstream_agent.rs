use std::path::Path;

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
/// 생성된 에이전트는 agents 메모리 목록에 추가되고 agents.json에 영구 저장된다.
pub(super) async fn ensure_work_agents_from_plan(
    paths: &RuntimePaths,
    active_work_id: &str,
    agents: &mut Vec<RuntimeUserAgent>,
    workdir_key: &str,
    push_tx: &broadcast::Sender<WsPushEvent>,
    repository: &dyn RuntimeRepository,
) {
    // 1. plan/ 디렉토리에서 execution-plan.md 탐색
    let plan_dir = paths
        .company_dir
        .join("work")
        .join(active_work_id)
        .join("plan");
    let Some(plan_content) = read_execution_plan(&plan_dir).await else {
        return;
    };

    // 2. Workstream 테이블에서 Owner role 추출
    let required_roles = parse_workstream_owners(&plan_content);
    if required_roles.is_empty() {
        return;
    }

    // 3. 기존 role_name 집합
    let existing_roles: std::collections::HashSet<String> =
        agents.iter().map(|a| a.role_name.to_lowercase()).collect();

    // 4. reports_to 기본값 결정 (lead 우선, 없으면 chief)
    let parent_id = agents
        .iter()
        .find(|a| a.org_level == "lead")
        .or_else(|| agents.iter().find(|a| a.org_level == "chief"))
        .map(|a| a.id.clone());
    let Some(parent_id) = parent_id else {
        return;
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

    for raw_role in &required_roles {
        let role_name = normalise_role_name(raw_role);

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
            reports_to: Some(parent_id.clone()),
            created_at: Utc::now().to_rfc3339(),
            tone: None,
            strengths: vec![],
            limitations: vec![],
            primary_kpis: vec![],
        };

        let log_msg = format!(
            "[work-agent-provisioner] 미등록 role '{}' → 에이전트 자동 생성 (id={} type={} reportsTo={})",
            role_name, new_agent.id, new_agent.r#type, parent_id
        );
        push_log_message(push_tx, workdir_key, "stdout", &log_msg);

        newly_created.push(new_agent);
    }

    if newly_created.is_empty() {
        return;
    }

    // 6. 메모리 목록 업데이트
    agents.extend(newly_created.clone());

    // 7. agents.json 영구 저장
    let Ok(mut user_agents) = repository.read_user_agents().await else {
        return;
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
    let mut header_done = false;

    for line in content.lines() {
        let trimmed = line.trim();

        if !in_table {
            // Workstream 테이블 헤더 감지
            if trimmed.starts_with('|')
                && trimmed.to_lowercase().contains("workstream")
                && trimmed.contains('|')
            {
                in_table = true;
                header_done = false;
                continue;
            }
        } else {
            if !trimmed.starts_with('|') {
                // 테이블 종료
                break;
            }
            // 구분선 행
            if trimmed.contains("---") {
                header_done = true;
                continue;
            }
            if !header_done {
                // 헤더 행 자체는 skip
                header_done = true;
                continue;
            }
            // 데이터 행: `| WS-N ... | owner-role | ... |`
            let cols: Vec<&str> = trimmed.split('|').collect();
            // split('|') 결과: ["", " WS-1 ... ", " owner-role ", " ... ", ""]
            // → index 2 가 Owner 열
            if cols.len() > 2 {
                let owner = cols[2].trim();
                if !owner.is_empty() && !owner.starts_with('-') {
                    roles.push(owner.to_string());
                }
            }
        }
    }

    roles.dedup();
    roles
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
        primary_goal: format!(
            "chief/lead 지시에 따라 {} 담당 범위를 구현한다.",
            role_name
        ),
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
    raw.trim().to_lowercase().replace(' ', "-")
}

struct RoleProfile {
    display_name: String,
    org_level: String,
    persona_summary: String,
    primary_goal: String,
}
