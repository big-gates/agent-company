use std::collections::HashSet;

use crate::application::{errors::ApplicationError, ports::outbound::RuntimeUserAgent};

use super::{organization_routing::sorted_agent_refs, resolve_runtime_agent};

const DOMAIN_TECH: &str = "tech";
const DOMAIN_PRODUCT: &str = "product";
const DOMAIN_DESIGN: &str = "design";
const DOMAIN_PLATFORM: &str = "platform";
const DOMAIN_BUSINESS: &str = "business";
const DOMAIN_GROWTH: &str = "growth";
const DOMAIN_DATA: &str = "data";
const DOMAIN_STRATEGY: &str = "strategy";

const STOP_WORDS: &[&str] = &[
    "a",
    "an",
    "and",
    "are",
    "as",
    "at",
    "be",
    "by",
    "for",
    "from",
    "in",
    "is",
    "it",
    "of",
    "on",
    "or",
    "that",
    "the",
    "to",
    "with",
    "this",
    "these",
    "those",
    "please",
    "ceo",
    "chief",
    "orchestrator",
    "agent",
    "company",
    "그리고",
    "그런데",
    "관련",
    "내용",
    "요청",
    "작업",
    "진행",
    "해주세요",
    "필요",
];

const DOMAIN_KEYWORDS: &[(&str, &[&str])] = &[
    (
        DOMAIN_TECH,
        &[
            "api",
            "backend",
            "bug",
            "code",
            "coding",
            "database",
            "deploy",
            "frontend",
            "infra",
            "integration test",
            "ops",
            "performance",
            "refactor",
            "release",
            "rust",
            "security",
            "server",
            "test",
            "개발",
            "리팩토링",
            "배포",
            "보안",
            "성능",
            "코드",
            "테스트",
        ],
    ),
    (
        DOMAIN_PRODUCT,
        &[
            "backlog",
            "feature",
            "persona",
            "prd",
            "prioritization",
            "priority",
            "product",
            "requirements",
            "roadmap",
            "user story",
            "기능",
            "기획",
            "백로그",
            "요구사항",
            "제품",
            "우선순위",
        ],
    ),
    (
        DOMAIN_DESIGN,
        &[
            "brand",
            "component",
            "design",
            "figma",
            "prototype",
            "typography",
            "ui",
            "ux",
            "visual",
            "디자인",
            "접근성",
            "컬러",
            "화면",
        ],
    ),
    (
        DOMAIN_PLATFORM,
        &[
            "automation",
            "ci",
            "cd",
            "developer experience",
            "devex",
            "pipeline",
            "platform",
            "runtime",
            "sdk",
            "tooling",
            "workspace",
            "워크스페이스",
            "자동화",
            "파이프라인",
            "플랫폼",
        ],
    ),
    (
        DOMAIN_BUSINESS,
        &[
            "business", "contract", "cost", "finance", "legal", "pricing", "profit", "revenue",
            "매출", "법무", "사업", "수익", "재무", "계약",
        ],
    ),
    (
        DOMAIN_GROWTH,
        &[
            "acquisition",
            "campaign",
            "growth",
            "marketing",
            "retention",
            "seo",
            "마케팅",
            "성장",
            "유입",
            "전환",
            "캠페인",
        ],
    ),
    (
        DOMAIN_DATA,
        &[
            "a/b",
            "ab test",
            "analytics",
            "dashboard",
            "data",
            "experiment",
            "kpi",
            "metric",
            "분석",
            "실험",
            "지표",
            "통계",
            "데이터",
            "대시보드",
        ],
    ),
    (
        DOMAIN_STRATEGY,
        &[
            "alignment",
            "approval",
            "governance",
            "handoff",
            "integration",
            "operating mode",
            "organization",
            "risk",
            "strategy",
            "위임",
            "위험",
            "전략",
            "조직",
            "조정",
            "거버넌스",
            "승인",
        ],
    ),
];

