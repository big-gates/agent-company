use std::{collections::HashMap, path::PathBuf};

use serde_json::{Value, json};
use tokio::fs;

use crate::application::{errors::ApplicationError, ports::outbound::RuntimePaths};

#[derive(Debug, Clone)]
pub(super) struct ApprovalRuleDef {
    pub from_stage: String,
    pub to_stage: String,
    pub required_org_levels: Vec<String>,
    pub requires_user_approval: bool,
}

pub(super) const ORG_LEVELS: [&str; 3] = ["chief", "lead", "member"];
pub(super) const OPERATING_MODE_GOVERNED: &str = "governed";
pub(super) const OPERATING_MODE_SILICON_VALLEY: &str = "silicon-valley";
pub(super) const OPERATING_MODES: [&str; 2] =
    [OPERATING_MODE_GOVERNED, OPERATING_MODE_SILICON_VALLEY];
pub(super) const RISK_LEVEL_LOW: &str = "low";
pub(super) const RISK_LEVEL_HIGH: &str = "high";
pub(super) const RISK_LEVEL_UNKNOWN: &str = "unknown";
pub(super) const TRANSITION_COMPOUND_TO_CYCLE_END: &str = "COMPOUND->CYCLE_END";
const TRANSITION_PLAN_TO_WORK: &str = "PLAN->WORK";
const TRANSITION_WORK_TO_REVIEW: &str = "WORK->REVIEW";
const TRANSITION_REVIEW_TO_ADDITIONAL_WORK: &str = "REVIEW->ADDITIONAL_WORK";
const TRANSITION_ADDITIONAL_WORK_TO_REVIEW: &str = "ADDITIONAL_WORK->REVIEW";
const TRANSITION_REVIEW_TO_COMPOUND: &str = "REVIEW->COMPOUND";
const APPROVAL_MATRIX_KEYS: [&str; 6] = [
    TRANSITION_PLAN_TO_WORK,
    TRANSITION_WORK_TO_REVIEW,
    TRANSITION_REVIEW_TO_ADDITIONAL_WORK,
    TRANSITION_ADDITIONAL_WORK_TO_REVIEW,
    TRANSITION_REVIEW_TO_COMPOUND,
    TRANSITION_COMPOUND_TO_CYCLE_END,
];
const COMMAND_LEVELS_PLAN: [&str; 2] = ["chief", "lead"];
const COMMAND_LEVELS_WORK: [&str; 2] = ["lead", "member"];
const COMMAND_LEVELS_REVIEW_GOVERNED: [&str; 2] = ["chief", "lead"];
const COMMAND_LEVELS_REVIEW_SILICON_VALLEY: [&str; 3] = ["chief", "lead", "member"];
const COMMAND_LEVELS_COMPOUND: [&str; 2] = ["chief", "lead"];

pub(super) fn allowed_command_org_levels(
    stage: &str,
    operating_mode: &str,
) -> Result<&'static [&'static str], ApplicationError> {
    match stage {
        "PLAN" => Ok(&COMMAND_LEVELS_PLAN),
        "WORK" => Ok(&COMMAND_LEVELS_WORK),
        "REVIEW" => {
            if operating_mode == OPERATING_MODE_SILICON_VALLEY {
                Ok(&COMMAND_LEVELS_REVIEW_SILICON_VALLEY)
            } else {
                Ok(&COMMAND_LEVELS_REVIEW_GOVERNED)
            }
        }
        "COMPOUND" => Ok(&COMMAND_LEVELS_COMPOUND),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 runtime stage입니다: {}",
            stage
        ))),
    }
}

pub(super) fn build_transition_key(from_stage: &str, to_stage: &str) -> String {
    format!("{from_stage}->{to_stage}")
}

