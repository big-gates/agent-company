use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use chrono::Utc;

use super::organization_routing::sorted_agent_refs;
use super::policy::{RISK_LEVEL_HIGH, RISK_LEVEL_LOW, RISK_LEVEL_UNKNOWN};
use super::{CHANNEL_PLAN, CHANNEL_REVIEW, CHANNEL_RISK, CHANNEL_WORK};
use crate::application::{
    dto::runtime::RuntimeExecutionSettingsRequest,
    errors::ApplicationError,
    ports::outbound::{RuntimeExecutionSettings, RuntimeUserAgent, RuntimeUserSettings},
};
use crate::domain::runtime::WorkTask;

// ---------------------------------------------------------------------------
// Field normalization
// ---------------------------------------------------------------------------

pub(super) fn normalize_priority(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    match normalized.as_str() {
        "low" | "medium" | "high" => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "priority는 low|medium|high 중 하나여야 합니다: {}",
            value
        ))),
    }
}

pub(super) fn normalize_reason_token(raw: &str) -> String {
    raw.chars()
        .filter(|value| value.is_ascii_alphanumeric())
        .map(|value| value.to_ascii_lowercase())
        .collect::<String>()
}

pub(super) fn normalize_failure_kind_label(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''));
    if trimmed.is_empty() {
        return None;
    }

    let canonical = match normalize_reason_token(trimmed).as_str() {
        "directivefieldmissing" => Some("DirectiveFieldMissing"),
        "planartifactmissing" => Some("PlanArtifactMissing"),
        "leadhandoffinvalid" => Some("LeadHandoffInvalid"),
        "ragcontextmissing" | "ragmissing" | "ragcontextexpectedmissing" => {
            Some("RagContextMissing")
        }
        "branchchanged" | "branchdrift" => Some("BranchChanged"),
        "forbiddentemplate" => Some("ForbiddenTemplate"),
        "artifactonly" => Some("ArtifactOnly"),
        "scopeviolation" => Some("ScopeViolation"),
        "targetfilecoveragelow" => Some("TargetFileCoverageLow"),
        "verificationcommandmissing" => Some("VerificationCommandMissing"),
        "verificationcommandspawnfailed" => Some("VerificationCommandSpawnFailed"),
        "verificationcommandtimeout" => Some("VerificationCommandTimeout"),
        "verificationcommandfailed" => Some("VerificationCommandFailed"),
        "followupdirectivesubmitfailed" | "followupautosubmitfailed" => {
            Some("FollowUpDirectiveSubmitFailed")
        }
        "unknown" => Some("Unknown"),
        _ => None,
    }?;
    Some(canonical.to_string())
}

pub(super) fn normalize_reason_code_label(raw: &str) -> Option<String> {
    if let Some(normalized_failure_kind) = normalize_failure_kind_label(raw) {
        return Some(normalized_failure_kind);
    }

    let trimmed = raw
        .trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''));
    if trimmed.is_empty() {
        return None;
    }

    let canonical = match normalize_reason_token(trimmed).as_str() {
        "codecontextmissing" | "codemissing" => "CodeContextMissing",
        "plancontextmissing" | "planmissing" => "PlanContextMissing",
        "projectcontextmissing" | "projectmissing" => "ProjectContextMissing",
        "outofscopepath" => "OutOfScopePath",
        "targetfilesempty" => "TargetFilesEmpty",
        "projectcontextnomatch" => "ProjectContextNoMatch",
        "rustcargotomlmissing" => "RustCargoTomlMissing",
        "nodepackagejsonmissing" => "NodePackageJsonMissing",
        "nodepackagejsonparseerror" => "NodePackageJsonParseError",
        "nodescriptsmissing" => "NodeScriptsMissing",
        "pythonconfigmissing" => "PythonConfigMissing",
        "unsupportedtargetextensions" => "UnsupportedTargetExtensions",
        "followupdirectivesubmitfailed" | "followupautosubmitfailed" => {
            "FollowUpDirectiveSubmitFailed"
        }
        _ => trimmed,
    };
    Some(canonical.to_string())
}

pub(super) fn normalize_task_risk(task: &WorkTask) -> String {
    task.risk_level
        .as_ref()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| value == RISK_LEVEL_LOW || value == RISK_LEVEL_HIGH)
        .unwrap_or_else(|| RISK_LEVEL_UNKNOWN.to_string())
}

