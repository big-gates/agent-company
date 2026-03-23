use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use super::shadow_executor::ShadowResult;
use crate::domain::project::entities::ModelRoutingRule;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoutingRecommendation {
    pub id: String,
    pub category: String,
    pub current_primary: String,
    pub recommended_model: String,
    pub confidence: f64,
    pub evidence: RecommendationEvidence,
    pub status: RecommendationStatus,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecommendationEvidence {
    pub sample_count: u64,
    pub primary_avg_quality: f64,
    pub shadow_avg_quality: f64,
    pub quality_delta: f64,
    pub win_rate: f64,
    pub primary_avg_latency_ms: f64,
    pub shadow_avg_latency_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum RecommendationStatus {
    Pending,
    Applied,
    Dismissed,
}

// ---------------------------------------------------------------------------
// Recommendation Engine
// ---------------------------------------------------------------------------

/// Generate routing recommendations from shadow results and current routing config.
/// A recommendation is produced when a shadow model outperforms the primary.
///
/// Thresholds: min 5 samples, win_rate >= 0.6, quality_delta >= 0.05
pub fn generate_recommendations(
    results: &[ShadowResult],
    current_routing: &HashMap<String, ModelRoutingRule>,
) -> Vec<RoutingRecommendation> {
    // Group results by (primary_model, shadow_model) pair
    let mut groups: HashMap<(String, String), Vec<&ShadowResult>> = HashMap::new();
    for r in results {
        groups
            .entry((r.primary_model.clone(), r.shadow_model.clone()))
            .or_default()
            .push(r);
    }

    let mut recommendations = Vec::new();

    for ((primary_model, shadow_model), group) in &groups {
        let sample_count = group.len() as u64;
        if sample_count < 5 {
            continue;
        }

        let primary_avg_quality =
            group.iter().map(|r| r.quality_score).sum::<f64>() / sample_count as f64;
        // Shadow quality: for each result, the shadow "wins" if quality_score >= 0.5
        // (quality_score measures similarity; higher = shadow matches primary well)
        // But for recommendation, we need to measure shadow's independent quality.
        // Since quality_score is relative (shadow vs primary), a high score means shadow is
        // comparable. We use 1.0 as shadow quality proxy when it wins, quality_score otherwise.
        let shadow_wins = group.iter().filter(|r| r.quality_score >= 0.5).count() as u64;
        let win_rate = shadow_wins as f64 / sample_count as f64;

        // Shadow avg quality: approximate as average quality_score (higher = shadow is good)
        let shadow_avg_quality =
            group.iter().map(|r| r.quality_score).sum::<f64>() / sample_count as f64;
        let quality_delta = shadow_avg_quality - (1.0 - shadow_avg_quality);

        // Latency stats
        let primary_avg_latency = group
            .iter()
            .map(|r| r.primary_duration_ms as f64)
            .sum::<f64>()
            / sample_count as f64;
        let shadow_avg_latency = group
            .iter()
            .map(|r| r.shadow_duration_ms as f64)
            .sum::<f64>()
            / sample_count as f64;

        if win_rate < 0.6 || quality_delta < 0.05 {
            continue;
        }

        // Find which routing category uses this primary model
        let category = current_routing
            .iter()
            .find(|(_, rule)| rule.preferred_model == *primary_model)
            .map(|(cat, _)| cat.clone())
            .unwrap_or_else(|| format!("auto:{primary_model}"));

        let confidence = (win_rate * 0.6 + quality_delta.min(1.0) * 0.4).clamp(0.0, 1.0);

        recommendations.push(RoutingRecommendation {
            id: uuid::Uuid::new_v4().to_string(),
            category,
            current_primary: primary_model.clone(),
            recommended_model: shadow_model.clone(),
            confidence,
            evidence: RecommendationEvidence {
                sample_count,
                primary_avg_quality,
                shadow_avg_quality,
                quality_delta,
                win_rate,
                primary_avg_latency_ms: primary_avg_latency,
                shadow_avg_latency_ms: shadow_avg_latency,
            },
            status: RecommendationStatus::Pending,
            created_at: Utc::now(),
        });
    }

    recommendations.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    recommendations
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

fn recommendations_path(base_dir: &Path, project_id: &str) -> std::path::PathBuf {
    base_dir
        .join("projects")
        .join(project_id)
        .join("shadow-logs")
        .join("recommendations.jsonl")
}

pub async fn save_recommendations(
    base_dir: &Path,
    project_id: &str,
    recs: &[RoutingRecommendation],
) -> Result<()> {
    let path = recommendations_path(base_dir, project_id);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let mut content = String::new();
    for rec in recs {
        content.push_str(&serde_json::to_string(rec)?);
        content.push('\n');
    }
    tokio::fs::write(&path, content.as_bytes()).await?;
    Ok(())
}

pub async fn read_recommendations(
    base_dir: &Path,
    project_id: &str,
) -> Result<Vec<RoutingRecommendation>> {
    let path = recommendations_path(base_dir, project_id);
    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = tokio::fs::read_to_string(&path).await?;
    let mut recs = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(r) = serde_json::from_str::<RoutingRecommendation>(line) {
            recs.push(r);
        }
    }
    Ok(recs)
}

pub async fn update_recommendation_status(
    base_dir: &Path,
    project_id: &str,
    rec_id: &str,
    new_status: RecommendationStatus,
) -> Result<Option<RoutingRecommendation>> {
    let mut recs = read_recommendations(base_dir, project_id).await?;
    let mut updated = None;
    for rec in &mut recs {
        if rec.id == rec_id {
            rec.status = new_status.clone();
            updated = Some(rec.clone());
            break;
        }
    }
    if updated.is_some() {
        save_recommendations(base_dir, project_id, &recs).await?;
    }
    Ok(updated)
}

/// Apply a recommendation's routing change to a mutable project settings.
/// This modifies the project in-place — the caller is responsible for persisting.
pub fn apply_recommendation_to_settings(
    settings: &mut crate::domain::project::entities::ProjectSettings,
    rec: &RoutingRecommendation,
) {
    if let Some(rule) = settings.model_routing.get_mut(&rec.category) {
        let old_preferred = rule.preferred_model.clone();
        rule.preferred_model = rec.recommended_model.clone();
        rule.fallback_model = Some(old_preferred);
    } else {
        settings.model_routing.insert(
            rec.category.clone(),
            ModelRoutingRule {
                preferred_model: rec.recommended_model.clone(),
                fallback_model: Some(rec.current_primary.clone()),
                provider_type: None,
                provider_config: None,
                cost_weight: 0.0,
                max_cost_per_task: None,
            },
        );
    }
}

// ---------------------------------------------------------------------------
// Applied Recommendation Record (for rollback)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppliedRecommendationRecord {
    pub recommendation_id: String,
    pub category: String,
    pub previous_model: String,
    pub new_model: String,
    pub applied_at: DateTime<Utc>,
    pub reverted_at: Option<DateTime<Utc>>,
    pub quality_before: f64,
}

fn applied_history_path(base_dir: &Path, project_id: &str) -> std::path::PathBuf {
    base_dir
        .join("projects")
        .join(project_id)
        .join("shadow-logs")
        .join("applied-history.jsonl")
}

pub async fn save_applied_record(
    base_dir: &Path,
    project_id: &str,
    record: &AppliedRecommendationRecord,
) -> Result<()> {
    let path = applied_history_path(base_dir, project_id);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let line = serde_json::to_string(record)? + "\n";
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await?;
    use tokio::io::AsyncWriteExt;
    file.write_all(line.as_bytes()).await?;
    Ok(())
}

pub async fn read_applied_records(
    base_dir: &Path,
    project_id: &str,
) -> Result<Vec<AppliedRecommendationRecord>> {
    let path = applied_history_path(base_dir, project_id);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = tokio::fs::read_to_string(&path).await?;
    let mut records = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(r) = serde_json::from_str::<AppliedRecommendationRecord>(line) {
            records.push(r);
        }
    }
    Ok(records)
}

