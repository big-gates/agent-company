use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};

use crate::application::{
    dto::runtime::{
        RuntimeContextWarningItem, RuntimeMemberScorePolicyItem, RuntimeMemberScoreTuningSummary,
        RuntimeReasonCodeSummaryItem, RuntimeStageInputTokenCalibrationSummaryItem,
        RuntimeStageInputTokenSummaryItem,
    },
    errors::ApplicationError,
    ports::outbound::RuntimePaths,
};

const METRICS_TRIM_CHECK_INTERVAL_MIN: usize = 16;
const METRICS_TRIM_CHECK_INTERVAL_MAX: usize = 256;
const METRICS_TRIM_BYTES_PER_ENTRY_ESTIMATE: u64 = 480;
const METRICS_SEGMENT_DIR_NAME: &str = "metrics";
const METRICS_SEGMENT_PREFIX: &str = "metrics-";
const METRICS_SEGMENT_SUFFIX: &str = ".ndjson";
const METRICS_MANIFEST_FILE: &str = "index-manifest.json";
const METRICS_SEGMENT_MAX_BYTES: u64 = 2 * 1024 * 1024;
static METRICS_APPEND_COUNTER: AtomicUsize = AtomicUsize::new(0);

fn metrics_legacy_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("logs").join("metrics.ndjson")
}

fn metrics_segment_dir(paths: &RuntimePaths) -> PathBuf {
    paths
        .company_dir
        .join("logs")
        .join(METRICS_SEGMENT_DIR_NAME)
}

