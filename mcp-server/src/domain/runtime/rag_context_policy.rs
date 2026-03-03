use std::collections::HashSet;

use super::{
    context_budget_policy::{
        RuntimeOrgLevel, RuntimeStage, resolve_org_level, resolve_runtime_stage,
        runtime_context_budget,
    },
    entities::WorkTask,
};

pub fn normalize_stage_for_rag(stage: &str) -> Option<&'static str> {
    resolve_runtime_stage(stage).rag_stage()
}

pub fn build_rag_query_for_stage(task: &WorkTask, role: &str, stage: &str) -> String {
    let budget = runtime_context_budget(role, stage);
    let role_kind = resolve_org_level(role);
    let stage_kind = resolve_runtime_stage(stage);
    let task_domain = infer_task_domain(task);
    let patterns = role_stage_query_patterns(role_kind, stage_kind);
    let templates = patterns.map(|pattern| {
        pattern
            .query_template
            .replace("{task_domain}", task_domain.as_str())
    });
    let title = task.title.trim();
    let goal = task
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(title);
    let dod = compact_terms(&task.dod, 3);
    let target_files = compact_terms(&task.target_files, 2);
    let verification = compact_terms(&task.verification_commands, 2);
    let non_goals = compact_terms(&task.non_goals, 2);
    let base = if target_files.is_empty() && verification.is_empty() && non_goals.is_empty() {
        format!(
            "{} | {} | {} | task={} | goal={} | dod={}",
            templates[0], templates[1], templates[2], title, goal, dod
        )
    } else {
        format!(
            "{} | {} | {} | task={} | goal={} | dod={} | target-files={} | verification={} | non-goals={}",
            templates[0],
            templates[1],
            templates[2],
            title,
            goal,
            dod,
            target_files,
            verification,
            non_goals
        )
    };
    truncate_with_ellipsis(base.trim(), budget.rag_query_max_chars)
}

pub fn recommended_rag_top_k_for_stage(role: &str, stage: &str) -> usize {
    let role_kind = resolve_org_level(role);
    let stage_kind = resolve_runtime_stage(stage);
    role_stage_query_patterns(role_kind, stage_kind)
        .iter()
        .map(|pattern| pattern.top_k)
        .max()
        .unwrap_or(3)
}

#[derive(Debug, Clone, Copy)]
struct RagQueryPattern {
    query_template: &'static str,
    top_k: usize,
}