pub(super) fn normalize_stage_name(value: &str) -> Result<String, ApplicationError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(
            "stage는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    let normalized = trimmed
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect::<String>();

    let compact = normalized
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");

    if compact.is_empty() {
        return Err(ApplicationError::Validation(
            "stage는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    Ok(compact)
}

fn normalize_non_empty_field(value: &str, field: &str) -> Result<String, ApplicationError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "{field}는 비어있지 않은 문자열이어야 합니다."
        )));
    }
    Ok(trimmed.to_string())
}

pub(super) fn normalize_transition_key(value: &str) -> Result<String, ApplicationError> {
    let normalized = normalize_non_empty_field(value, "transitionKey")?.to_uppercase();
    let compact = normalized
        .split("->")
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();

    if compact.len() != 2 {
        return Err(ApplicationError::Validation(
            "transitionKey는 FROM->TO 형식이어야 합니다.".to_string(),
        ));
    }

    let from_stage = normalize_stage_name(compact[0])?;
    let to_stage = normalize_stage_name(compact[1])?;
    Ok(build_transition_key(&from_stage, &to_stage))
}

pub(super) fn normalize_operating_mode(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "operatingMode는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        OPERATING_MODE_GOVERNED | OPERATING_MODE_SILICON_VALLEY => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 operatingMode입니다: {} (지원: {})",
            normalized,
            OPERATING_MODES.join("|")
        ))),
    }
}

pub(super) fn normalize_risk_level(value: Option<String>) -> Result<String, ApplicationError> {
    let Some(value) = value else {
        return Ok(RISK_LEVEL_UNKNOWN.to_string());
    };

    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Ok(RISK_LEVEL_UNKNOWN.to_string());
    }

    match normalized.as_str() {
        RISK_LEVEL_LOW | RISK_LEVEL_HIGH => Ok(normalized),
        RISK_LEVEL_UNKNOWN => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 riskLevel입니다: {} (지원: {}|{}|{})",
            normalized, RISK_LEVEL_LOW, RISK_LEVEL_HIGH, RISK_LEVEL_UNKNOWN
        ))),
    }
}

pub(super) async fn read_operating_mode_from_config(
    paths: &RuntimePaths,
) -> Result<String, ApplicationError> {
    if !paths.config_path.exists() {
        return Ok(OPERATING_MODE_GOVERNED.to_string());
    }

    let raw = fs::read_to_string(&paths.config_path).await?;
    let parsed = serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| json!({}));
    let from_config = parsed
        .get("operatingMode")
        .and_then(|value| value.as_str())
        .unwrap_or(OPERATING_MODE_GOVERNED);

    match normalize_operating_mode(from_config) {
        Ok(value) => Ok(value),
        Err(_) => Ok(OPERATING_MODE_GOVERNED.to_string()),
    }
}

pub(super) fn fnv1a64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub(super) async fn read_policy_hash_for_paths(
    paths: &RuntimePaths,
) -> Result<String, ApplicationError> {
    let target = runtime_guideline_path_for_paths(paths);
    if !target.exists() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 없습니다: {}",
            target.to_string_lossy()
        )));
    }

    let bytes = fs::read(&target).await?;
    if bytes.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 비어 있습니다: {}",
            target.to_string_lossy()
        )));
    }

    Ok(fnv1a64_hex(&bytes))
}

pub(super) fn runtime_guideline_path_for_paths(paths: &RuntimePaths) -> PathBuf {
    paths.guideline_path.clone()
}

pub(super) async fn read_runtime_guideline_content(
    paths: &RuntimePaths,
) -> Result<String, ApplicationError> {
    let guideline_path = runtime_guideline_path_for_paths(paths);
    if !guideline_path.exists() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 없습니다: {}",
            guideline_path.to_string_lossy()
        )));
    }

    let content = fs::read_to_string(&guideline_path).await?;
    if content.trim().is_empty() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 비어 있습니다: {}",
            guideline_path.to_string_lossy()
        )));
    }

    Ok(content)
}

fn approval_matrix_section_marker(operating_mode: &str) -> &'static str {
    if operating_mode == OPERATING_MODE_SILICON_VALLEY {
        "### 4-2)"
    } else {
        "### 4-1)"
    }
}

