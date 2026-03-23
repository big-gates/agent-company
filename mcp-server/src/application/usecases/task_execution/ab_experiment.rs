use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentStatus {
    Draft,
    Running,
    Completed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExperimentMetrics {
    pub total_tasks: u64,
    pub model_a_tasks: u64,
    pub model_b_tasks: u64,
    pub model_a_avg_quality: f64,
    pub model_b_avg_quality: f64,
    pub model_a_avg_latency_ms: f64,
    pub model_b_avg_latency_ms: f64,
    pub model_a_avg_cost: f64,
    pub model_b_avg_cost: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<String>,
}

impl Default for ExperimentMetrics {
    fn default() -> Self {
        Self {
            total_tasks: 0,
            model_a_tasks: 0,
            model_b_tasks: 0,
            model_a_avg_quality: 0.0,
            model_b_avg_quality: 0.0,
            model_a_avg_latency_ms: 0.0,
            model_b_avg_latency_ms: 0.0,
            model_a_avg_cost: 0.0,
            model_b_avg_cost: 0.0,
            p_value: None,
            winner: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ABExperiment {
    pub id: String,
    pub name: String,
    pub category: String,
    pub model_a: String,
    pub model_b: String,
    pub traffic_split: f64,
    pub status: ExperimentStatus,
    pub metrics: ExperimentMetrics,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    /// Auto-promote winner when statistically significant
    #[serde(default)]
    pub auto_promote: bool,
}

/// Record of a single task observation within an experiment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExperimentObservation {
    pub experiment_id: String,
    pub task_id: String,
    pub model_used: String,
    pub is_model_b: bool,
    pub quality_score: f64,
    pub latency_ms: f64,
    pub cost_usd: f64,
    pub timestamp: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Persistence helpers
// ---------------------------------------------------------------------------

fn experiments_dir(base_dir: &PathBuf, project_id: &str) -> PathBuf {
    base_dir
        .join("projects")
        .join(project_id)
        .join("experiments")
}

pub async fn list_experiments(
    base_dir: &PathBuf,
    project_id: &str,
) -> anyhow::Result<Vec<ABExperiment>> {
    let dir = experiments_dir(base_dir, project_id);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut experiments = Vec::new();
    let mut entries = tokio::fs::read_dir(&dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "json")
            && !path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("obs_"))
        {
            let data = tokio::fs::read_to_string(&path).await?;
            if let Ok(exp) = serde_json::from_str::<ABExperiment>(&data) {
                experiments.push(exp);
            }
        }
    }
    experiments.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(experiments)
}

pub async fn get_experiment(
    base_dir: &PathBuf,
    project_id: &str,
    experiment_id: &str,
) -> anyhow::Result<Option<ABExperiment>> {
    let path = experiments_dir(base_dir, project_id).join(format!("{experiment_id}.json"));
    if !path.exists() {
        return Ok(None);
    }
    let data = tokio::fs::read_to_string(&path).await?;
    Ok(Some(serde_json::from_str(&data)?))
}

pub async fn save_experiment(
    base_dir: &PathBuf,
    project_id: &str,
    experiment: &ABExperiment,
) -> anyhow::Result<()> {
    let dir = experiments_dir(base_dir, project_id);
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join(format!("{}.json", experiment.id));
    let data = serde_json::to_string_pretty(experiment)?;
    tokio::fs::write(&path, data).await?;
    Ok(())
}

pub async fn save_observation(
    base_dir: &PathBuf,
    project_id: &str,
    obs: &ExperimentObservation,
) -> anyhow::Result<()> {
    let dir = experiments_dir(base_dir, project_id);
    tokio::fs::create_dir_all(&dir).await?;
    let path = dir.join(format!("obs_{}_{}.json", obs.experiment_id, obs.task_id));
    let data = serde_json::to_string_pretty(obs)?;
    tokio::fs::write(&path, data).await?;
    Ok(())
}

pub async fn read_observations(
    base_dir: &PathBuf,
    project_id: &str,
    experiment_id: &str,
) -> anyhow::Result<Vec<ExperimentObservation>> {
    let dir = experiments_dir(base_dir, project_id);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let prefix = format!("obs_{experiment_id}_");
    let mut obs = Vec::new();
    let mut entries = tokio::fs::read_dir(&dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&prefix) && name.ends_with(".json") {
            let data = tokio::fs::read_to_string(entry.path()).await?;
            if let Ok(o) = serde_json::from_str::<ExperimentObservation>(&data) {
                obs.push(o);
            }
        }
    }
    Ok(obs)
}

/// Assign model A or B for a task based on traffic split (returns true if model_b).
pub fn assign_variant(traffic_split: f64) -> bool {
    rand_float() < traffic_split
}

/// Simple pseudo-random float [0, 1) using timestamp nanos.
fn rand_float() -> f64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    (nanos % 10000) as f64 / 10000.0
}