pub(super) fn resolve_runtime_agent<'a>(
    agents: &'a [RuntimeUserAgent],
    value: &str,
) -> Result<Option<&'a RuntimeUserAgent>, ApplicationError> {
    let needle = value.trim();
    if needle.is_empty() {
        return Ok(None);
    }

    let id_matches: Vec<&RuntimeUserAgent> = agents
        .iter()
        .filter(|agent| agent.id.eq_ignore_ascii_case(needle))
        .collect();
    if id_matches.len() > 1 {
        return Err(ApplicationError::Validation(format!(
            "agent 식별이 모호합니다(id 중복): {}",
            needle
        )));
    }
    if let Some(agent) = id_matches.first() {
        return Ok(Some(*agent));
    }

    let mut alias_matches: Vec<&RuntimeUserAgent> = Vec::new();
    let mut seen_ids: HashSet<&str> = HashSet::new();
    for agent in agents.iter().filter(|agent| {
        agent.role_name.eq_ignore_ascii_case(needle)
            || agent.display_name.eq_ignore_ascii_case(needle)
    }) {
        if seen_ids.insert(agent.id.as_str()) {
            alias_matches.push(agent);
        }
    }

    if alias_matches.is_empty() {
        return Ok(None);
    }
    if alias_matches.len() > 1 {
        let candidates = alias_matches
            .iter()
            .map(|agent| format!("{}({}/{})", agent.id, agent.display_name, agent.role_name))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(ApplicationError::Validation(format!(
            "agent 식별이 모호합니다: {} (candidates: {})",
            needle, candidates
        )));
    }

    Ok(alias_matches.first().copied())
}

pub(super) fn normalize_agent_field(value: &str, field: &str) -> Result<String, ApplicationError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "{field}는 비어있지 않은 문자열이어야 합니다."
        )));
    }

    Ok(trimmed.to_string())
}

pub(super) fn normalize_optional_string(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(super) fn normalize_optional_agent_reference(
    value: Option<String>,
    field: &str,
) -> Result<Option<String>, ApplicationError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    Ok(Some(normalize_agent_field(trimmed, field)?))
}

pub(super) fn can_report_to(org_level: &str, parent_org_level: &str) -> bool {
    match org_level {
        "orchestrator" | "chief" => false,
        // Workers report directly to orchestrator
        "worker" | "lead" | "member" => {
            parent_org_level == "orchestrator" || parent_org_level == "chief"
        }
        _ => false,
    }
}

pub(super) fn default_parent_for_org_level(
    agents: &[RuntimeUserAgent],
    agent_id: &str,
    org_level: &str,
) -> Option<String> {
    match org_level {
        // Workers report directly to orchestrator
        "worker" | "lead" | "member" => sorted_agent_refs(agents)
            .into_iter()
            .find(|agent| {
                (agent.org_level == "orchestrator" || agent.org_level == "chief")
                    && agent.id != agent_id
            })
            .map(|agent| agent.id.clone()),
        _ => None,
    }
}

pub(super) fn validate_agent_topology(
    agents: &[RuntimeUserAgent],
) -> Result<(), ApplicationError> {
    let by_id: HashMap<&str, &RuntimeUserAgent> = agents
        .iter()
        .map(|agent| (agent.id.as_str(), agent))
        .collect();

    for agent in agents {
        let is_orch = agent.org_level == "orchestrator" || agent.org_level == "chief";
        if is_orch && agent.reports_to.is_some() {
            return Err(ApplicationError::Validation(format!(
                "orchestrator 레벨 에이전트는 reportsTo를 가질 수 없습니다: {}",
                agent.display_name
            )));
        }
        if !is_orch && agent.reports_to.is_none() {
            return Err(ApplicationError::Validation(format!(
                "{}(orgLevel={})는 reportsTo가 필수입니다.",
                agent.display_name, agent.org_level
            )));
        }

        let Some(parent_id) = agent.reports_to.as_deref() else {
            continue;
        };
        if parent_id == agent.id {
            return Err(ApplicationError::Validation(format!(
                "자기 자신을 reportsTo로 지정할 수 없습니다: {}",
                agent.display_name
            )));
        }

        let Some(parent) = by_id.get(parent_id).copied() else {
            return Err(ApplicationError::Validation(format!(
                "reportsTo 대상 에이전트를 찾을 수 없습니다: {}",
                parent_id
            )));
        };

        if !can_report_to(agent.org_level.as_str(), parent.org_level.as_str()) {
            return Err(ApplicationError::Validation(format!(
                "{}(orgLevel={})는 {}(orgLevel={}) 아래에 배치할 수 없습니다.",
                agent.display_name, agent.org_level, parent.display_name, parent.org_level
            )));
        }
    }

    for agent in agents {
        let mut visited = HashSet::new();
        let mut cursor = Some(agent.id.as_str());
        while let Some(current_id) = cursor {
            if !visited.insert(current_id.to_string()) {
                return Err(ApplicationError::Validation(format!(
                    "보고 체인에 순환이 있습니다: {}",
                    agent.display_name
                )));
            }
            cursor = by_id
                .get(current_id)
                .and_then(|current| current.reports_to.as_deref());
        }
    }

    Ok(())
}

pub(super) fn normalize_message_channel(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "channel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        CHANNEL_PLAN | CHANNEL_WORK | CHANNEL_REVIEW | CHANNEL_RISK => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 channel입니다: {}",
            value
        ))),
    }
}