pub(super) fn resolve_directive_target_chiefs(
    agents: &[RuntimeUserAgent],
    target_chiefs: &[String],
    instruction: &str,
) -> Result<Vec<RuntimeUserAgent>, ApplicationError> {
    if target_chiefs.is_empty() {
        let candidate_chiefs: Vec<RuntimeUserAgent> = sorted_agent_refs(agents)
            .into_iter()
            .filter(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
            .cloned()
            .collect();
        if candidate_chiefs.is_empty() {
            return Err(ApplicationError::Validation(
                "directive를 라우팅할 chief가 없습니다. chief 에이전트를 먼저 등록해 주세요."
                    .to_string(),
            ));
        }
        return Ok(auto_route_chiefs_by_instruction(
            instruction,
            candidate_chiefs,
        ));
    }

    let mut routed_chiefs = Vec::<RuntimeUserAgent>::new();
    for target in target_chiefs {
        let chief = resolve_runtime_agent(agents, target)?
            .ok_or_else(|| {
                ApplicationError::NotFound(format!("chief를 찾을 수 없습니다: {target}"))
            })?
            .clone();
        if chief.org_level != "orchestrator" && chief.org_level != "chief" {
            return Err(ApplicationError::Forbidden(format!(
                "directive 수신자는 chief만 허용됩니다: {}({})",
                chief.display_name, chief.org_level
            )));
        }
        if routed_chiefs.iter().any(|item| item.id == chief.id) {
            continue;
        }
        routed_chiefs.push(chief);
    }

    if routed_chiefs.is_empty() {
        return Err(ApplicationError::Validation(
            "directive를 라우팅할 chief가 없습니다. chief 에이전트를 먼저 등록해 주세요."
                .to_string(),
        ));
    }
    Ok(routed_chiefs)
}

fn auto_route_chiefs_by_instruction(
    instruction: &str,
    candidate_chiefs: Vec<RuntimeUserAgent>,
) -> Vec<RuntimeUserAgent> {
    if candidate_chiefs.len() <= 1 {
        return candidate_chiefs;
    }

    let instruction_normalized = normalize_for_match(instruction);
    let instruction_tokens = tokenize(&instruction_normalized);
    if instruction_tokens.is_empty() {
        return fallback_chief_candidates(candidate_chiefs);
    }

    let fallback = candidate_chiefs.clone();
    let mut scored = Vec::<(RuntimeUserAgent, i32)>::new();
    for chief in candidate_chiefs {
        let score = chief_routing_score(&chief, &instruction_normalized, &instruction_tokens);
        scored.push((chief, score));
    }

    let Some(max_score) = scored.iter().map(|(_, score)| *score).max() else {
        return fallback;
    };
    if max_score <= 0 {
        return fallback_chief_candidates(fallback);
    }

    let routed: Vec<RuntimeUserAgent> = scored
        .into_iter()
        .filter(|(_, score)| *score == max_score)
        .map(|(chief, _)| chief)
        .collect();
    if routed.is_empty() {
        fallback_chief_candidates(fallback)
    } else {
        routed
    }
}

fn chief_routing_score(
    chief: &RuntimeUserAgent,
    instruction_normalized: &str,
    instruction_tokens: &HashSet<String>,
) -> i32 {
    let chief_meta = normalize_for_match(&build_chief_routing_metadata(chief));
    let chief_tokens = tokenize(&chief_meta);

    let mut score = 0i32;
    score += explicit_identity_score(chief, instruction_normalized);
    score += lexical_overlap_score(instruction_tokens, &chief_tokens);
    score += domain_match_score(instruction_normalized, &chief_meta);
    score
}

fn explicit_identity_score(chief: &RuntimeUserAgent, instruction: &str) -> i32 {
    let mut score = 0i32;
    for marker in [
        chief.id.as_str(),
        chief.display_name.as_str(),
        chief.role_name.as_str(),
    ] {
        let normalized = normalize_for_match(marker);
        if normalized.len() >= 3 && instruction.contains(normalized.as_str()) {
            score += 20;
        }
    }
    score
}

fn lexical_overlap_score(
    instruction_tokens: &HashSet<String>,
    chief_tokens: &HashSet<String>,
) -> i32 {
    let overlap_count = instruction_tokens
        .iter()
        .filter(|token| chief_tokens.contains(*token))
        .count();
    (overlap_count.min(6) as i32) * 2
}

fn domain_match_score(instruction: &str, chief_meta: &str) -> i32 {
    let mut instruction_hits = Vec::<(&str, i32)>::new();
    for (domain, keywords) in DOMAIN_KEYWORDS {
        let hits = count_keyword_hits(instruction, keywords);
        if hits > 0 {
            instruction_hits.push((*domain, hits));
        }
    }

    if instruction_hits.is_empty() {
        return 0;
    }

    instruction_hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let top_domain = instruction_hits[0].0;
    let top_hits = instruction_hits[0].1;
    let chief_domain_hits = DOMAIN_KEYWORDS
        .iter()
        .find(|(domain, _)| *domain == top_domain)
        .map(|(_, keywords)| count_keyword_hits(chief_meta, keywords))
        .unwrap_or(0);

    if chief_domain_hits == 0 {
        return 0;
    }

    6 + (top_hits.min(3) * 2) + chief_domain_hits.min(3)
}

fn count_keyword_hits(text: &str, keywords: &[&str]) -> i32 {
    keywords
        .iter()
        .filter(|keyword| text.contains(&normalize_for_match(keyword)))
        .count() as i32
}

fn fallback_chief_candidates(candidate_chiefs: Vec<RuntimeUserAgent>) -> Vec<RuntimeUserAgent> {
    if let Some(primary) = candidate_chiefs
        .iter()
        .find(|chief| is_strategy_or_integration_role(chief))
    {
        return vec![primary.clone()];
    }
    candidate_chiefs
}

fn is_strategy_or_integration_role(chief: &RuntimeUserAgent) -> bool {
    let role = normalize_for_match(&chief.role_name);
    role.contains("strategy") || role.contains("integration")
}

fn build_chief_routing_metadata(chief: &RuntimeUserAgent) -> String {
    let mut parts = vec![
        chief.id.as_str(),
        chief.display_name.as_str(),
        chief.role_name.as_str(),
        chief.persona_summary.as_str(),
        chief.primary_goal.as_str(),
    ];
    for strength in &chief.strengths {
        parts.push(strength.as_str());
    }
    parts.join(" ")
}

fn normalize_for_match(raw: &str) -> String {
    raw.trim().to_lowercase()
}

fn tokenize(raw: &str) -> HashSet<String> {
    let mut tokens = HashSet::<String>::new();
    let mut current = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            insert_token(&mut tokens, &current);
            current.clear();
        }
    }
    if !current.is_empty() {
        insert_token(&mut tokens, &current);
    }
    tokens
}