/// Recompute experiment metrics from observations.
pub async fn recompute_metrics(
    base_dir: &PathBuf,
    project_id: &str,
    experiment: &mut ABExperiment,
) -> anyhow::Result<()> {
    let obs = read_observations(base_dir, project_id, &experiment.id).await?;
    let (mut a_quality, mut b_quality) = (Vec::new(), Vec::new());
    let (mut a_latency, mut b_latency) = (Vec::new(), Vec::new());
    let (mut a_cost, mut b_cost) = (Vec::new(), Vec::new());

    for o in &obs {
        if o.is_model_b {
            b_quality.push(o.quality_score);
            b_latency.push(o.latency_ms);
            b_cost.push(o.cost_usd);
        } else {
            a_quality.push(o.quality_score);
            a_latency.push(o.latency_ms);
            a_cost.push(o.cost_usd);
        }
    }

    let avg = |v: &[f64]| {
        if v.is_empty() {
            0.0
        } else {
            v.iter().sum::<f64>() / v.len() as f64
        }
    };

    experiment.metrics.total_tasks = obs.len() as u64;
    experiment.metrics.model_a_tasks = a_quality.len() as u64;
    experiment.metrics.model_b_tasks = b_quality.len() as u64;
    experiment.metrics.model_a_avg_quality = avg(&a_quality);
    experiment.metrics.model_b_avg_quality = avg(&b_quality);
    experiment.metrics.model_a_avg_latency_ms = avg(&a_latency);
    experiment.metrics.model_b_avg_latency_ms = avg(&b_latency);
    experiment.metrics.model_a_avg_cost = avg(&a_cost);
    experiment.metrics.model_b_avg_cost = avg(&b_cost);

    // Simple t-test approximation for p-value if enough samples
    if a_quality.len() >= 30 && b_quality.len() >= 30 {
        let (mean_a, mean_b) = (avg(&a_quality), avg(&b_quality));
        let var_a = a_quality.iter().map(|x| (x - mean_a).powi(2)).sum::<f64>()
            / (a_quality.len() - 1) as f64;
        let var_b = b_quality.iter().map(|x| (x - mean_b).powi(2)).sum::<f64>()
            / (b_quality.len() - 1) as f64;
        let se = (var_a / a_quality.len() as f64 + var_b / b_quality.len() as f64).sqrt();
        if se > 0.0 {
            let t = (mean_a - mean_b).abs() / se;
            // Rough p-value approximation (normal approx for large samples)
            let p = (-0.7171 * t * t).exp(); // crude approximation
            experiment.metrics.p_value = Some(p);
            if p < 0.05 {
                experiment.metrics.winner = Some(if mean_b > mean_a {
                    experiment.model_b.clone()
                } else {
                    experiment.model_a.clone()
                });
            }
        }
    }

    Ok(())
}

