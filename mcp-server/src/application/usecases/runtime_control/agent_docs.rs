use std::path::Path;

use tokio::fs;

use crate::application::{
    errors::ApplicationError,
    ports::outbound::{RuntimePaths, RuntimeUserAgent},
};

use super::policy::fnv1a64_hex;

const AGENT_DOCS_DOMAIN: &str = "agents";
const AGENT_DOCS_SUBDOMAIN_PERSONAS: &str = "personas";
const AGENT_DOCS_SUBDOMAIN_ROLES: &str = "roles";
const AGENT_DOCS_MANIFEST_STATS_MARKER: &str =
    "\n# ──────────────────────────────────────────────────────\n# 통계 요약";

fn to_kebab_case(value: &str) -> String {
    let mut slug = String::new();
    let mut prev_hyphen = false;

    for ch in value.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_hyphen = false;
            continue;
        }

        if !prev_hyphen {
            slug.push('-');
            prev_hyphen = true;
        }
    }

    slug.trim_matches('-').to_string()
}

fn to_kebab_or_hash(value: &str, prefix: &str) -> String {
    let slug = to_kebab_case(value);
    if !slug.is_empty() {
        return slug;
    }

    let hash = fnv1a64_hex(value.as_bytes());
    let short = hash.chars().take(8).collect::<String>();
    format!("{prefix}-{short}")
}

fn persona_doc_relative_path(agent: &RuntimeUserAgent) -> String {
    let slug = to_kebab_or_hash(&agent.display_name, "persona");
    format!(
        "{}/{}/{}.md",
        AGENT_DOCS_DOMAIN, AGENT_DOCS_SUBDOMAIN_PERSONAS, slug
    )
}

fn role_doc_relative_path(agent: &RuntimeUserAgent) -> String {
    let slug = to_kebab_or_hash(&agent.role_name, "role");
    format!(
        "{}/{}/{}.md",
        AGENT_DOCS_DOMAIN, AGENT_DOCS_SUBDOMAIN_ROLES, slug
    )
}

fn render_persona_doc(agent: &RuntimeUserAgent) -> String {
    let default_tone = match agent.org_level.as_str() {
        "chief" => "전략적이고 리스크 중심의 의사결정 커뮤니케이션",
        "lead" => "명확한 위임/조율 중심의 실행 커뮤니케이션",
        _ => "간결하고 결과 중심의 구현 커뮤니케이션",
    };
    let tone = agent
        .tone
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(default_tone);

    let (default_strengths, default_limitations) = match agent.org_level.as_str() {
        "chief" => (
            "방향성 정렬, 우선순위 결정, 리스크 통제",
            "세부 구현은 lead/member 위임 필요",
        ),
        "lead" => (
            "작업 분해, 핸드오프 관리, 팀 조율",
            "최종 정책 승인 권한은 chief 의존",
        ),
        _ => (
            "빠른 실행, 구체적 검증, 이슈 에스컬레이션",
            "전략 결정 및 승인 권한은 상위 조직 의존",
        ),
    };
    let strengths_line = if agent.strengths.is_empty() {
        default_strengths.to_string()
    } else {
        agent.strengths.join(", ")
    };
    let limitations_line = if agent.limitations.is_empty() {
        default_limitations.to_string()
    } else {
        agent.limitations.join(", ")
    };

    let default_kpis =
        "- Task throughput per cycle\n- DoD completion rate\n- Handoff latency reduction";
    let kpis_block = if agent.primary_kpis.is_empty() {
        default_kpis.to_string()
    } else {
        agent
            .primary_kpis
            .iter()
            .map(|kpi| format!("- {kpi}"))
            .collect::<Vec<_>>()
            .join("\n")
    };

    format!(
        "# {display_name}\n\n## Agent Type\n`{agent_type}`\n\n## Display Name\n{display_name}\n\n## Persona Summary\n{persona_summary}\n\n## Tone / Communication Style\n{tone}\n\n## Strengths\n{strengths_line}\n\n## Limitations\n{limitations_line}\n\n## Primary KPIs\n{kpis_block}\n",
        display_name = agent.display_name,
        agent_type = agent.r#type,
        persona_summary = agent.persona_summary,
        tone = tone,
        strengths_line = strengths_line,
        limitations_line = limitations_line,
        kpis_block = kpis_block,
    )
}