fn insert_token(tokens: &mut HashSet<String>, candidate: &str) {
    let token = candidate.trim();
    if token.len() < 2 {
        return;
    }
    if STOP_WORDS.contains(&token) {
        return;
    }
    tokens.insert(token.to_string());
}

#[cfg(test)]
mod tests {
    use super::resolve_directive_target_chiefs;
    use crate::application::ports::outbound::RuntimeUserAgent;

    fn chief_agent(id: &str, role: &str, summary: &str) -> RuntimeUserAgent {
        RuntimeUserAgent {
            id: id.to_string(),
            r#type: "codex".to_string(),
            display_name: id.to_string(),
            persona_summary: summary.to_string(),
            org_level: "orchestrator".to_string(),
            role_name: role.to_string(),
            primary_goal: summary.to_string(),
            reports_to: None,
            created_at: "2026-02-24T00:00:00Z".to_string(),
            tone: None,
            strengths: Vec::new(),
            limitations: Vec::new(),
            primary_kpis: Vec::new(),
            model_override: None,
            domain: None,
        }
    }

    #[test]
    fn directive_routing_uses_explicit_chief_targets_when_provided() {
        let agents = vec![
            chief_agent(
                "chief-tech",
                "tech-chief",
                "engineering and platform execution",
            ),
            chief_agent(
                "chief-product",
                "product-chief",
                "product roadmap and feature prioritization",
            ),
        ];

        let resolved = resolve_directive_target_chiefs(
            &agents,
            &[String::from("chief-product")],
            "이번 분기 우선순위 제품 기능 정리",
        );
        assert!(resolved.is_ok(), "explicit target should pass");
        let resolved = resolved.unwrap_or_default();

        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].id, "chief-product");
    }

    #[test]
    fn directive_routing_infers_chief_without_explicit_target() {
        let agents = vec![
            chief_agent("chief-tech", "tech-chief", "api backend security refactor"),
            chief_agent(
                "chief-product",
                "product-chief",
                "product roadmap and backlog",
            ),
        ];

        let resolved = resolve_directive_target_chiefs(
            &agents,
            &[],
            "현재 파일마다 코드가 너무 많아서 리팩토링하고 API 테스트를 보강해줘",
        );
        assert!(resolved.is_ok(), "auto routing should pass");
        let resolved = resolved.unwrap_or_default();

        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].id, "chief-tech");
    }

    #[test]
    fn directive_routing_falls_back_to_strategy_chief_when_ambiguous() {
        let agents = vec![
            chief_agent(
                "chief-product",
                "product-chief",
                "product roadmap and experiments",
            ),
            chief_agent(
                "strategy-chief",
                "strategy-chief",
                "directive governance and cross-team delegation",
            ),
        ];

        let resolved = resolve_directive_target_chiefs(&agents, &[], "잘 정리해서 진행해줘");
        assert!(resolved.is_ok(), "fallback routing should pass");
        let resolved = resolved.unwrap_or_default();

        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].id, "strategy-chief");
    }
}