pub(super) fn normalize_required_risk_level(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "riskLevel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        RISK_LEVEL_LOW | RISK_LEVEL_HIGH => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 riskLevel입니다: {} (지원: {}|{})",
            value, RISK_LEVEL_LOW, RISK_LEVEL_HIGH
        ))),
    }
}

pub(super) fn normalize_due_by(value: &str) -> Result<String, ApplicationError> {
    let normalized = normalize_agent_field(value, "dueBy")?;
    let parsed = chrono::DateTime::parse_from_rfc3339(&normalized).map_err(|_| {
        ApplicationError::Validation("dueBy는 RFC3339 UTC 형식이어야 합니다.".to_string())
    })?;

    Ok(parsed.with_timezone(&Utc).to_rfc3339())
}

pub(super) fn normalize_optional_note(
    value: Option<String>,
) -> Result<Option<String>, ApplicationError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 500 {
        return Err(ApplicationError::Validation(
            "note는 최대 500자까지 허용됩니다.".to_string(),
        ));
    }

    Ok(Some(trimmed.to_string()))
}

pub(super) fn normalize_org_level(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "orgLevel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        "orchestrator" | "worker" => Ok(normalized),
        // Legacy compat: map old names
        "chief" => Ok("orchestrator".to_string()),
        "lead" | "member" => Ok("worker".to_string()),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 orgLevel입니다: {}",
            value
        ))),
    }
}

pub(super) fn normalize_agent_type(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "type은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        "codex" | "claude" | "gemini" => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 agent type입니다: {}",
            value
        ))),
    }
}

pub(super) fn normalize_workdir(raw: &str) -> Result<PathBuf, ApplicationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(
            "workdir는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    let parsed = PathBuf::from(trimmed);
    if parsed.is_absolute() {
        return Ok(parsed);
    }

    let current_dir = std::env::current_dir().map_err(|error| {
        ApplicationError::Runtime(format!("현재 디렉토리 확인 실패: {}", error))
    })?;

    Ok(current_dir.join(parsed))
}

pub(super) fn normalize_runtime_execution_settings(
    mut settings: RuntimeExecutionSettings,
) -> RuntimeExecutionSettings {
    settings.cli_timeout_ms = settings.cli_timeout_ms.max(1_000);
    settings.base_branch = {
        let normalized = settings.base_branch.trim();
        if normalized.is_empty() {
            "main".to_string()
        } else {
            normalized.to_string()
        }
    };
    settings.codex_extra_args = settings.codex_extra_args.trim().to_string();
    settings.claude_extra_args = settings.claude_extra_args.trim().to_string();
    settings.gemini_extra_args = settings.gemini_extra_args.trim().to_string();
    settings
}

pub(super) fn merge_runtime_execution_settings(
    current: RuntimeExecutionSettings,
    patch: Option<RuntimeExecutionSettingsRequest>,
) -> RuntimeExecutionSettings {
    let Some(patch) = patch else {
        return current;
    };

    let mut next = current;
    if let Some(value) = patch.cli_timeout_ms {
        next.cli_timeout_ms = value;
    }
    if let Some(value) = patch.base_branch {
        next.base_branch = value;
    }
    if let Some(value) = patch.directive_auto_approve {
        next.directive_auto_approve = value;
    }
    if let Some(value) = patch.codex_extra_args {
        next.codex_extra_args = value;
    }
    if let Some(value) = patch.claude_extra_args {
        next.claude_extra_args = value;
    }
    if let Some(value) = patch.gemini_extra_args {
        next.gemini_extra_args = value;
    }
    if let Some(value) = patch.reasoning_provider {
        next.reasoning_provider = Some(value).filter(|v| !v.trim().is_empty());
    }
    if let Some(value) = patch.reasoning_model {
        next.reasoning_model = Some(value).filter(|v| !v.trim().is_empty());
    }
    if let Some(value) = patch.reasoning_thinking_budget {
        next.reasoning_thinking_budget = Some(value);
    }

    normalize_runtime_execution_settings(next)
}

pub(super) fn normalize_runtime_user_settings(
    settings: RuntimeUserSettings,
) -> RuntimeUserSettings {
    let mut seen = HashSet::new();
    let mut workdirs = Vec::new();

    settings.workdirs.into_iter().for_each(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() || seen.contains(trimmed) {
            return;
        }

        let normalized = trimmed.to_string();
        seen.insert(normalized.clone());
        workdirs.push(normalized);
    });

    let workdir = settings.workdir.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    });

    if let Some(active) = workdir.as_ref()
        && !seen.contains(active)
    {
        workdirs.insert(0, active.clone());
    }

    let execution = normalize_runtime_execution_settings(settings.execution);

    RuntimeUserSettings {
        workdir,
        workdirs,
        execution,
    }
}