fn normalize_markdown_table_cells(line: &str) -> Vec<String> {
    line.split('|')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.trim_matches('`').trim().to_string())
        .collect()
}

fn extract_required_org_levels(raw: &str) -> Vec<String> {
    let normalized = raw.to_lowercase();
    let mut levels = Vec::new();
    for level in ORG_LEVELS {
        if normalized.contains(level) {
            levels.push(level.to_string());
        }
    }
    levels
}

fn parse_matrix_transition(raw: &str) -> Result<(String, String), ApplicationError> {
    let normalized_key = normalize_transition_key(&raw.replace('`', ""))?;
    let mut parts = normalized_key.split("->");
    let Some(from_stage) = parts.next() else {
        return Err(ApplicationError::Validation(
            "전결 매트릭스 전환 파싱에 실패했습니다.".to_string(),
        ));
    };
    let Some(to_stage) = parts.next() else {
        return Err(ApplicationError::Validation(
            "전결 매트릭스 전환 파싱에 실패했습니다.".to_string(),
        ));
    };
    Ok((from_stage.to_string(), to_stage.to_string()))
}

fn parse_approval_rules_from_guideline(
    content: &str,
    operating_mode: &str,
) -> Result<Vec<ApprovalRuleDef>, ApplicationError> {
    let marker = approval_matrix_section_marker(operating_mode);
    let mut in_section = false;
    let mut parsed = Vec::<ApprovalRuleDef>::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("### ") {
            if in_section {
                break;
            }

            in_section = trimmed.contains(marker);
            continue;
        }

        if !in_section || !trimmed.starts_with('|') {
            continue;
        }

        let cells = normalize_markdown_table_cells(trimmed);
        if cells.len() < 2 {
            continue;
        }

        if cells[0].contains("전환")
            || cells.iter().all(|cell| {
                cell.chars()
                    .all(|ch| ch == '-' || ch == ':' || ch.is_whitespace())
            })
        {
            continue;
        }

        let (from_stage, to_stage) = parse_matrix_transition(&cells[0])?;
        let required_org_levels = extract_required_org_levels(&cells[1]);
        if required_org_levels.is_empty() {
            return Err(ApplicationError::Validation(format!(
                "전결 매트릭스 파싱 실패: 필요 orgLevel을 찾지 못했습니다. row={}",
                trimmed
            )));
        }
        let requires_user_approval = cells.iter().any(|cell| cell.contains("사용자"));

        parsed.push(ApprovalRuleDef {
            from_stage,
            to_stage,
            required_org_levels,
            requires_user_approval,
        });
    }

    if parsed.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "전결 매트릭스 섹션을 찾지 못했습니다: mode={}, marker={}",
            operating_mode, marker
        )));
    }

    let mut by_transition = HashMap::<String, ApprovalRuleDef>::new();
    for rule in parsed {
        let key = build_transition_key(&rule.from_stage, &rule.to_stage);
        if by_transition.contains_key(&key) {
            return Err(ApplicationError::Validation(format!(
                "전결 매트릭스에 중복 전환이 있습니다: {}",
                key
            )));
        }
        by_transition.insert(key, rule);
    }

    let mut ordered = Vec::<ApprovalRuleDef>::new();
    for key in APPROVAL_MATRIX_KEYS {
        let Some(rule) = by_transition.remove(key) else {
            return Err(ApplicationError::Validation(format!(
                "전결 매트릭스에 필수 전환이 누락되었습니다: {}",
                key
            )));
        };
        if key == TRANSITION_COMPOUND_TO_CYCLE_END && !rule.requires_user_approval {
            return Err(ApplicationError::Validation(
                "COMPOUND->CYCLE_END 전환에는 사용자 승인 요구가 포함되어야 합니다.".to_string(),
            ));
        }
        ordered.push(rule);
    }

    Ok(ordered)
}