fn metrics_manifest_path(segment_dir: &Path) -> PathBuf {
    segment_dir.join(METRICS_MANIFEST_FILE)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetricsSegmentManifestEntry {
    file_name: String,
    #[serde(default)]
    approx_lines: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetricsSegmentManifest {
    version: u8,
    #[serde(default)]
    segments: Vec<MetricsSegmentManifestEntry>,
}

impl Default for MetricsSegmentManifest {
    fn default() -> Self {
        Self {
            version: 1,
            segments: Vec::new(),
        }
    }
}

async fn read_metrics_manifest(segment_dir: &Path) -> MetricsSegmentManifest {
    let path = metrics_manifest_path(segment_dir);
    let Ok(raw) = fs::read_to_string(path).await else {
        return MetricsSegmentManifest::default();
    };
    serde_json::from_str::<MetricsSegmentManifest>(&raw).unwrap_or_default()
}

async fn write_metrics_manifest(
    segment_dir: &Path,
    manifest: &MetricsSegmentManifest,
) -> Result<(), ApplicationError> {
    let path = metrics_manifest_path(segment_dir);
    let encoded = serde_json::to_string_pretty(manifest)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

async fn list_segment_files(segment_dir: &Path) -> Vec<PathBuf> {
    let Ok(mut entries) = fs::read_dir(segment_dir).await else {
        return Vec::new();
    };
    let mut paths = Vec::<PathBuf>::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if !name.starts_with(METRICS_SEGMENT_PREFIX) || !name.ends_with(METRICS_SEGMENT_SUFFIX) {
            continue;
        }
        paths.push(path);
    }
    paths.sort();
    paths
}

fn segment_keep_count(max_entries: usize) -> usize {
    (max_entries / 1_500).clamp(8, 96)
}

fn manifest_segment_paths(segment_dir: &Path, manifest: &MetricsSegmentManifest) -> Vec<PathBuf> {
    let mut paths = manifest
        .segments
        .iter()
        .map(|item| segment_dir.join(&item.file_name))
        .collect::<Vec<_>>();
    paths.retain(|path| path.exists());
    paths
}

fn sync_manifest_entries_from_files(manifest: &mut MetricsSegmentManifest, segments: &[PathBuf]) {
    let mut known = HashMap::<String, MetricsSegmentManifestEntry>::new();
    for entry in manifest.segments.drain(..) {
        known.insert(entry.file_name.clone(), entry);
    }

    let mut synced = Vec::<MetricsSegmentManifestEntry>::new();
    for path in segments {
        let Some(file_name) = path
            .file_name()
            .and_then(|value| value.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if let Some(entry) = known.remove(file_name.as_str()) {
            synced.push(entry);
        } else {
            synced.push(MetricsSegmentManifestEntry {
                file_name,
                ..Default::default()
            });
        }
    }
    manifest.segments = synced;
}

async fn pick_active_segment_file(
    segment_dir: &Path,
    manifest: &mut MetricsSegmentManifest,
) -> Result<PathBuf, ApplicationError> {
    if let Some(last_entry) = manifest.segments.last() {
        let last = segment_dir.join(&last_entry.file_name);
        let size = fs::metadata(&last)
            .await
            .map(|value| value.len())
            .unwrap_or(0);
        if size < METRICS_SEGMENT_MAX_BYTES {
            return Ok(last);
        }
    }
    let existing = list_segment_files(segment_dir).await;
    if !existing.is_empty() {
        sync_manifest_entries_from_files(manifest, &existing);
        if let Some(last) = existing.last() {
            let size = fs::metadata(last)
                .await
                .map(|value| value.len())
                .unwrap_or(0);
            if size < METRICS_SEGMENT_MAX_BYTES {
                return Ok(last.to_path_buf());
            }
        }
    }
    let file_name = format!(
        "{}{}.ndjson",
        METRICS_SEGMENT_PREFIX,
        Utc::now().format("%Y%m%d-%H%M%S-%3f")
    );
    Ok(segment_dir.join(file_name))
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

async fn prune_segment_files(
    segment_dir: &Path,
    max_entries: usize,
) -> Result<Vec<String>, ApplicationError> {
    let mut segments = list_segment_files(segment_dir).await;
    let keep = segment_keep_count(max_entries.max(1));
    if segments.len() <= keep {
        return Ok(Vec::new());
    }
    let overflow = segments.len().saturating_sub(keep);
    let mut removed = Vec::<String>::new();
    for path in segments.drain(..overflow) {
        if let Some(file_name) = path.file_name().and_then(|value| value.to_str()) {
            removed.push(file_name.to_string());
        }
        let _ = fs::remove_file(path).await;
    }
    Ok(removed)
}

fn parse_metrics_lines(raw: &str) -> Vec<Value> {
    raw.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            serde_json::from_str::<Value>(trimmed).ok()
        })
        .collect::<Vec<_>>()
}

pub(super) async fn read_recent_metrics_events(
    paths: &RuntimePaths,
    limit: usize,
) -> Result<(String, Vec<Value>), ApplicationError> {
    let safe_limit = limit.max(1).min(50_000);
    let segment_dir = metrics_segment_dir(paths);
    let mut manifest = read_metrics_manifest(&segment_dir).await;
    let mut segments = manifest_segment_paths(&segment_dir, &manifest);
    if segments.is_empty() {
        segments = list_segment_files(&segment_dir).await;
        if !segments.is_empty() {
            sync_manifest_entries_from_files(&mut manifest, &segments);
            let _ = write_metrics_manifest(&segment_dir, &manifest).await;
        }
    }
    if !segments.is_empty() {
        let mut selected_rev = Vec::<Value>::new();
        for path in segments.iter().rev() {
            let raw = fs::read_to_string(path).await?;
            let parsed = parse_metrics_lines(&raw);
            for value in parsed.into_iter().rev() {
                selected_rev.push(value);
                if selected_rev.len() >= safe_limit {
                    break;
                }
            }
            if selected_rev.len() >= safe_limit {
                break;
            }
        }
        selected_rev.reverse();
        return Ok((segment_dir.to_string_lossy().to_string(), selected_rev));
    }

    let legacy_path = metrics_legacy_path(paths);
    if !legacy_path.exists() {
        return Ok((legacy_path.to_string_lossy().to_string(), Vec::new()));
    }
    let raw = fs::read_to_string(&legacy_path).await?;
    let mut parsed = parse_metrics_lines(&raw);
    if parsed.len() > safe_limit {
        let start = parsed.len().saturating_sub(safe_limit);
        parsed = parsed[start..].to_vec();
    }
    Ok((legacy_path.to_string_lossy().to_string(), parsed))
}

pub(super) async fn append_metrics_event(
    paths: &RuntimePaths,
    event: Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let segment_dir = metrics_segment_dir(paths);
    fs::create_dir_all(&segment_dir).await?;
    let mut manifest = read_metrics_manifest(&segment_dir).await;
    let metrics_path = pick_active_segment_file(&segment_dir, &mut manifest).await?;

    let encoded = serde_json::to_string(&event)?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&metrics_path)
        .await?;
    file.write_all(encoded.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    let file_name = metrics_path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_string();
    if let Some(entry) = manifest
        .segments
        .iter_mut()
        .find(|item| item.file_name == file_name)
    {
        entry.approx_lines = entry.approx_lines.saturating_add(1);
        let event_ts = event
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        if entry.first_timestamp.is_none() {
            entry.first_timestamp = event_ts.clone();
        }
        if event_ts.is_some() {
            entry.last_timestamp = event_ts;
        }
        entry.updated_at = Some(Utc::now().to_rfc3339());
    } else {
        manifest.segments.push(MetricsSegmentManifestEntry {
            file_name: file_name.clone(),
            approx_lines: 1,
            first_timestamp: event
                .get("timestamp")
                .and_then(Value::as_str)
                .map(str::to_string),
            last_timestamp: event
                .get("timestamp")
                .and_then(Value::as_str)
                .map(str::to_string),
            updated_at: Some(Utc::now().to_rfc3339()),
        });
    }
    manifest
        .segments
        .sort_by(|left, right| left.file_name.cmp(&right.file_name));
    if should_trim_metrics_file(&metrics_path, max_entries.max(1)).await {
        if let Ok(removed) = prune_segment_files(&segment_dir, max_entries.max(1)).await {
            manifest
                .segments
                .retain(|item| !removed.contains(&item.file_name));
        }
    }
    if let Err(err) = write_metrics_manifest(&segment_dir, &manifest).await {
        return Err(err);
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

pub(super) fn summarize_context_warnings(
    events: &[Value],
    limit: usize,
) -> Vec<RuntimeContextWarningItem> {
    let safe_limit = limit.max(1).min(100);
    let mut warnings = events
        .iter()
        .filter(|event| {
            event
                .get("eventType")
                .and_then(Value::as_str)
                .unwrap_or_default()
                == "context.degraded"
        })
        .map(|event| {
            let reason_codes = parse_reason_codes(event);
            let failure_kind = parse_failure_kind(event);
            let primary_reason_code = reason_codes.first().cloned();
            RuntimeContextWarningItem {
                timestamp: event
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                stage: event
                    .get("stage")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                agent: event
                    .get("agent")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                reason_code: primary_reason_code.clone(),
                primary_reason_code,
                reason_codes,
                failure_kind: (!failure_kind.is_empty()).then_some(failure_kind),
                reasons: event
                    .get("reasons")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default(),
            }
        })
        .collect::<Vec<_>>();

    warnings.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    warnings.truncate(safe_limit);
    warnings
}

fn parse_reason_codes_from_reason(reason: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut reason_codes = Vec::<String>::new();

    let marker = "reasonCodes=[";
    if let Some(index) = reason.find(marker) {
        let suffix = &reason[index + marker.len()..];
        if let Some(end_index) = suffix.find(']') {
            for value in suffix[..end_index]
                .split(',')
                .filter_map(normalize_reason_code_label)
            {
                if seen.insert(value.clone()) {
                    reason_codes.push(value);
                }
            }
        }
    }

    let marker = "reasonCode=";
    if let Some(index) = reason.find(marker) {
        let suffix = &reason[index + marker.len()..];
        let token = suffix
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .collect::<String>();
        if let Some(value) = normalize_reason_code_label(&token)
            && seen.insert(value.clone())
        {
            reason_codes.push(value);
        }
    }

    reason_codes
}

fn normalize_reason_token(raw: &str) -> String {
    raw.chars()
        .filter(|value| value.is_ascii_alphanumeric())
        .map(|value| value.to_ascii_lowercase())
        .collect::<String>()
}

fn normalize_failure_kind_label(raw: &str) -> Option<String> {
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

fn normalize_reason_code_label(raw: &str) -> Option<String> {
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

fn parse_reason_codes_text(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let normalized = trimmed.trim_matches(|ch: char| matches!(ch, '[' | ']'));
    if normalized.is_empty() {
        return Vec::new();
    }

    let mut seen = HashSet::<String>::new();
    normalized
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .filter_map(normalize_reason_code_label)
        .filter(|value| seen.insert(value.clone()))
        .collect::<Vec<_>>()
}

fn extend_unique_reason_codes(
    target: &mut Vec<String>,
    seen: &mut HashSet<String>,
    values: impl IntoIterator<Item = String>,
) {
    for value in values {
        if seen.insert(value.clone()) {
            target.push(value);
        }
    }
}

fn parse_reason_codes_array(event: &Value, field: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let Some(raw) = event.get(field) else {
        return Vec::new();
    };

    if let Some(values) = raw.as_array() {
        return values
            .iter()
            .filter_map(Value::as_str)
            .filter_map(normalize_reason_code_label)
            .filter(|value| seen.insert(value.clone()))
            .collect::<Vec<_>>();
    }

    raw.as_str()
        .map(parse_reason_codes_text)
        .unwrap_or_default()
}

fn parse_reason_codes(event: &Value) -> Vec<String> {
    let mut reason_codes = Vec::<String>::new();
    let mut seen = HashSet::<String>::new();

    extend_unique_reason_codes(
        &mut reason_codes,
        &mut seen,
        parse_reason_codes_array(event, "reasonCodes"),
    );
    extend_unique_reason_codes(
        &mut reason_codes,
        &mut seen,
        parse_reason_codes_array(event, "reasonCode"),
    );

    if let Some(reason) = event.get("reason").and_then(Value::as_str) {
        extend_unique_reason_codes(
            &mut reason_codes,
            &mut seen,
            parse_reason_codes_from_reason(reason),
        );
    }

    let failure_kind = parse_failure_kind(event);
    if !failure_kind.is_empty() && seen.insert(failure_kind.clone()) {
        reason_codes.push(failure_kind);
    }
    reason_codes
}

fn mean_f64(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

fn parse_failure_kind(event: &Value) -> String {
    if let Some(value) = event.get("failureKind").and_then(Value::as_str) {
        return normalize_failure_kind_label(value).unwrap_or_else(|| value.trim().to_string());
    }
    let reason = event
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if let Some(index) = reason.find("failureKind=") {
        let suffix = &reason[index + "failureKind=".len()..];
        let kind = suffix
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .collect::<String>();
        return normalize_failure_kind_label(kind.as_str()).unwrap_or(kind);
    }
    String::new()
}

#[derive(Debug, Default)]
struct ReasonCodeAggregate {
    count: usize,
    failure_kind: Option<String>,
    latest_stage: Option<String>,
    latest_timestamp: Option<String>,
    sample_reason: Option<String>,
}

#[derive(Debug, Default)]
struct ReasonCodeRecoveryAggregate {
    attempts: usize,
    successes: usize,
    last_recovered_at: Option<String>,
}

fn collect_reason_code_recovery_aggregates(
    events: &[Value],
) -> HashMap<String, ReasonCodeRecoveryAggregate> {
    let mut aggregates = HashMap::<String, ReasonCodeRecoveryAggregate>::new();

    for event in events {
        if event
            .get("eventType")
            .and_then(Value::as_str)
            .unwrap_or_default()
            != "context.recovery"
        {
            continue;
        }

        let timestamp = event
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        let mut attempted_codes = Vec::<String>::new();
        let mut attempted_seen = HashSet::<String>::new();
        extend_unique_reason_codes(
            &mut attempted_codes,
            &mut attempted_seen,
            parse_reason_codes_array(event, "reasonCodes"),
        );
        extend_unique_reason_codes(
            &mut attempted_codes,
            &mut attempted_seen,
            parse_reason_codes_array(event, "reasonCode"),
        );
        if let Some(reason) = event.get("reason").and_then(Value::as_str) {
            extend_unique_reason_codes(
                &mut attempted_codes,
                &mut attempted_seen,
                parse_reason_codes_from_reason(reason),
            );
        }
        if attempted_codes.is_empty() {
            extend_unique_reason_codes(
                &mut attempted_codes,
                &mut attempted_seen,
                parse_reason_codes_array(event, "recoveredReasonCodes"),
            );
        }

        let mut recovered_codes = Vec::<String>::new();
        let mut recovered_seen = HashSet::<String>::new();
        extend_unique_reason_codes(
            &mut recovered_codes,
            &mut recovered_seen,
            parse_reason_codes_array(event, "recoveredReasonCodes"),
        );
        extend_unique_reason_codes(
            &mut recovered_codes,
            &mut recovered_seen,
            parse_reason_codes_array(event, "recoveredReasonCode"),
        );

        for reason_code in attempted_codes {
            let entry = aggregates.entry(reason_code).or_default();
            entry.attempts += 1;
        }

        for reason_code in recovered_codes {
            let entry = aggregates.entry(reason_code).or_default();
            entry.successes += 1;
            if let Some(ts) = timestamp.as_deref() {
                let should_replace = match entry.last_recovered_at.as_deref() {
                    Some(current) => ts > current,
                    None => true,
                };
                if should_replace {
                    entry.last_recovered_at = Some(ts.to_string());
                }
            }
        }
    }

    aggregates
}

pub(super) fn summarize_reason_code_breakdown(
    events: &[Value],
    event_type: &str,
    limit: usize,
) -> Vec<RuntimeReasonCodeSummaryItem> {
    let safe_limit = limit.max(1).min(100);
    let mut aggregates = HashMap::<String, ReasonCodeAggregate>::new();
    let recovery_aggregates = collect_reason_code_recovery_aggregates(events);

    for event in events {
        let current_event_type = event
            .get("eventType")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if current_event_type != event_type {
            continue;
        }

        let failure_kind = parse_failure_kind(event);
        let mut reason_codes = parse_reason_codes(event);
        if reason_codes.is_empty() && !failure_kind.is_empty() {
            reason_codes.push(failure_kind.clone());
        }
        if reason_codes.is_empty() {
            continue;
        }

        let timestamp = event
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        let stage = event
            .get("stage")
            .and_then(Value::as_str)
            .map(str::to_string);
        let sample_reason = event
            .get("reason")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);

        for reason_code in reason_codes {
            let reason_code_failure_kind = normalize_failure_kind_label(&reason_code);
            let entry = aggregates.entry(reason_code).or_default();
            entry.count += 1;
            if !failure_kind.is_empty() {
                let should_replace = match entry.failure_kind.as_deref() {
                    Some(current) => current == "Unknown" && failure_kind != "Unknown",
                    None => true,
                };
                if should_replace {
                    entry.failure_kind = Some(failure_kind.clone());
                }
            } else if entry.failure_kind.is_none()
                && let Some(normalized) = reason_code_failure_kind.clone()
            {
                entry.failure_kind = Some(normalized);
            }
            if entry.sample_reason.is_none() && sample_reason.is_some() {
                entry.sample_reason = sample_reason.clone();
            }
            if let Some(ts) = timestamp.as_deref() {
                let should_replace = match entry.latest_timestamp.as_deref() {
                    Some(current) => ts > current,
                    None => true,
                };
                if should_replace {
                    entry.latest_timestamp = Some(ts.to_string());
                    entry.latest_stage = stage.clone();
                }
            } else if entry.latest_stage.is_none() && stage.is_some() {
                entry.latest_stage = stage.clone();
            }
        }
    }

    let mut summary = aggregates
        .into_iter()
        .map(|(reason_code, aggregate)| {
            let recovery = recovery_aggregates.get(&reason_code);
            let reason_codes = vec![reason_code.clone()];
            RuntimeReasonCodeSummaryItem {
                reason_code,
                reason_codes,
                count: aggregate.count,
                failure_kind: aggregate.failure_kind,
                latest_stage: aggregate.latest_stage,
                latest_timestamp: aggregate.latest_timestamp,
                sample_reason: aggregate.sample_reason,
                recovery_attempts: recovery
                    .and_then(|item| (item.attempts > 0).then_some(item.attempts)),
                recovery_successes: recovery
                    .and_then(|item| (item.successes > 0).then_some(item.successes)),
                last_recovered_at: recovery.and_then(|item| item.last_recovered_at.clone()),
            }
        })
        .collect::<Vec<_>>();

    summary.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.reason_code.cmp(&b.reason_code))
    });
    summary.truncate(safe_limit);
    summary
}

pub(super) fn summarize_member_score_tuning(
    events: &[Value],
    current_policy: RuntimeMemberScorePolicyItem,
) -> RuntimeMemberScoreTuningSummary {
    let mut file_accuracy_samples = Vec::<f64>::new();
    let mut work_ids = std::collections::HashSet::<String>::new();
    let mut rework_work_ids = std::collections::HashSet::<String>::new();
    let mut blocked_work_samples = 0usize;

    for event in events {
        let event_type = event
            .get("eventType")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if event_type == "work.file_accuracy"
            && event
                .get("orgLevel")
                .and_then(Value::as_str)
                .unwrap_or_default()
                == "worker"
            || event
                .get("orgLevel")
                .and_then(Value::as_str)
                .unwrap_or_default()
                == "member"
        {
            if let Some(ratio) = event.get("correctFileRatio").and_then(Value::as_f64) {
                file_accuracy_samples.push(ratio.clamp(0.0, 1.0));
            }
            if let Some(work_id) = event.get("workId").and_then(Value::as_str) {
                let normalized = work_id.trim().to_string();
                if !normalized.is_empty() {
                    if normalized.contains("-readjust-") {
                        rework_work_ids.insert(normalized.clone());
                    }
                    work_ids.insert(normalized);
                }
            }
            continue;
        }

        if event_type == "stage.execution.blocked"
            && event
                .get("stage")
                .and_then(Value::as_str)
                .unwrap_or_default()
                == "WORK"
        {
            let failure_kind = parse_failure_kind(event);
            if matches!(
                failure_kind.as_str(),
                "ScopeViolation"
                    | "TargetFileCoverageLow"
                    | "VerificationCommandMissing"
                    | "VerificationCommandFailed"
                    | "VerificationCommandTimeout"
                    | "VerificationCommandSpawnFailed"
            ) {
                blocked_work_samples += 1;
            }
            if let Some(work_id) = event.get("workId").and_then(Value::as_str) {
                let normalized = work_id.trim().to_string();
                if !normalized.is_empty() {
                    if normalized.contains("-readjust-") {
                        rework_work_ids.insert(normalized.clone());
                    }
                    work_ids.insert(normalized);
                }
            }
        }
    }

    let avg_file_accuracy = mean_f64(&file_accuracy_samples);
    let sample_count = file_accuracy_samples.len() + blocked_work_samples;
    let blocked_rate = if sample_count == 0 {
        0.0
    } else {
        blocked_work_samples as f64 / sample_count as f64
    };
    let rework_rate = if work_ids.is_empty() {
        0.0
    } else {
        rework_work_ids.len() as f64 / work_ids.len() as f64
    };

    let mut recommended = current_policy.clone();
    let mut reasons = Vec::<String>::new();

    if blocked_rate >= 0.35 {
        recommended.backend_fallback_bonus = (recommended.backend_fallback_bonus - 1).max(0);
        recommended.rag_fallback_bonus = (recommended.rag_fallback_bonus - 1).max(0);
        recommended.frontend_fallback_bonus = (recommended.frontend_fallback_bonus - 1).max(0);
        recommended.quality_match_bonus += 1;
        reasons.push(
            "WORK 차단률이 높아 fallback 보너스를 낮추고 quality match를 강화했습니다.".to_string(),
        );
    } else if blocked_rate <= 0.1 && avg_file_accuracy >= 0.85 && sample_count >= 12 {
        recommended.backend_match_bonus += 1;
        recommended.rag_match_bonus += 1;
        recommended.frontend_match_bonus += 1;
        recommended.quality_fallback_bonus = (recommended.quality_fallback_bonus - 1).max(0);
        reasons.push("정확도/안정성이 높아 도메인 match 보너스를 소폭 상향했습니다.".to_string());
    }

    if rework_rate >= 0.25 {
        recommended.high_risk_bonus += 1;
        recommended.quality_match_bonus += 1;
        reasons.push("재작업 비율이 높아 high-risk/quality 가중치를 강화했습니다.".to_string());
    }

    let confidence = if sample_count >= 30 {
        "high"
    } else if sample_count >= 12 {
        "medium"
    } else {
        "low"
    }
    .to_string();

    let recommendation_reason = if reasons.is_empty() {
        "샘플을 더 수집한 뒤 조정하는 것이 안전합니다.".to_string()
    } else {
        reasons.join(" / ")
    };

    RuntimeMemberScoreTuningSummary {
        sample_count,
        blocked_rate,
        avg_file_accuracy,
        rework_rate,
        confidence,
        recommendation_reason,
        current: current_policy,
        recommended,
    }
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
        RuntimeMemberScorePolicyItem, extract_provider_usage_input_tokens,
        summarize_context_warnings, summarize_member_score_tuning, summarize_reason_code_breakdown,
        summarize_stage_input_token_calibration, summarize_stage_input_tokens,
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

    #[test]
    fn summarize_context_warnings_filters_degraded_events_only() {
        let events = vec![
            json!({"eventType":"context.degraded","timestamp":"2026-01-01T00:00:01Z","stage":"WORK","agent":"lead-1","reasonCodes":["RagMissing"],"reasons":["rag 없음"]}),
            json!({"eventType":"stage.input.tokens","stage":"WORK","inputTokens":120}),
            json!({"eventType":"context.degraded","timestamp":"2026-01-01T00:00:02Z","stage":"REVIEW","agent":"chief-1","reasonCodes":["PlanMissing"],"reasons":["plan 없음"]}),
        ];
        let warnings = summarize_context_warnings(&events, 10);
        assert_eq!(warnings.len(), 2);
        assert_eq!(warnings[0].stage, "REVIEW");
        assert_eq!(
            warnings[0].primary_reason_code.as_deref(),
            Some("PlanContextMissing")
        );
        assert_eq!(warnings[1].stage, "WORK");
        assert_eq!(
            warnings[1].primary_reason_code.as_deref(),
            Some("RagContextMissing")
        );
        assert_eq!(
            warnings[1].reason_code.as_deref(),
            Some("RagContextMissing")
        );
    }

    #[test]
    fn summarize_reason_code_breakdown_aggregates_reason_codes_and_failure_kind_fallback() {
        let events = vec![
            json!({
                "eventType":"stage.execution.blocked",
                "timestamp":"2026-01-01T00:00:01Z",
                "reasonCodes":["ScopeViolation","OutOfScopePath"],
                "failureKind":"ScopeViolation",
                "reason":"failureKind=ScopeViolation targetFiles 범위를 벗어난 변경"
            }),
            json!({
                "eventType":"stage.execution.blocked",
                "timestamp":"2026-01-01T00:00:02Z",
                "reason":"검증 실패 reasonCodes=[VerificationCommandFailed] detail=exit=1"
            }),
            json!({
                "eventType":"stage.execution.blocked",
                "timestamp":"2026-01-01T00:00:03Z",
                "failureKind":"TargetFileCoverageLow",
                "reason":"targetFiles 적중률 미달"
            }),
        ];

        let summary = summarize_reason_code_breakdown(&events, "stage.execution.blocked", 10);
        let by_code = summary
            .iter()
            .map(|item| (item.reason_code.as_str(), item.count))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(by_code.get("ScopeViolation"), Some(&1));
        assert_eq!(by_code.get("OutOfScopePath"), Some(&1));
        assert_eq!(by_code.get("VerificationCommandFailed"), Some(&1));
        assert_eq!(by_code.get("TargetFileCoverageLow"), Some(&1));
    }

    #[test]
    fn summarize_reason_code_breakdown_merges_failure_kind_even_when_reason_codes_exist() {
        let events = vec![json!({
            "eventType":"stage.execution.blocked",
            "timestamp":"2026-01-01T00:00:01Z",
            "stage":"WORK",
            "reasonCodes":["OutOfScopePath"],
            "failureKind":"ScopeViolation",
            "reason":"targetFiles 범위 밖 소스 변경 감지"
        })];

        let summary = summarize_reason_code_breakdown(&events, "stage.execution.blocked", 10);
        let by_code = summary
            .iter()
            .map(|item| (item.reason_code.as_str(), item.count))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(by_code.get("OutOfScopePath"), Some(&1));
        assert_eq!(by_code.get("ScopeViolation"), Some(&1));
    }

    #[test]
    fn summarize_reason_code_breakdown_merges_reason_codes_from_all_sources() {
        let events = vec![json!({
            "eventType":"stage.execution.blocked",
            "timestamp":"2026-01-01T00:00:01Z",
            "reasonCodes":["OutOfScopePath"],
            "reasonCode":"verification_command_failed",
            "failureKind":"scope_violation",
            "reason":"검증 실패 reasonCodes=[TargetFilesEmpty]"
        })];

        let summary = summarize_reason_code_breakdown(&events, "stage.execution.blocked", 10);
        let by_code = summary
            .iter()
            .map(|item| (item.reason_code.as_str(), item))
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(by_code.len(), 4);

        let scope = by_code
            .get("ScopeViolation")
            .copied()
            .expect("ScopeViolation summary missing");
        assert_eq!(scope.count, 1);
        assert_eq!(scope.failure_kind.as_deref(), Some("ScopeViolation"));
        assert_eq!(scope.reason_codes, vec!["ScopeViolation".to_string()]);

        let verification = by_code
            .get("VerificationCommandFailed")
            .copied()
            .expect("VerificationCommandFailed summary missing");
        assert_eq!(verification.count, 1);
        assert_eq!(
            verification.reason_codes,
            vec!["VerificationCommandFailed".to_string()]
        );

        let target_files = by_code
            .get("TargetFilesEmpty")
            .copied()
            .expect("TargetFilesEmpty summary missing");
        assert_eq!(target_files.count, 1);

        let out_of_scope = by_code
            .get("OutOfScopePath")
            .copied()
            .expect("OutOfScopePath summary missing");
        assert_eq!(out_of_scope.count, 1);
    }

    #[test]
    fn summarize_reason_code_breakdown_tracks_recovery_metadata() {
        let events = vec![
            json!({
                "eventType":"context.degraded",
                "timestamp":"2026-01-01T00:00:01Z",
                "stage":"WORK",
                "reasonCodes":["RagMissing"]
            }),
            json!({
                "eventType":"context.recovery",
                "timestamp":"2026-01-01T00:00:02Z",
                "reasonCodes":["rag_context_missing"],
                "recoveredReasonCodes":["RagContextMissing"]
            }),
            json!({
                "eventType":"context.degraded",
                "timestamp":"2026-01-01T00:00:03Z",
                "stage":"REVIEW",
                "reason":"degraded reasonCodes=[ragcontextmissing]"
            }),
        ];

        let summary = summarize_reason_code_breakdown(&events, "context.degraded", 10);
        assert_eq!(summary.len(), 1);
        assert_eq!(summary[0].reason_code, "RagContextMissing");
        assert_eq!(summary[0].count, 2);
        assert_eq!(summary[0].latest_stage.as_deref(), Some("REVIEW"));
        assert_eq!(summary[0].recovery_attempts, Some(1));
        assert_eq!(summary[0].recovery_successes, Some(1));
        assert_eq!(
            summary[0].last_recovered_at.as_deref(),
            Some("2026-01-01T00:00:02Z")
        );
    }

    #[test]
    fn summarize_reason_code_breakdown_tracks_recovery_from_string_fields() {
        let events = vec![
            json!({
                "eventType":"context.degraded",
                "timestamp":"2026-01-01T00:00:01Z",
                "stage":"WORK",
                "reasonCode":"rag_context_missing"
            }),
            json!({
                "eventType":"context.degraded",
                "timestamp":"2026-01-01T00:00:02Z",
                "stage":"PLAN",
                "reasonCode":"plan_missing"
            }),
            json!({
                "eventType":"context.recovery",
                "timestamp":"2026-01-01T00:00:03Z",
                "reasonCodes":"rag_context_missing,plan_missing",
                "recoveredReasonCode":"rag_context_missing",
                "reason":"재시도 reasonCode=PlanMissing"
            }),
        ];

        let summary = summarize_reason_code_breakdown(&events, "context.degraded", 10);
        let by_code = summary
            .iter()
            .map(|item| (item.reason_code.as_str(), item))
            .collect::<std::collections::HashMap<_, _>>();

        let rag = by_code
            .get("RagContextMissing")
            .copied()
            .expect("RagContextMissing summary missing");
        assert_eq!(rag.recovery_attempts, Some(1));
        assert_eq!(rag.recovery_successes, Some(1));
        assert_eq!(
            rag.last_recovered_at.as_deref(),
            Some("2026-01-01T00:00:03Z")
        );

        let plan = by_code
            .get("PlanContextMissing")
            .copied()
            .expect("PlanContextMissing summary missing");
        assert_eq!(plan.recovery_attempts, Some(1));
        assert_eq!(plan.recovery_successes, None);
    }

    #[test]
    fn summarize_member_score_tuning_applies_high_blocked_adjustment() {
        let events = vec![
            json!({"eventType":"stage.execution.blocked","stage":"WORK","failureKind":"ScopeViolation","workId":"work-1"}),
            json!({"eventType":"stage.execution.blocked","stage":"WORK","failureKind":"TargetFileCoverageLow","workId":"work-2"}),
            json!({"eventType":"work.file_accuracy","orgLevel":"worker","correctFileRatio":0.4,"workId":"work-3"}),
        ];
        let current = RuntimeMemberScorePolicyItem {
            base_implementation_profile_bonus: 2,
            backend_match_bonus: 6,
            backend_fallback_bonus: 1,
            rag_match_bonus: 6,
            rag_fallback_bonus: 1,
            frontend_match_bonus: 6,
            frontend_fallback_bonus: 1,
            quality_match_bonus: 4,
            quality_fallback_bonus: 1,
            high_risk_bonus: 2,
        };
        let summary = summarize_member_score_tuning(&events, current);
        assert!(summary.blocked_rate > 0.6);
        assert!(summary.recommended.quality_match_bonus >= 5);
    }
}