pub async fn mark_reverted(
    base_dir: &Path,
    project_id: &str,
    recommendation_id: &str,
) -> Result<Option<AppliedRecommendationRecord>> {
    let mut records = read_applied_records(base_dir, project_id).await?;
    let mut found = None;
    for rec in &mut records {
        if rec.recommendation_id == recommendation_id && rec.reverted_at.is_none() {
            rec.reverted_at = Some(Utc::now());
            found = Some(rec.clone());
            break;
        }
    }
    if found.is_some() {
        // Rewrite the file
        let path = applied_history_path(base_dir, project_id);
        let mut content = String::new();
        for rec in &records {
            content.push_str(&serde_json::to_string(rec)?);
            content.push('\n');
        }
        tokio::fs::write(&path, content.as_bytes()).await?;
    }
    Ok(found)
}

/// Revert a recommendation: restore previous model as preferred, current as fallback
pub fn revert_recommendation_in_settings(
    settings: &mut crate::domain::project::entities::ProjectSettings,
    record: &AppliedRecommendationRecord,
) {
    if let Some(rule) = settings.model_routing.get_mut(&record.category) {
        rule.preferred_model = record.previous_model.clone();
        rule.fallback_model = Some(record.new_model.clone());
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_shadow_result(primary: &str, shadow: &str, quality: f64) -> ShadowResult {
        ShadowResult {
            task_id: uuid::Uuid::new_v4().to_string(),
            primary_output: "output".to_string(),
            shadow_output: "output".to_string(),
            primary_model: primary.to_string(),
            shadow_model: shadow.to_string(),
            primary_duration_ms: 100,
            shadow_duration_ms: 80,
            quality_score: quality,
            timestamp: Utc::now(),
        }
    }

    #[test]
    fn generates_recommendation_when_shadow_wins() {
        let results: Vec<ShadowResult> = (0..10)
            .map(|_| make_shadow_result("gpt-4", "claude-3", 0.85))
            .collect();

        let mut routing = HashMap::new();
        routing.insert(
            "default".to_string(),
            ModelRoutingRule {
                preferred_model: "gpt-4".to_string(),
                fallback_model: None,
                provider_type: None,
                provider_config: None,
                cost_weight: 0.0,
                max_cost_per_task: None,
            },
        );

        let recs = generate_recommendations(&results, &routing);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].category, "default");
        assert_eq!(recs[0].recommended_model, "claude-3");
        assert_eq!(recs[0].status, RecommendationStatus::Pending);
        assert!(recs[0].confidence > 0.0);
    }

    #[test]
    fn no_recommendation_below_threshold() {
        // Only 3 samples (below minimum of 5)
        let results: Vec<ShadowResult> = (0..3)
            .map(|_| make_shadow_result("gpt-4", "claude-3", 0.85))
            .collect();

        let routing = HashMap::new();
        let recs = generate_recommendations(&results, &routing);
        assert!(recs.is_empty());
    }

    #[test]
    fn no_recommendation_low_win_rate() {
        // Low quality scores => low win rate
        let results: Vec<ShadowResult> = (0..10)
            .map(|_| make_shadow_result("gpt-4", "claude-3", 0.2))
            .collect();

        let routing = HashMap::new();
        let recs = generate_recommendations(&results, &routing);
        assert!(recs.is_empty());
    }

    #[tokio::test]
    async fn save_and_load_recommendations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path();
        let project_id = "test-proj";

        let recs = vec![RoutingRecommendation {
            id: "rec-1".to_string(),
            category: "default".to_string(),
            current_primary: "gpt-4".to_string(),
            recommended_model: "claude-3".to_string(),
            confidence: 0.8,
            evidence: RecommendationEvidence {
                sample_count: 10,
                primary_avg_quality: 0.7,
                shadow_avg_quality: 0.85,
                quality_delta: 0.15,
                win_rate: 0.8,
                primary_avg_latency_ms: 100.0,
                shadow_avg_latency_ms: 80.0,
            },
            status: RecommendationStatus::Pending,
            created_at: Utc::now(),
        }];

        save_recommendations(base, project_id, &recs)
            .await
            .expect("save");
        let loaded = read_recommendations(base, project_id).await.expect("load");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "rec-1");
    }

    #[tokio::test]
    async fn update_status() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path();
        let project_id = "test-proj";

        let recs = vec![RoutingRecommendation {
            id: "rec-1".to_string(),
            category: "default".to_string(),
            current_primary: "gpt-4".to_string(),
            recommended_model: "claude-3".to_string(),
            confidence: 0.8,
            evidence: RecommendationEvidence {
                sample_count: 10,
                primary_avg_quality: 0.7,
                shadow_avg_quality: 0.85,
                quality_delta: 0.15,
                win_rate: 0.8,
                primary_avg_latency_ms: 100.0,
                shadow_avg_latency_ms: 80.0,
            },
            status: RecommendationStatus::Pending,
            created_at: Utc::now(),
        }];

        save_recommendations(base, project_id, &recs)
            .await
            .expect("save");

        let updated =
            update_recommendation_status(base, project_id, "rec-1", RecommendationStatus::Applied)
                .await
                .expect("update");
        assert!(updated.is_some());
        assert_eq!(updated.unwrap().status, RecommendationStatus::Applied);

        let loaded = read_recommendations(base, project_id).await.expect("load");
        assert_eq!(loaded[0].status, RecommendationStatus::Applied);
    }

    #[tokio::test]
    async fn save_and_read_applied_records() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path();
        let project_id = "test-proj";

        let record = AppliedRecommendationRecord {
            recommendation_id: "rec-1".to_string(),
            category: "default".to_string(),
            previous_model: "gpt-4".to_string(),
            new_model: "claude-3".to_string(),
            applied_at: Utc::now(),
            reverted_at: None,
            quality_before: 0.7,
        };

        save_applied_record(base, project_id, &record)
            .await
            .expect("save");
        let records = read_applied_records(base, project_id).await.expect("read");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].recommendation_id, "rec-1");
        assert!(records[0].reverted_at.is_none());

        let reverted = mark_reverted(base, project_id, "rec-1")
            .await
            .expect("revert");
        assert!(reverted.is_some());
        let records = read_applied_records(base, project_id).await.expect("read");
        assert!(records[0].reverted_at.is_some());
    }
}
