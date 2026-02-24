use std::{collections::HashMap, path::Path};

use chrono::Utc;
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};

use crate::application::{
    dto::runtime::RuntimeStageInputTokenSummaryItem, errors::ApplicationError,
    ports::outbound::RuntimePaths,
};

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
    trim_ndjson_file(&metrics_path, max_entries).await?;
    Ok(())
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

fn percentile_nearest_rank(sorted_values: &[usize], percentile: u8) -> usize {
    if sorted_values.is_empty() {
        return 0;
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
