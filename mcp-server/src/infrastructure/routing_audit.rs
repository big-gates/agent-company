use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::AsyncWriteExt;

// ---------------------------------------------------------------------------
// Routing decision audit log
// ---------------------------------------------------------------------------

/// A recorded routing decision for audit/tracing purposes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoutingDecision {
    pub task_id: String,
    pub department_id: String,
    pub timestamp: DateTime<Utc>,
    pub difficulty_level: String,
    pub selected_model: String,
    pub selection_reason: RoutingReason,
    pub candidates: Vec<CandidateScore>,
}

/// Why a particular model was selected.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum RoutingReason {
    Optimizer {
        score: f64,
        cost_weight: f64,
    },
    Experiment {
        experiment_id: String,
        variant: String,
    },
    CategoryRule {
        category: String,
    },
    LearningFeedback {
        old_model: String,
        confidence: f64,
        evidence_tasks: u32,
    },
    Escalation {
        original_task_id: String,
        escalation_tier: String,
    },
    SuggestionDriven {
        suggestion_id: String,
        source: String,
    },
    Default,
}

/// A candidate model that was considered during routing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CandidateScore {
    pub model_id: String,
    pub score: f64,
    pub rejected: bool,
}

/// Append a routing decision to the JSONL audit log.
pub async fn record_decision(
    base_dir: &Path,
    project_id: &str,
    decision: &RoutingDecision,
) -> Result<()> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("routing-logs")
        .join("decisions.jsonl");

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .context("Failed to create routing-logs directory")?;
    }

    let line =
        serde_json::to_string(decision).context("Failed to serialize RoutingDecision")? + "\n";
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .context("Failed to open routing decision log")?;
    file.write_all(line.as_bytes())
        .await
        .context("Failed to write routing decision")?;
    Ok(())
}

/// Read the most recent N routing decisions for a project.
pub async fn read_decisions(
    base_dir: &Path,
    project_id: &str,
    limit: usize,
) -> Result<Vec<RoutingDecision>> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("routing-logs")
        .join("decisions.jsonl");

    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = tokio::fs::read_to_string(&path)
        .await
        .context("Failed to read routing decision log")?;

    let mut decisions = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(d) = serde_json::from_str::<RoutingDecision>(line) {
            decisions.push(d);
        }
    }

    // Return most recent N
    if decisions.len() > limit {
        decisions = decisions.split_off(decisions.len() - limit);
    }

    Ok(decisions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn record_and_read_roundtrip() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };

        let decision = RoutingDecision {
            task_id: "task-1".into(),
            department_id: "dept-1".into(),
            timestamp: Utc::now(),
            difficulty_level: "medium".into(),
            selected_model: "claude-sonnet".into(),
            selection_reason: RoutingReason::Default,
            candidates: vec![CandidateScore {
                model_id: "claude-sonnet".into(),
                score: 0.85,
                rejected: false,
            }],
        };

        record_decision(dir.path(), "proj-1", &decision).await.ok();
        let decisions = read_decisions(dir.path(), "proj-1", 50)
            .await
            .unwrap_or_default();
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].task_id, "task-1");
        assert_eq!(decisions[0].selected_model, "claude-sonnet");
    }

    #[tokio::test]
    async fn read_respects_limit() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };

        for i in 0..10 {
            let decision = RoutingDecision {
                task_id: format!("task-{i}"),
                department_id: "dept-1".into(),
                timestamp: Utc::now(),
                difficulty_level: "easy".into(),
                selected_model: "model-a".into(),
                selection_reason: RoutingReason::Default,
                candidates: vec![],
            };
            record_decision(dir.path(), "proj-1", &decision).await.ok();
        }

        let decisions = read_decisions(dir.path(), "proj-1", 5)
            .await
            .unwrap_or_default();
        assert_eq!(decisions.len(), 5);
        assert_eq!(decisions[0].task_id, "task-5");
    }

    #[tokio::test]
    async fn empty_project_returns_empty() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let decisions = read_decisions(dir.path(), "nonexistent", 50)
            .await
            .unwrap_or_default();
        assert!(decisions.is_empty());
    }

    #[tokio::test]
    async fn serializes_reason_variants() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };

        let decision = RoutingDecision {
            task_id: "task-opt".into(),
            department_id: "dept-1".into(),
            timestamp: Utc::now(),
            difficulty_level: "hard".into(),
            selected_model: "claude-opus".into(),
            selection_reason: RoutingReason::Optimizer {
                score: 0.92,
                cost_weight: 0.3,
            },
            candidates: vec![
                CandidateScore {
                    model_id: "claude-opus".into(),
                    score: 0.92,
                    rejected: false,
                },
                CandidateScore {
                    model_id: "claude-haiku".into(),
                    score: 0.71,
                    rejected: true,
                },
            ],
        };

        record_decision(dir.path(), "proj-1", &decision).await.ok();
        let decisions = read_decisions(dir.path(), "proj-1", 50)
            .await
            .unwrap_or_default();
        assert_eq!(decisions.len(), 1);
        assert!(matches!(
            decisions[0].selection_reason,
            RoutingReason::Optimizer { .. }
        ));
    }
}