pub(super) async fn load_approval_rules(
    paths: &RuntimePaths,
    operating_mode: &str,
) -> Result<Vec<ApprovalRuleDef>, ApplicationError> {
    let guideline = read_runtime_guideline_content(paths).await?;
    parse_approval_rules_from_guideline(&guideline, operating_mode)
}

pub(super) async fn read_runtime_policy_context(
    paths: &RuntimePaths,
) -> Result<(String, String), ApplicationError> {
    let operating_mode = read_operating_mode_from_config(paths).await?;
    let policy_hash = read_policy_hash_for_paths(paths).await?;
    Ok((operating_mode, policy_hash))
}

pub(super) async fn has_approved_transition(
    paths: &RuntimePaths,
    work_id: &str,
    operating_mode: &str,
    from_stage: &str,
    to_stage: &str,
    policy_hash: &str,
) -> Result<bool, ApplicationError> {
    let transition_key = build_transition_key(from_stage, to_stage);
    let metrics_path = paths.company_dir.join("logs").join("metrics.ndjson");
    if !metrics_path.exists() {
        return Ok(false);
    }

    let raw = fs::read_to_string(&metrics_path).await?;
    for line in raw.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let is_approval = value
            .get("eventType")
            .and_then(Value::as_str)
            .map(|kind| kind == "approval.validated")
            .unwrap_or(false);
        if !is_approval {
            continue;
        }

        let allowed = value
            .get("allowed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !allowed {
            continue;
        }

        let matched_work_id = value
            .get("workId")
            .and_then(Value::as_str)
            .map(|value| value == work_id)
            .unwrap_or(false);
        if !matched_work_id {
            continue;
        }

        let matched_mode = value
            .get("operatingMode")
            .and_then(Value::as_str)
            .map(|value| value == operating_mode)
            .unwrap_or(false);
        if !matched_mode {
            continue;
        }

        let matched_transition = value
            .get("transitionKey")
            .and_then(Value::as_str)
            .map(|value| value == transition_key)
            .unwrap_or(false);
        if !matched_transition {
            continue;
        }

        let matched_policy_hash = value
            .get("policyHash")
            .and_then(Value::as_str)
            .map(|value| value == policy_hash)
            .unwrap_or(false);
        if !matched_policy_hash {
            continue;
        }

        return Ok(true);
    }

    Ok(false)
}

pub(super) async fn has_user_approved_transition(
    paths: &RuntimePaths,
    work_id: &str,
    operating_mode: &str,
    transition_key: &str,
    policy_hash: &str,
) -> Result<bool, ApplicationError> {
    let metrics_path = paths.company_dir.join("logs").join("metrics.ndjson");
    if !metrics_path.exists() {
        return Ok(false);
    }

    let raw = fs::read_to_string(&metrics_path).await?;
    for line in raw.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let is_user_approval = value
            .get("eventType")
            .and_then(Value::as_str)
            .map(|kind| kind == "approval.user-confirmed")
            .unwrap_or(false);
        if !is_user_approval {
            continue;
        }

        let approved = value
            .get("approved")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !approved {
            continue;
        }

        let matched_work_id = value
            .get("workId")
            .and_then(Value::as_str)
            .map(|value| value == work_id)
            .unwrap_or(false);
        if !matched_work_id {
            continue;
        }

        let matched_mode = value
            .get("operatingMode")
            .and_then(Value::as_str)
            .map(|value| value == operating_mode)
            .unwrap_or(false);
        if !matched_mode {
            continue;
        }

        let matched_transition = value
            .get("transitionKey")
            .and_then(Value::as_str)
            .map(|value| value == transition_key)
            .unwrap_or(false);
        if !matched_transition {
            continue;
        }

        let matched_policy_hash = value
            .get("policyHash")
            .and_then(Value::as_str)
            .map(|value| value == policy_hash)
            .unwrap_or(false);
        if !matched_policy_hash {
            continue;
        }

        return Ok(true);
    }

    Ok(false)
}