fn render_role_doc(agent: &RuntimeUserAgent) -> String {
    let (responsibilities, decision_scope, io_contract, handoff_rules) = match agent
        .org_level
        .as_str()
    {
        "chief" => (
            "CEO 지시를 해석해 PLAN/WORK/REVIEW 흐름으로 위임하고 리스크를 통제한다.",
            "조직 단위 우선순위, 승인 경계, 최종 책임 결정.",
            "Input: CEO directive, runtime policy. Output: 위임 계획, 승인/보류 결정, 최종 리뷰 결과.",
            "Chief -> Lead로 작업을 위임하고, REVIEW/COMPOUND 결과를 CEO에 보고한다.",
        ),
        "lead" => (
            "Chief 지시를 팀 실행 단위로 분해하고 member 실행을 조율한다.",
            "작업 분해, 일정/품질 조정, member 작업 재할당.",
            "Input: Chief directive, task backlog. Output: 실행 계획, 중간 점검, 리뷰 제출.",
            "Lead -> Member로 실행 지시, Member -> Lead 보고를 받아 REVIEW로 넘긴다.",
        ),
        _ => (
            "할당된 작업을 구현하고 증거(DoD)를 남긴다.",
            "구현 방식 선택, 테스트/검증 수행, 이슈 즉시 에스컬레이션.",
            "Input: Lead 작업 지시, DoD. Output: 구현 결과, 검증 로그, 리스크 보고.",
            "Member는 Lead에게만 보고하고, 완료 기준 충족 시 REVIEW 요청한다.",
        ),
    };

    format!(
        "# {role_name}\n\n## Role Name\n{role_name}\n\n## Responsibilities\n{responsibilities}\n\n## Decision Scope\n{decision_scope}\n\n## Input / Output Contract\n{io_contract}\n\n## Handoff Rules\n{handoff_rules}\n\n## Runtime Goal Mapping\n{primary_goal}\n",
        role_name = agent.role_name,
        responsibilities = responsibilities,
        decision_scope = decision_scope,
        io_contract = io_contract,
        handoff_rules = handoff_rules,
        primary_goal = agent.primary_goal,
    )
}

async fn write_text_if_changed(path: &Path, content: &str) -> Result<bool, ApplicationError> {
    if path.exists() {
        let current = fs::read_to_string(path).await?;
        if current == content {
            return Ok(false);
        }
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::write(path, content).await?;
    Ok(true)
}

async fn ensure_index_manifest_entry(
    manifest_path: &Path,
    entry_id: &str,
    subdomain: &str,
    relative_path: &str,
    tags: &[String],
) -> Result<bool, ApplicationError> {
    if !manifest_path.exists() {
        return Ok(false);
    }

    let raw = fs::read_to_string(manifest_path).await?;
    let path_value = format!("knowledge-base/{relative_path}");
    let path_marker = format!("path: \"{path_value}\"");
    if raw.contains(&path_marker) {
        return Ok(false);
    }

    let tags_line = tags
        .iter()
        .map(|tag| format!("\"{}\"", tag))
        .collect::<Vec<_>>()
        .join(", ");
    let entry = format!(
        "  - id: \"{entry_id}\"\n    domain: \"{AGENT_DOCS_DOMAIN}\"\n    subdomain: \"{subdomain}\"\n    path: \"{path_value}\"\n    tags: [{tags_line}]"
    );

    let next = if let Some(index) = raw.find(AGENT_DOCS_MANIFEST_STATS_MARKER) {
        let head = raw[..index].trim_end_matches('\n');
        let tail = &raw[index..];
        format!("{head}\n\n{entry}\n{tail}")
    } else {
        let head = raw.trim_end_matches('\n');
        format!("{head}\n\n{entry}\n")
    };

    fs::write(manifest_path, next).await?;
    Ok(true)
}

pub(super) async fn sync_agent_knowledge_docs(
    paths: &RuntimePaths,
    agent: &RuntimeUserAgent,
) -> Result<bool, ApplicationError> {
    let docs_root = paths.company_dir.join("knowledge-base");
    let persona_relative = persona_doc_relative_path(agent);
    let role_relative = role_doc_relative_path(agent);
    let persona_path = docs_root.join(&persona_relative);
    let role_path = docs_root.join(&role_relative);

    let mut changed = false;
    changed |= write_text_if_changed(&persona_path, &render_persona_doc(agent)).await?;
    changed |= write_text_if_changed(&role_path, &render_role_doc(agent)).await?;

    let manifest_path = docs_root.join("_rag-config").join("index-manifest.yaml");
    let persona_slug = to_kebab_or_hash(&agent.display_name, "persona");
    let role_slug = to_kebab_or_hash(&agent.role_name, "role");
    let persona_tags = vec![
        "persona".to_string(),
        to_kebab_or_hash(&agent.r#type, "type"),
        agent.org_level.clone(),
        "auto-generated".to_string(),
    ];
    let role_tags = vec![
        "role".to_string(),
        role_slug.clone(),
        agent.org_level.clone(),
        "auto-generated".to_string(),
    ];

    changed |= ensure_index_manifest_entry(
        &manifest_path,
        &format!("persona-{persona_slug}"),
        AGENT_DOCS_SUBDOMAIN_PERSONAS,
        &persona_relative,
        &persona_tags,
    )
    .await?;
    changed |= ensure_index_manifest_entry(
        &manifest_path,
        &format!("role-{role_slug}"),
        AGENT_DOCS_SUBDOMAIN_ROLES,
        &role_relative,
        &role_tags,
    )
    .await?;

    Ok(changed)
}
