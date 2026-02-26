use std::{
    collections::HashMap,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use chrono::Utc;
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};

use crate::application::{
    dto::runtime::{
        RuntimeStageInputTokenCalibrationSummaryItem, RuntimeStageInputTokenSummaryItem,
    },
    errors::ApplicationError,
    ports::outbound::RuntimePaths,
};

const METRICS_TRIM_CHECK_INTERVAL_MIN: usize = 32;
const METRICS_TRIM_CHECK_INTERVAL_MAX: usize = 512;
const METRICS_TRIM_BYTES_PER_ENTRY_ESTIMATE: u64 = 480;
static METRICS_APPEND_COUNTER: AtomicUsize = AtomicUsize::new(0);

pub(super) async fn trim_ndjson_file(
    path: &Path,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    if max_entries == 0 || !path.exists() {
        return Ok(());
    }

    let raw = fs::read_to_string(path).await?;
    let lines: Vec<&str> = raw.lines().filter(|line| !line.trim().is_empty()).collect();
    if lines.len() <= max_entries {
        return Ok(());
    }

    let start = lines.len().saturating_sub(max_entries);
    let mut trimmed = lines[start..].join("\n");
    trimmed.push('\n');
    fs::write(path, trimmed).await?;
    Ok(())
}

fn metrics_trim_check_interval(max_entries: usize) -> usize {
    (max_entries / 40).clamp(
        METRICS_TRIM_CHECK_INTERVAL_MIN,
        METRICS_TRIM_CHECK_INTERVAL_MAX,
    )
}

async fn should_trim_metrics_file(path: &Path, max_entries: usize) -> bool {
    if max_entries == 0 {
        return false;
    }
    let append_count = METRICS_APPEND_COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    let interval = metrics_trim_check_interval(max_entries);
    if append_count % interval != 0 {
        return false;
    }

    let Ok(metadata) = fs::metadata(path).await else {
        return false;
    };
    let estimated_limit =
        (max_entries as u64).saturating_mul(METRICS_TRIM_BYTES_PER_ENTRY_ESTIMATE);
    metadata.len() > estimated_limit
}