fn role_stage_query_patterns(role: RuntimeOrgLevel, stage: RuntimeStage) -> [RagQueryPattern; 3] {
    match (role, stage) {
        (RuntimeOrgLevel::Chief, RuntimeStage::Plan) => [
            RagQueryPattern {
                query_template: "Chief 에이전트의 PLAN 단계 의사결정 범위와 위임 권한은?",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "CEO 지시를 Chief 수준의 목표로 분해하는 기준과 절차",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "Lead/Member 에이전트 역할 배정 기준과 탄력 운영 규칙",
                top_k: 4,
            },
        ],
        (RuntimeOrgLevel::Chief, RuntimeStage::Work) => [
            RagQueryPattern {
                query_template: "Chief가 Lead에게 작업을 위임하는 절차와 핸드오프 규칙",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "에이전트 작업 진행 상황 추적 및 에스컬레이션 기준",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "Chief 권한 내 승인 가능 범위와 CEO 보고 기준",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Chief, RuntimeStage::Review) => [
            RagQueryPattern {
                query_template: "작업 완료 조건(DoD)과 Chief 수준 품질 검증 기준",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "CEO 보고 형식과 에스컬레이션 트리거 조건",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "에이전트 간 의사결정 충돌 시 해소 우선순위 기준",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Chief, RuntimeStage::Compound | RuntimeStage::CycleEnd) => [
            RagQueryPattern {
                query_template: "유사한 목표를 과거에 어떻게 달성했는가? 재사용 가능한 패턴",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "이전 리뷰 단계의 개선 필요 사항과 다음 사이클 반영 포인트",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "Knowledge Base 갱신이 필요한 조건과 절차",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Lead, RuntimeStage::Plan) => [
            RagQueryPattern {
                query_template: "Lead 에이전트의 작업 권한 범위와 Member 배정 기준",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "Member 에이전트 역할별 작업 분해 및 인풋/아웃풋 계약",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "Lead와 Member 에이전트 간 소통 규칙과 기록 방법",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Lead, RuntimeStage::Work) => [
            RagQueryPattern {
                query_template: "현재 작업 도메인의 기술 아키텍처와 구현 지침",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "작업 블로커 해소 절차와 에스컬레이션 기준",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "여러 Member 간 작업 의존성 조율 방법",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Lead, RuntimeStage::Review) => [
            RagQueryPattern {
                query_template: "Member 작업 완료 조건(DoD) 검증 체크리스트",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "여러 Member 결과물을 통합하는 방법과 충돌 해소",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "Chief에게 작업 결과 보고하는 형식과 포함 내용",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Lead, RuntimeStage::Compound | RuntimeStage::CycleEnd) => [
            RagQueryPattern {
                query_template: "이번 작업에서 발견한 솔루션 패턴 기록 방법",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "이번 작업 유형과 유사한 과거 성공 사례",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "팀 회고 기록 형식과 개선점 문서화 방법",
                top_k: 2,
            },
        ],
        (RuntimeOrgLevel::Member, RuntimeStage::Plan) => [
            RagQueryPattern {
                query_template: "내 역할의 구체적 책임, 인풋/아웃풋 계약, 핸드오프 규칙",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "이 작업에 필요한 기술 스택, 아키텍처, 코딩 규칙",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "이 역할의 작업 완료 조건(DoD)과 품질 기준",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Member, RuntimeStage::Work) => [
            RagQueryPattern {
                query_template: "{task_domain} 구현 지침, 패턴, 예시",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "이 구현에 적용해야 할 보안 규칙과 제약 사항",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "이 문제 유형과 유사한 과거 솔루션",
                top_k: 4,
            },
        ],
        (RuntimeOrgLevel::Member, RuntimeStage::Review) => [
            RagQueryPattern {
                query_template: "내 역할의 작업 결과물 자기 검토 체크리스트",
                top_k: 2,
            },
            RagQueryPattern {
                query_template: "이 작업의 테스트 방법, 검증 기준, 테스트 유형",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "Lead에게 결과물 핸드오프하는 형식과 포함 정보",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Member, RuntimeStage::Compound | RuntimeStage::CycleEnd) => [
            RagQueryPattern {
                query_template: "개인 솔루션 패턴을 KB에 기록하는 형식",
                top_k: 2,
            },
            RagQueryPattern {
                query_template: "이전 작업 실패 사례와 개선 방법",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "내 역할의 작업 효율을 높이는 기존 개선 제안",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Chief, RuntimeStage::AdditionalWork) => [
            RagQueryPattern {
                query_template: "Chief가 Lead에게 작업을 위임하는 절차와 핸드오프 규칙",
                top_k: 4,
            },
            RagQueryPattern {
                query_template: "에이전트 작업 진행 상황 추적 및 에스컬레이션 기준",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "Chief 권한 내 승인 가능 범위와 CEO 보고 기준",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Lead, RuntimeStage::AdditionalWork) => [
            RagQueryPattern {
                query_template: "현재 작업 도메인의 기술 아키텍처와 구현 지침",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "작업 블로커 해소 절차와 에스컬레이션 기준",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "여러 Member 간 작업 의존성 조율 방법",
                top_k: 3,
            },
        ],
        (RuntimeOrgLevel::Member, RuntimeStage::AdditionalWork) => [
            RagQueryPattern {
                query_template: "{task_domain} 구현 지침, 패턴, 예시",
                top_k: 5,
            },
            RagQueryPattern {
                query_template: "이 구현에 적용해야 할 보안 규칙과 제약 사항",
                top_k: 3,
            },
            RagQueryPattern {
                query_template: "이 문제 유형과 유사한 과거 솔루션",
                top_k: 4,
            },
        ],
    }
}

fn infer_task_domain(task: &WorkTask) -> String {
    let mut context = String::new();
    context.push_str(task.title.as_str());
    if !task.dod.is_empty() {
        context.push(' ');
        context.push_str(task.dod.join(" ").as_str());
    }
    if !task.target_files.is_empty() {
        context.push(' ');
        context.push_str(task.target_files.join(" ").as_str());
    }
    if !task.verification_commands.is_empty() {
        context.push(' ');
        context.push_str(task.verification_commands.join(" ").as_str());
    }

    let normalized = context.to_lowercase();
    if contains_any_keyword(
        &normalized,
        &[
            "rag",
            "retrieval",
            "embedding",
            "bm25",
            "vector",
            "search",
            "knowledge-base",
            "knowledge base",
            "index",
            "chroma",
        ],
    ) {
        return "RAG/검색".to_string();
    }
    if contains_any_keyword(
        &normalized,
        &[
            "web/src",
            "frontend",
            "react",
            "tsx",
            "css",
            "dashboard",
            "ui",
            "ux",
            "화면",
            "프론트",
        ],
    ) {
        return "프론트엔드".to_string();
    }
    if contains_any_keyword(
        &normalized,
        &[
            "mcp-server/src",
            ".rs",
            "backend",
            "rust",
            "runtime",
            "api",
            "server",
            "백엔드",
        ],
    ) {
        return "백엔드".to_string();
    }
    if contains_any_keyword(
        &normalized,
        &[
            "governance",
            "charter",
            "approval",
            "policy",
            "운영",
            "거버넌스",
            "승인",
            "정책",
        ],
    ) {
        return "운영/거버넌스".to_string();
    }

    "현재 작업".to_string()
}

fn contains_any_keyword(haystack: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|keyword| haystack.contains(keyword))
}

pub fn compact_multiline_context(raw: &str, max_lines: usize, max_line_chars: usize) -> String {
    if max_lines == 0 || max_line_chars == 0 {
        return String::new();
    }

    let mut seen = HashSet::<String>::new();
    let mut lines = Vec::<String>::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || is_rag_metadata_line(trimmed) {
            continue;
        }

        let normalized = trimmed
            .trim_start_matches(|ch: char| {
                ch.is_ascii_digit() || ch == '.' || ch == ')' || ch == '-' || ch == '•' || ch == ' '
            })
            .trim();
        if normalized.is_empty() || is_rag_metadata_line(normalized) {
            continue;
        }

        let compacted = truncate_with_ellipsis(normalized, max_line_chars);
        if !seen.insert(compacted.to_lowercase()) {
            continue;
        }

        lines.push(compacted);
        if lines.len() >= max_lines {
            break;
        }
    }

    lines.join("\n")
}

pub fn extract_rag_hint_line(rag_excerpt: &str, max_chars: usize) -> Option<String> {
    let preferred = rag_excerpt
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .find(|line| {
            !line.starts_with("RRF:")
                && !line.starts_with('[')
                && !line
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit())
        })
        .or_else(|| {
            rag_excerpt
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
        })?;

    let normalized = preferred
        .trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.' || ch == ' ')
        .trim();
    if normalized.is_empty() {
        return None;
    }

    Some(truncate_with_ellipsis(normalized, max_chars))
}

pub fn truncate_with_ellipsis(value: &str, max_len: usize) -> String {
    if value.chars().count() <= max_len {
        return value.to_string();
    }
    if max_len <= 3 {
        return value.chars().take(max_len).collect();
    }
    let keep = max_len - 3;
    let mut truncated = value.chars().take(keep).collect::<String>();
    truncated.push_str("...");
    truncated
}

fn is_rag_metadata_line(line: &str) -> bool {
    line.starts_with("검색:")
        || line.starts_with("역할:")
        || line.starts_with("단계:")
        || line.starts_with("도메인:")
        || line.starts_with("RRF:")
        || line.starts_with("[")
}

fn compact_terms(lines: &[String], max_items: usize) -> String {
    let mut seen = HashSet::<String>::new();
    let mut compacted = Vec::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let dedupe_key = trimmed.to_ascii_lowercase();
        if !seen.insert(dedupe_key) {
            continue;
        }

        compacted.push(trimmed.to_string());
        if compacted.len() >= max_items {
            break;
        }
    }

    compacted.join(" ")
}

#[cfg(test)]
mod tests {
    use super::{
        build_rag_query_for_stage, compact_multiline_context, extract_rag_hint_line,
        normalize_stage_for_rag, recommended_rag_top_k_for_stage, truncate_with_ellipsis,
    };
    use crate::domain::runtime::{
        context_budget_policy::runtime_context_budget, entities::WorkTask,
    };

    fn sample_task(title: &str, dod: Vec<&str>) -> WorkTask {
        WorkTask {
            work_id: "work-1".to_string(),
            title: title.to_string(),
            dod: dod.into_iter().map(str::to_string).collect(),
            goal: None,
            target_files: Vec::new(),
            verification_commands: Vec::new(),
            non_goals: Vec::new(),
            work_execution_mode: None,
            assignee: "lead".to_string(),
            status: "working".to_string(),
            directive_id: None,
            risk_level: None,
            due_by: None,
            execution_mode: None,
        }
    }

    #[test]
    fn context_profile_scales_by_role() {
        let chief = runtime_context_budget("chief", "PLAN");
        let member = runtime_context_budget("member", "WORK");

        assert!(chief.rag_context_max_chars > member.rag_context_max_chars);
        assert!(chief.llm_guideline_max_chars > member.llm_guideline_max_chars);
    }

    #[test]
    fn build_rag_query_compacts_dod_and_applies_profile_limit() {
        let task = sample_task(
            "refactor runtime orchestrator",
            vec![
                "",
                "  split modules  ",
                "split modules",
                "add tests",
                "ship docs",
                "validate logs",
            ],
        );
        let query = build_rag_query_for_stage(&task, "lead", "WORK");

        assert!(query.contains("현재 작업 도메인의 기술 아키텍처와 구현 지침"));
        assert!(query.contains("작업 블로커 해소 절차와 에스컬레이션 기준"));
        assert!(query.contains("여러 Member 간 작업 의존성 조율 방법"));
        assert!(query.contains("task=refactor runtime orchestrator"));
        assert!(query.contains("dod=split modules add tests ship docs"));
        assert!(!query.contains("validate logs"));
    }

    #[test]
    fn compact_multiline_context_drops_metadata_and_deduplicates() {
        let raw = "검색: query\nRRF: 0.99\n1. 핵심 내용\n핵심 내용\n보조 내용";
        let compacted = compact_multiline_context(raw, 4, 40);

        assert_eq!(compacted, "핵심 내용\n보조 내용");
    }

    #[test]
    fn extract_hint_prioritizes_content_lines() {
        let excerpt = "RRF: 0.99\n1. metadata\n실행 가능한 핵심 힌트입니다.";
        let hint = extract_rag_hint_line(excerpt, 40);

        assert_eq!(hint.as_deref(), Some("실행 가능한 핵심 힌트입니다."));
    }

    #[test]
    fn truncate_with_ellipsis_handles_short_max() {
        assert_eq!(truncate_with_ellipsis("abcdef", 3), "abc");
    }

    #[test]
    fn normalize_stage_for_rag_accepts_noisy_case() {
        assert_eq!(normalize_stage_for_rag(" plan "), Some("plan"));
        assert_eq!(normalize_stage_for_rag("Additional-Work"), None);
    }

    #[test]
    fn member_work_query_replaces_task_domain_placeholder() {
        let mut task = sample_task("runtime orchestrator bugfix", vec!["apply fix"]);
        task.target_files =
            vec!["mcp-server/src/application/usecases/runtime_control.rs".to_string()];
        let query = build_rag_query_for_stage(&task, "member", "WORK");

        assert!(query.contains("백엔드 구현 지침, 패턴, 예시"));
        assert!(!query.contains("{task_domain}"));
    }

    #[test]
    fn recommended_top_k_follows_query_pattern_catalog() {
        assert_eq!(recommended_rag_top_k_for_stage("chief", "PLAN"), 5);
        assert_eq!(recommended_rag_top_k_for_stage("member", "REVIEW"), 4);
        assert_eq!(recommended_rag_top_k_for_stage("lead", "COMPOUND"), 5);
    }
}