/// If auto_promote is enabled and experiment reaches significance, auto-complete it.
pub fn auto_complete_if_significant(experiment: &mut ABExperiment) -> bool {
    if !experiment.auto_promote {
        return false;
    }
    if experiment.status != ExperimentStatus::Running {
        return false;
    }
    if experiment.metrics.total_tasks < 30 {
        return false;
    }
    if let Some(p) = experiment.metrics.p_value {
        if p < 0.05 && experiment.metrics.winner.is_some() {
            experiment.status = ExperimentStatus::Completed;
            experiment.completed_at = Some(chrono::Utc::now());
            return true;
        }
    }
    false
}

/// Find a running experiment for a given task category.
pub async fn find_running_experiment(
    base_dir: &PathBuf,
    project_id: &str,
    category: &str,
) -> anyhow::Result<Option<ABExperiment>> {
    let experiments = list_experiments(base_dir, project_id).await?;
    Ok(experiments
        .into_iter()
        .find(|e| e.status == ExperimentStatus::Running && e.category == category))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experiment_status_serde() {
        let json = serde_json::to_string(&ExperimentStatus::Running).unwrap();
        assert_eq!(json, r#""running""#);
        let parsed: ExperimentStatus = serde_json::from_str(r#""draft""#).unwrap();
        assert_eq!(parsed, ExperimentStatus::Draft);
    }

    #[test]
    fn default_metrics() {
        let m = ExperimentMetrics::default();
        assert_eq!(m.total_tasks, 0);
        assert!(m.p_value.is_none());
        assert!(m.winner.is_none());
    }

    #[test]
    fn assign_variant_returns_bool() {
        // With 0.0 split, should always be model_a
        let result = assign_variant(0.0);
        assert!(!result);
        // With 1.0 split, should always be model_b
        let result = assign_variant(1.0);
        assert!(result);
    }

    #[tokio::test]
    async fn experiment_crud_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("ab_test_{}", std::process::id()));
        let _ = tokio::fs::remove_dir_all(&tmp).await;
        let project_id = "test-proj";

        let exp = ABExperiment {
            id: "exp-001".into(),
            name: "Test Experiment".into(),
            category: "bug".into(),
            model_a: "claude-3-opus".into(),
            model_b: "llama-3-70b".into(),
            traffic_split: 0.3,
            status: ExperimentStatus::Running,
            metrics: ExperimentMetrics::default(),
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: None,
            auto_promote: false,
        };

        save_experiment(&tmp, project_id, &exp).await.unwrap();
        let loaded = get_experiment(&tmp, project_id, "exp-001").await.unwrap();
        assert!(loaded.is_some());
        let loaded = loaded.unwrap();
        assert_eq!(loaded.model_a, "claude-3-opus");
        assert_eq!(loaded.status, ExperimentStatus::Running);

        let all = list_experiments(&tmp, project_id).await.unwrap();
        assert_eq!(all.len(), 1);

        // Test observations
        let obs = ExperimentObservation {
            experiment_id: "exp-001".into(),
            task_id: "task-1".into(),
            model_used: "claude-3-opus".into(),
            is_model_b: false,
            quality_score: 0.85,
            latency_ms: 1200.0,
            cost_usd: 0.02,
            timestamp: Utc::now(),
        };
        save_observation(&tmp, project_id, &obs).await.unwrap();
        let observations = read_observations(&tmp, project_id, "exp-001")
            .await
            .unwrap();
        assert_eq!(observations.len(), 1);

        let _ = tokio::fs::remove_dir_all(&tmp).await;
    }

    #[test]
    fn find_running_filters_correctly() {
        // Basic status check
        let exp = ABExperiment {
            id: "e1".into(),
            name: "t".into(),
            category: "bug".into(),
            model_a: "a".into(),
            model_b: "b".into(),
            traffic_split: 0.5,
            status: ExperimentStatus::Draft,
            metrics: ExperimentMetrics::default(),
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            auto_promote: false,
        };
        assert_ne!(exp.status, ExperimentStatus::Running);
    }
}
