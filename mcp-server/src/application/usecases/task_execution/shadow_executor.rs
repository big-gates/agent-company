use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::application::ports::model_provider::ModelProvider;

// ---------------------------------------------------------------------------
// ShadowModeConfig (domain type — also defined in entities.rs)
// ---------------------------------------------------------------------------

/// Result of a shadow execution comparing primary and shadow model outputs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShadowResult {
    pub task_id: String,
    pub primary_output: String,
    pub shadow_output: String,
    pub primary_model: String,
    pub shadow_model: String,
    pub primary_duration_ms: u64,
    pub shadow_duration_ms: u64,
    pub quality_score: f64,
    pub timestamp: chrono::DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// ShadowExecutor
// ---------------------------------------------------------------------------

/// Executes the same prompt against both a primary and shadow model provider,
/// compares results, and records quality metrics. Shadow results are not used
/// for the actual task — only the primary result is applied.
pub struct ShadowExecutor {
    primary: Arc<dyn ModelProvider>,
    shadow: Arc<dyn ModelProvider>,
    shadow_model_id: String,
}

impl ShadowExecutor {
    pub fn new(
        primary: Arc<dyn ModelProvider>,
        shadow: Arc<dyn ModelProvider>,
        shadow_model_id: String,
    ) -> Self {
        Self {
            primary,
            shadow,
            shadow_model_id,
        }
    }

    /// Execute a prompt against both providers in parallel.
    /// Returns (primary_output, shadow_result).
    pub async fn execute_with_shadow(
        &self,
        prompt: &str,
        system_prompt: &str,
        primary_model_id: Option<&str>,
        task_id: &str,
    ) -> Result<(String, ShadowResult)> {
        let prompt_owned = prompt.to_string();
        let sys_owned = system_prompt.to_string();
        let primary_model = primary_model_id.map(|s| s.to_string());
        let shadow_model = self.shadow_model_id.clone();

        let primary_provider = self.primary.clone();
        let shadow_provider = self.shadow.clone();

        let prompt_p = prompt_owned.clone();
        let sys_p = sys_owned.clone();
        let model_p = primary_model.clone();

        let prompt_s = prompt_owned;
        let sys_s = sys_owned;
        let model_s = shadow_model.clone();

        // Run both in parallel
        let (primary_result, shadow_result) = tokio::join!(
            async {
                let start = std::time::Instant::now();
                let result = primary_provider
                    .execute(&prompt_p, &sys_p, model_p.as_deref())
                    .await;
                (result, start.elapsed().as_millis() as u64)
            },
            async {
                let start = std::time::Instant::now();
                let result = shadow_provider
                    .execute(&prompt_s, &sys_s, Some(&model_s))
                    .await;
                (result, start.elapsed().as_millis() as u64)
            }
        );

        let (primary_out, primary_ms) = primary_result;
        let (shadow_out, shadow_ms) = shadow_result;

        let primary_text = primary_out.context("Primary provider failed")?;
        let shadow_text = shadow_out.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "Shadow provider failed, using empty output");
            String::new()
        });

        let quality = compute_quality_score(&primary_text, &shadow_text);

        let shadow_result = ShadowResult {
            task_id: task_id.to_string(),
            primary_output: truncate(&primary_text, 2000),
            shadow_output: truncate(&shadow_text, 2000),
            primary_model: primary_model.unwrap_or_else(|| "default".to_string()),
            shadow_model,
            primary_duration_ms: primary_ms,
            shadow_duration_ms: shadow_ms,
            quality_score: quality,
            timestamp: Utc::now(),
        };

        Ok((primary_text, shadow_result))
    }
}

/// Compute a rough quality score (0.0 - 1.0) comparing shadow output to primary.
/// Higher = shadow is more similar to primary (likely higher quality).
fn compute_quality_score(primary: &str, shadow: &str) -> f64 {
    if primary.is_empty() && shadow.is_empty() {
        return 1.0;
    }
    if shadow.is_empty() {
        return 0.0;
    }

    // Simple heuristics:
    // 1. Length ratio (penalize very different lengths)
    let len_ratio = if primary.len() >= shadow.len() {
        shadow.len() as f64 / primary.len().max(1) as f64
    } else {
        primary.len() as f64 / shadow.len().max(1) as f64
    };

    // 2. Shared word overlap (Jaccard-like)
    let primary_words: std::collections::HashSet<&str> = primary.split_whitespace().collect();
    let shadow_words: std::collections::HashSet<&str> = shadow.split_whitespace().collect();

    let intersection = primary_words.intersection(&shadow_words).count();
    let union = primary_words.union(&shadow_words).count();
    let word_overlap = if union > 0 {
        intersection as f64 / union as f64
    } else {
        0.0
    };

    // 3. Both produce non-empty output
    let completeness = if !primary.is_empty() && !shadow.is_empty() {
        1.0
    } else {
        0.5
    };

    // Weighted average
    (len_ratio * 0.2 + word_overlap * 0.6 + completeness * 0.2).clamp(0.0, 1.0)
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!(
            "{}...",
            &s[..s
                .char_indices()
                .take_while(|(i, _)| *i < max)
                .last()
                .map(|(i, _)| i)
                .unwrap_or(0)]
        )
    }
}

/// Save a shadow result to JSONL log.
pub async fn save_shadow_result(
    base_dir: &std::path::Path,
    project_id: &str,
    result: &ShadowResult,
) -> Result<()> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("shadow-logs")
        .join("shadow.jsonl");

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let line = serde_json::to_string(result)? + "\n";
    use tokio::io::AsyncWriteExt;
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await?;
    file.write_all(line.as_bytes()).await?;
    Ok(())
}

/// Read all shadow results for a project.
pub async fn read_shadow_results(
    base_dir: &std::path::Path,
    project_id: &str,
) -> Result<Vec<ShadowResult>> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("shadow-logs")
        .join("shadow.jsonl");

    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = tokio::fs::read_to_string(&path).await?;
    let mut results = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(r) = serde_json::from_str::<ShadowResult>(line) {
            results.push(r);
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_score_identical() {
        let score = compute_quality_score("hello world foo bar", "hello world foo bar");
        assert!((score - 1.0).abs() < 0.01);
    }

    #[test]
    fn quality_score_different() {
        let score = compute_quality_score("hello world", "completely different text here");
        assert!(score < 0.5);
    }

    #[test]
    fn quality_score_empty_shadow() {
        assert_eq!(compute_quality_score("hello", ""), 0.0);
    }

    #[test]
    fn quality_score_both_empty() {
        assert_eq!(compute_quality_score("", ""), 1.0);
    }

    #[test]
    fn truncate_basic() {
        assert_eq!(truncate("hello", 100), "hello");
        let long = "a".repeat(100);
        let t = truncate(&long, 10);
        assert!(t.len() <= 14); // 10 + "..."
    }
}
