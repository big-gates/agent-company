use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::AsyncWriteExt;

// ---------------------------------------------------------------------------
// Autonomy decision audit log
// ---------------------------------------------------------------------------

/// A recorded autonomy decision for audit/tracing purposes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AutonomyDecision {
    pub id: String,
    pub project_id: String,
    pub timestamp: DateTime<Utc>,
    pub decision_type: AutonomyDecisionType,
    pub autonomy_level: u8,
    pub outcome: AutonomyOutcome,
}

/// The type of autonomous decision that was made.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AutonomyDecisionType {
    ProposalAutoApproval {
        proposal_id: String,
        risk_score: f64,
        impact: String,
    },
    ProposalManualApproval {
        proposal_id: String,
        user_comment: Option<String>,
    },
    ProposalManualRejection {
        proposal_id: String,
        user_comment: Option<String>,
    },
    QuestionAutoResolved {
        task_id: String,
        department_id: String,
        question: String,
        auto_response: String,
        had_options: bool,
    },
    QuestionManuallyAnswered {
        task_id: String,
        department_id: String,
        question: String,
        response: String,
    },
    SuggestionAutoExecuted {
        suggestion_id: String,
        action: String,
        priority: String,
        result: String,
    },
}

/// The outcome of an autonomy decision.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyOutcome {
    Success,
    Failed,
    Pending,
}

/// Append an autonomy decision to the JSONL audit log.
pub async fn record_decision(
    base_dir: &Path,
    project_id: &str,
    decision: &AutonomyDecision,
) -> Result<()> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("autonomy-logs")
        .join("decisions.jsonl");

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .context("Failed to create autonomy-logs directory")?;
    }

    let line =
        serde_json::to_string(decision).context("Failed to serialize AutonomyDecision")? + "\n";
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .context("Failed to open autonomy decision log")?;
    file.write_all(line.as_bytes())
        .await
        .context("Failed to write autonomy decision")?;
    Ok(())
}

/// Read the most recent N autonomy decisions for a project.
pub async fn read_decisions(
    base_dir: &Path,
    project_id: &str,
    limit: usize,
) -> Result<Vec<AutonomyDecision>> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("autonomy-logs")
        .join("decisions.jsonl");

    if !path.exists() {
        return Ok(Vec::new());
    }

    let content = tokio::fs::read_to_string(&path)
        .await
        .context("Failed to read autonomy decision log")?;

    let mut decisions = Vec::new();
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(d) = serde_json::from_str::<AutonomyDecision>(line) {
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

        let decision = AutonomyDecision {
            id: "dec-1".into(),
            project_id: "proj-1".into(),
            timestamp: Utc::now(),
            decision_type: AutonomyDecisionType::ProposalAutoApproval {
                proposal_id: "prop-1".into(),
                risk_score: 0.3,
                impact: "low".into(),
            },
            autonomy_level: 3,
            outcome: AutonomyOutcome::Success,
        };

        record_decision(dir.path(), "proj-1", &decision)
            .await
            .unwrap();
        let decisions = read_decisions(dir.path(), "proj-1", 50)
            .await
            .unwrap_or_default();
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].id, "dec-1");
        assert_eq!(decisions[0].autonomy_level, 3);
    }

    #[tokio::test]
    async fn read_respects_limit() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };

        for i in 0..10 {
            let decision = AutonomyDecision {
                id: format!("dec-{i}"),
                project_id: "proj-1".into(),
                timestamp: Utc::now(),
                decision_type: AutonomyDecisionType::QuestionAutoResolved {
                    task_id: format!("task-{i}"),
                    department_id: "dept-1".into(),
                    question: "Which option?".into(),
                    auto_response: "Option A".into(),
                    had_options: true,
                },
                autonomy_level: 3,
                outcome: AutonomyOutcome::Success,
            };
            record_decision(dir.path(), "proj-1", &decision)
                .await
                .unwrap();
        }

        let decisions = read_decisions(dir.path(), "proj-1", 5)
            .await
            .unwrap_or_default();
        assert_eq!(decisions.len(), 5);
        assert_eq!(decisions[0].id, "dec-5");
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
    async fn serializes_all_decision_types() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };

        let types = vec![
            AutonomyDecisionType::ProposalAutoApproval {
                proposal_id: "p1".into(),
                risk_score: 0.2,
                impact: "low".into(),
            },
            AutonomyDecisionType::ProposalManualApproval {
                proposal_id: "p2".into(),
                user_comment: Some("Looks good".into()),
            },
            AutonomyDecisionType::ProposalManualRejection {
                proposal_id: "p3".into(),
                user_comment: None,
            },
            AutonomyDecisionType::QuestionAutoResolved {
                task_id: "t1".into(),
                department_id: "d1".into(),
                question: "Which DB?".into(),
                auto_response: "PostgreSQL".into(),
                had_options: true,
            },
            AutonomyDecisionType::QuestionManuallyAnswered {
                task_id: "t2".into(),
                department_id: "d2".into(),
                question: "How to proceed?".into(),
                response: "Use approach B".into(),
            },
        ];

        for (i, dt) in types.into_iter().enumerate() {
            let decision = AutonomyDecision {
                id: format!("dec-{i}"),
                project_id: "proj-1".into(),
                timestamp: Utc::now(),
                decision_type: dt,
                autonomy_level: 4,
                outcome: AutonomyOutcome::Success,
            };
            record_decision(dir.path(), "proj-1", &decision)
                .await
                .unwrap();
        }

        let decisions = read_decisions(dir.path(), "proj-1", 50)
            .await
            .unwrap_or_default();
        assert_eq!(decisions.len(), 5);
    }

    #[test]
    fn try_auto_resolve_question_tests() {
        // Level 0-2: never auto-resolve
        assert_eq!(
            super::try_auto_resolve_question(0, "Which DB?", &["Postgres".into(), "MySQL".into()]),
            None
        );
        assert_eq!(
            super::try_auto_resolve_question(2, "Which DB?", &["Postgres".into()]),
            None
        );

        // Level 3: auto-resolve if options present (pick first)
        assert_eq!(
            super::try_auto_resolve_question(3, "Which DB?", &["Postgres".into(), "MySQL".into()]),
            Some("Postgres".into())
        );
        // Level 3: no options → no auto-resolve
        assert_eq!(
            super::try_auto_resolve_question(3, "How to proceed?", &[]),
            None
        );

        // Level 4: auto-resolve with options (pick first)
        assert_eq!(
            super::try_auto_resolve_question(4, "Which DB?", &["Postgres".into(), "MySQL".into()]),
            Some("Postgres".into())
        );
        // Level 4: no options → proceed with best judgment
        assert_eq!(
            super::try_auto_resolve_question(4, "How to proceed?", &[]),
            Some("Proceed with your best judgment.".into())
        );
    }
}

// ---------------------------------------------------------------------------
// Auto-resolve logic (pure function)
// ---------------------------------------------------------------------------

/// Determine if a question can be auto-resolved based on autonomy level.
///
/// Returns `Some(answer)` if auto-resolve is possible, `None` otherwise.
pub fn try_auto_resolve_question(
    autonomy_level: u8,
    _question: &str,
    options: &[String],
) -> Option<String> {
    match autonomy_level {
        0..=2 => None,
        3 => {
            if options.is_empty() {
                None
            } else {
                Some(options[0].clone())
            }
        }
        _ => {
            // Level 4+
            if options.is_empty() {
                Some("Proceed with your best judgment.".into())
            } else {
                Some(options[0].clone())
            }
        }
    }
}