pub(super) async fn append_metrics_event(
    paths: &RuntimePaths,
    event: Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let metrics_path = paths.company_dir.join("logs").join("metrics.ndjson");
    if let Some(parent) = metrics_path.parent() {
        fs::create_dir_all(parent).await?;
    }

    let encoded = serde_json::to_string(&event)?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&metrics_path)
        .await?;
    file.write_all(encoded.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    if should_trim_metrics_file(&metrics_path, max_entries).await {
        trim_ndjson_file(&metrics_path, max_entries).await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn append_work_file_accuracy_metric(
    paths: &RuntimePaths,
    workdir: &str,
    work_id: &str,
    agent_id: &str,
    org_level: &str,
    correct_file_ratio: f64,
    target_files_count: usize,
    changed_source_count: usize,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    append_metrics_event(
        paths,
        json!({
            "eventType": "work.file_accuracy",
            "timestamp": Utc::now().to_rfc3339(),
            "workdir": workdir,
            "workId": work_id,
            "agent": agent_id,
            "orgLevel": org_level,
            "correctFileRatio": correct_file_ratio,
            "targetFilesCount": target_files_count,
            "changedSourceCount": changed_source_count,
        }),
        max_entries,
    )
    .await
}

pub(super) fn estimate_input_tokens(content: &str) -> usize {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return 0;
    }

    let word_estimate = trimmed.split_whitespace().count();
    let char_estimate = trimmed.chars().count().div_ceil(4);
    word_estimate.max(char_estimate)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn append_stage_input_token_metric(
    paths: &RuntimePaths,
    workdir: &str,
    work_id: &str,
    stage: &str,
    agent_id: &str,
    org_level: &str,
    provider: &str,
    operating_mode: &str,
    risk_level: &str,
    policy_hash: &str,
    input_tokens: usize,
    prompt_chars: usize,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    append_metrics_event(
        paths,
        json!({
            "eventType": "stage.input.tokens",
            "timestamp": Utc::now().to_rfc3339(),
            "workdir": workdir,
            "workId": work_id,
            "stage": stage.trim().to_uppercase(),
            "agent": agent_id,
            "orgLevel": org_level,
            "provider": provider,
            "operatingMode": operating_mode,
            "riskLevel": risk_level,
            "policyHash": policy_hash,
            "inputTokens": input_tokens,
            "promptChars": prompt_chars,
        }),
        max_entries,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn append_stage_input_token_calibration_metric(
    paths: &RuntimePaths,
    workdir: &str,
    work_id: &str,
    stage: &str,
    agent_id: &str,
    org_level: &str,
    provider: &str,
    operating_mode: &str,
    risk_level: &str,
    policy_hash: &str,
    estimated_input_tokens: usize,
    provider_input_tokens: usize,
    prompt_chars: usize,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    if estimated_input_tokens == 0 || provider_input_tokens == 0 {
        return Ok(());
    }

    let input_token_error = provider_input_tokens as i64 - estimated_input_tokens as i64;
    let input_token_error_ratio = input_token_error as f64 / estimated_input_tokens as f64;
    let recommended_input_token_scale =
        provider_input_tokens as f64 / estimated_input_tokens as f64;

    append_metrics_event(
        paths,
        json!({
            "eventType": "stage.input.tokens.calibration",
            "timestamp": Utc::now().to_rfc3339(),
            "workdir": workdir,
            "workId": work_id,
            "stage": stage.trim().to_uppercase(),
            "agent": agent_id,
            "orgLevel": org_level,
            "provider": provider,
            "operatingMode": operating_mode,
            "riskLevel": risk_level,
            "policyHash": policy_hash,
            "promptChars": prompt_chars,
            "estimatedInputTokens": estimated_input_tokens,
            "providerInputTokens": provider_input_tokens,
            "inputTokenError": input_token_error,
            "inputTokenErrorRatio": input_token_error_ratio,
            "recommendedInputTokenScale": recommended_input_token_scale,
        }),
        max_entries,
    )
    .await
}

pub(super) fn summarize_stage_input_tokens(
    events: &[Value],
) -> Vec<RuntimeStageInputTokenSummaryItem> {
    let mut token_samples_by_stage: HashMap<String, Vec<usize>> = HashMap::new();
    let mut latest_token_by_stage: HashMap<String, usize> = HashMap::new();

    for event in events {
        if event
            .get("eventType")
            .and_then(Value::as_str)
            .unwrap_or_default()
            != "stage.input.tokens"
        {
            continue;
        }

        let stage = event
            .get("stage")
            .and_then(Value::as_str)
            .map(|value| value.trim().to_uppercase())
            .unwrap_or_default();
        if stage.is_empty() {
            continue;
        }

        let tokens = event
            .get("inputTokens")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or_default();
        if tokens == 0 {
            continue;
        }

        token_samples_by_stage
            .entry(stage.clone())
            .or_default()
            .push(tokens);
        latest_token_by_stage.insert(stage, tokens);
    }

    let mut summaries = token_samples_by_stage
        .into_iter()
        .map(|(stage, mut samples)| {
            samples.sort_unstable();
            let latest_input_tokens = latest_token_by_stage
                .get(&stage)
                .copied()
                .unwrap_or_else(|| *samples.last().unwrap_or(&0));
            RuntimeStageInputTokenSummaryItem {
                stage,
                samples: samples.len(),
                p50_input_tokens: percentile_nearest_rank(&samples, 50),
                p95_input_tokens: percentile_nearest_rank(&samples, 95),
                latest_input_tokens,
            }
        })
        .collect::<Vec<_>>();

    summaries.sort_by(|a, b| {
        stage_sort_key(&a.stage)
            .cmp(&stage_sort_key(&b.stage))
            .then_with(|| a.stage.cmp(&b.stage))
    });

    summaries
}

pub(super) fn summarize_stage_input_token_calibration(
    events: &[Value],
) -> Vec<RuntimeStageInputTokenCalibrationSummaryItem> {
    #[derive(Debug, Clone)]
    struct StageCalibrationSample {
        scale: f64,
        abs_error_tokens: usize,
    }

    let mut calibration_samples_by_stage: HashMap<String, Vec<StageCalibrationSample>> =
        HashMap::new();
    let mut latest_scale_by_stage: HashMap<String, f64> = HashMap::new();

    for event in events {
        if event
            .get("eventType")
            .and_then(Value::as_str)
            .unwrap_or_default()
            != "stage.input.tokens.calibration"
        {
            continue;
        }

        let stage = event
            .get("stage")
            .and_then(Value::as_str)
            .map(|value| value.trim().to_uppercase())
            .unwrap_or_default();
        if stage.is_empty() {
            continue;
        }

        let estimated_input_tokens = event
            .get("estimatedInputTokens")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or_default();
        let provider_input_tokens = event
            .get("providerInputTokens")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or_default();

        if estimated_input_tokens == 0 || provider_input_tokens == 0 {
            continue;
        }

        let scale = event
            .get("recommendedInputTokenScale")
            .and_then(Value::as_f64)
            .unwrap_or_else(|| provider_input_tokens as f64 / estimated_input_tokens as f64);

        calibration_samples_by_stage
            .entry(stage.clone())
            .or_default()
            .push(StageCalibrationSample {
                scale,
                abs_error_tokens: provider_input_tokens.abs_diff(estimated_input_tokens),
            });
        latest_scale_by_stage.insert(stage, scale);
    }

    let mut summaries = calibration_samples_by_stage
        .into_iter()
        .map(|(stage, mut samples)| {
            samples.sort_by(|a, b| a.scale.total_cmp(&b.scale));
            let sorted_scales = samples
                .iter()
                .map(|sample| sample.scale)
                .collect::<Vec<_>>();
            let avg_abs_error_tokens = if samples.is_empty() {
                0.0
            } else {
                let total = samples
                    .iter()
                    .map(|sample| sample.abs_error_tokens as f64)
                    .sum::<f64>();
                total / samples.len() as f64
            };

            RuntimeStageInputTokenCalibrationSummaryItem {
                stage: stage.clone(),
                samples: samples.len(),
                p50_scale: percentile_nearest_rank_f64(&sorted_scales, 50),
                p95_scale: percentile_nearest_rank_f64(&sorted_scales, 95),
                latest_scale: latest_scale_by_stage
                    .get(&stage)
                    .copied()
                    .unwrap_or_else(|| *sorted_scales.last().unwrap_or(&1.0)),
                avg_abs_error_tokens,
            }
        })
        .collect::<Vec<_>>();

    summaries.sort_by(|a, b| {
        stage_sort_key(&a.stage)
            .cmp(&stage_sort_key(&b.stage))
            .then_with(|| a.stage.cmp(&b.stage))
    });

    summaries
}

pub(super) fn extract_provider_usage_input_tokens(line: &str) -> Option<usize> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    extract_provider_usage_input_tokens_from_json(trimmed)
        .or_else(|| extract_provider_usage_input_tokens_from_text(trimmed))
}

fn extract_provider_usage_input_tokens_from_json(raw: &str) -> Option<usize> {
    let value = serde_json::from_str::<Value>(raw).ok().or_else(|| {
        let start = raw.find('{')?;
        let candidate = &raw[start..];
        serde_json::from_str::<Value>(candidate).ok()
    })?;

    let mut candidates = Vec::new();
    collect_provider_usage_input_token_candidates(&value, &mut candidates);
    candidates.into_iter().max()
}

fn collect_provider_usage_input_token_candidates(value: &Value, candidates: &mut Vec<usize>) {
    match value {
        Value::Object(object) => {
            for (key, nested) in object {
                if is_provider_input_token_key(key)
                    && let Some(input_tokens) = as_positive_usize(nested)
                {
                    candidates.push(input_tokens);
                }
                collect_provider_usage_input_token_candidates(nested, candidates);
            }
        }
        Value::Array(items) => {
            for nested in items {
                collect_provider_usage_input_token_candidates(nested, candidates);
            }
        }
        _ => {}
    }
}

fn is_provider_input_token_key(key: &str) -> bool {
    let normalized = key
        .chars()
        .filter(|value| value.is_ascii_alphanumeric())
        .map(|value| value.to_ascii_lowercase())
        .collect::<String>();

    matches!(
        normalized.as_str(),
        "inputtoken"
            | "inputtokens"
            | "inputtokencount"
            | "prompttoken"
            | "prompttokens"
            | "prompttokencount"
    )
}

fn as_positive_usize(value: &Value) -> Option<usize> {
    match value {
        Value::Number(number) => number.as_u64().map(|value| value as usize),
        Value::String(text) => parse_positive_usize_string(text),
        _ => None,
    }
    .filter(|value| *value > 0)
}

fn parse_positive_usize_string(raw: &str) -> Option<usize> {
    raw.trim().replace([',', '_'], "").parse::<usize>().ok()
}

fn extract_provider_usage_input_tokens_from_text(raw: &str) -> Option<usize> {
    let lowered = raw.to_ascii_lowercase();
    [
        "input_token_count",
        "input_tokens",
        "input tokens",
        "inputtoken",
        "inputtokens",
        "prompt_token_count",
        "prompt_tokens",
        "prompt tokens",
        "prompttoken",
        "prompttokens",
    ]
    .iter()
    .filter_map(|pattern| extract_number_after_pattern(&lowered, pattern))
    .max()
}

fn extract_number_after_pattern(raw: &str, pattern: &str) -> Option<usize> {
    let mut search_start = 0;
    let mut best: Option<usize> = None;

    while let Some(relative_index) = raw[search_start..].find(pattern) {
        let start = search_start + relative_index + pattern.len();
        let tail = &raw[start..];
        if let Some(value) = parse_first_number(tail) {
            best = Some(best.map_or(value, |current| current.max(value)));
        }
        search_start = start;
        if search_start >= raw.len() {
            break;
        }
    }

    best
}

fn parse_first_number(raw: &str) -> Option<usize> {
    let mut digits = String::new();
    let mut started = false;

    for value in raw.chars().take(64) {
        if value.is_ascii_digit() {
            digits.push(value);
            started = true;
            continue;
        }

        if started {
            break;
        }
    }

    digits.parse::<usize>().ok().filter(|value| *value > 0)
}

fn percentile_nearest_rank(sorted_values: &[usize], percentile: u8) -> usize {
    if sorted_values.is_empty() {
        return 0;
    }

    let n = sorted_values.len();
    let rank = ((percentile as f64 / 100.0) * n as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(n.saturating_sub(1));
    sorted_values[index]
}

fn percentile_nearest_rank_f64(sorted_values: &[f64], percentile: u8) -> f64 {
    if sorted_values.is_empty() {
        return 0.0;
    }

    let n = sorted_values.len();
    let rank = ((percentile as f64 / 100.0) * n as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(n.saturating_sub(1));
    sorted_values[index]
}

fn stage_sort_key(stage: &str) -> usize {
    match stage {
        "PLAN" => 0,
        "WORK" => 1,
        "REVIEW" => 2,
        "COMPOUND" => 3,
        "CYCLE_END" => 4,
        _ => 99,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        extract_provider_usage_input_tokens, summarize_stage_input_token_calibration,
        summarize_stage_input_tokens,
    };
    use serde_json::json;

    #[test]
    fn extract_provider_usage_input_tokens_supports_json_usage_fields() {
        let raw = r#"{\"usage\":{\"input_tokens\":321,\"output_tokens\":40}}"#;
        assert_eq!(extract_provider_usage_input_tokens(raw), Some(321));
    }

    #[test]
    fn extract_provider_usage_input_tokens_supports_prefixed_json_line() {
        let raw = "[usage] {\"meta\":{\"promptTokens\":77}}";
        assert_eq!(extract_provider_usage_input_tokens(raw), Some(77));
    }

    #[test]
    fn extract_provider_usage_input_tokens_supports_text_pattern() {
        let raw = "token usage prompt_tokens: 412 output_tokens: 155";
        assert_eq!(extract_provider_usage_input_tokens(raw), Some(412));
    }

    #[test]
    fn extract_provider_usage_input_tokens_supports_count_aliases() {
        let raw = "usage input_token_count=901 output_token_count=244";
        assert_eq!(extract_provider_usage_input_tokens(raw), Some(901));
    }

    #[test]
    fn extract_provider_usage_input_tokens_supports_formatted_numeric_string() {
        let raw = r#"{"usage":{"prompt_token_count":"1,234"}}"#;
        assert_eq!(extract_provider_usage_input_tokens(raw), Some(1234));
    }

    #[test]
    fn summarize_stage_input_tokens_aggregates_stage_distribution() {
        let events = vec![
            json!({"eventType":"stage.input.tokens","stage":"PLAN","inputTokens":100}),
            json!({"eventType":"stage.input.tokens","stage":"PLAN","inputTokens":120}),
            json!({"eventType":"stage.input.tokens","stage":"WORK","inputTokens":220}),
        ];

        let summaries = summarize_stage_input_tokens(&events);
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].stage, "PLAN");
        assert_eq!(summaries[0].samples, 2);
        assert_eq!(summaries[1].stage, "WORK");
        assert_eq!(summaries[1].latest_input_tokens, 220);
    }

    #[test]
    fn summarize_stage_input_token_calibration_reports_scale_distribution() {
        let events = vec![
            json!({
                "eventType":"stage.input.tokens.calibration",
                "stage":"PLAN",
                "estimatedInputTokens":100,
                "providerInputTokens":140,
                "recommendedInputTokenScale":1.4
            }),
            json!({
                "eventType":"stage.input.tokens.calibration",
                "stage":"PLAN",
                "estimatedInputTokens":200,
                "providerInputTokens":220,
                "recommendedInputTokenScale":1.1
            }),
        ];

        let summaries = summarize_stage_input_token_calibration(&events);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].stage, "PLAN");
        assert_eq!(summaries[0].samples, 2);
        assert!((summaries[0].p50_scale - 1.1).abs() < f64::EPSILON);
        assert!((summaries[0].p95_scale - 1.4).abs() < f64::EPSILON);
    }
}
