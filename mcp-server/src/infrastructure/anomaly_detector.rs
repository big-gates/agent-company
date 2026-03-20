use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::{Datelike, Utc};
use tokio::fs;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::domain::project::alert::{AlertSeverity, AlertType, ProjectAlert};
use crate::domain::project::entities::Department;
use crate::domain::project::episode::Episode;

// ---------------------------------------------------------------------------
// Alert persistence (JSONL)
// ---------------------------------------------------------------------------

fn alerts_dir(base_dir: &std::path::Path, project_id: &str) -> PathBuf {
    base_dir
        .join("projects")
        .join(project_id)
        .join("alerts")
}

fn alerts_file(base_dir: &std::path::Path, project_id: &str) -> PathBuf {
    alerts_dir(base_dir, project_id).join("alerts.jsonl")
}

pub async fn record_alert(base_dir: &std::path::Path, alert: &ProjectAlert) -> Result<()> {
    let dir = alerts_dir(base_dir, &alert.project_id);
    fs::create_dir_all(&dir).await?;
    let path = alerts_file(base_dir, &alert.project_id);
    let line = serde_json::to_string(alert)? + "\n";
    tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .with_context(|| format!("failed to open alerts file: {}", path.display()))?
        .write_all(line.as_bytes())
        .await
        .with_context(|| "failed to append alert")?;
    Ok(())
}

pub async fn read_alerts(
    base_dir: &std::path::Path,
    project_id: &str,
    include_acknowledged: bool,
    limit: usize,
) -> Result<Vec<ProjectAlert>> {
    let path = alerts_file(base_dir, project_id);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let data = fs::read_to_string(&path).await?;
    let mut alerts: Vec<ProjectAlert> = data
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();

    if !include_acknowledged {
        alerts.retain(|a| !a.acknowledged);
    }

    // Most recent first
    alerts.sort_by(|a, b| b.created_at.cmp(&a.created_at));

    if limit > 0 {
        alerts.truncate(limit);
    }
    Ok(alerts)
}

pub async fn acknowledge_alert(
    base_dir: &std::path::Path,
    project_id: &str,
    alert_id: &str,
) -> Result<bool> {
    let path = alerts_file(base_dir, project_id);
    if !path.exists() {
        return Ok(false);
    }
    let data = fs::read_to_string(&path).await?;
    let mut found = false;
    let mut lines = Vec::new();
    for line in data.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(mut alert) = serde_json::from_str::<ProjectAlert>(line) {
            if alert.id == alert_id && !alert.acknowledged {
                alert.acknowledged = true;
                alert.acknowledged_at = Some(Utc::now());
                found = true;
            }
            if let Ok(json) = serde_json::to_string(&alert) {
                lines.push(json);
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if found {
        let content = lines.join("\n") + "\n";
        fs::write(&path, content).await?;
    }
    Ok(found)
}

// ---------------------------------------------------------------------------
// Anomaly detection logic
// ---------------------------------------------------------------------------

pub async fn detect_anomalies(
    _base_dir: &std::path::Path,
    project_id: &str,
    departments: &[Department],
    episodes: &[Episode],
    budget_monthly_limit: Option<f64>,
    current_month_cost: f64,
) -> Vec<ProjectAlert> {
    let mut alerts = Vec::new();

    if episodes.is_empty() {
        return alerts;
    }

    // 1. Failure rate spike per department
    detect_failure_rate_spike(project_id, departments, episodes, &mut alerts);

    // 2. Duration anomaly per category
    detect_duration_anomaly(project_id, episodes, &mut alerts);

    // 3. Agent degradation
    detect_agent_degradation(project_id, episodes, &mut alerts);

    // 4. Budget burn rate
    if let Some(limit) = budget_monthly_limit {
        detect_budget_burn_rate(project_id, limit, current_month_cost, episodes, &mut alerts);
    }

    alerts
}

fn detect_failure_rate_spike(
    project_id: &str,
    departments: &[Department],
    episodes: &[Episode],
    alerts: &mut Vec<ProjectAlert>,
) {
    let total_success = episodes.iter().filter(|e| e.outcome.is_success()).count();
    let total = episodes.len();
    if total < 5 {
        return;
    }
    let overall_failure_rate = 1.0 - (total_success as f64 / total as f64);

    for dept in departments {
        let dept_episodes: Vec<&Episode> = episodes
            .iter()
            .filter(|e| e.department_id == dept.id)
            .collect();
        let recent: Vec<&&Episode> = dept_episodes.iter().rev().take(10).collect();
        if recent.len() < 3 {
            continue;
        }
        let recent_failures = recent.iter().filter(|e| !e.outcome.is_success()).count();
        let recent_failure_rate = recent_failures as f64 / recent.len() as f64;

        if recent_failure_rate > overall_failure_rate * 1.5 && recent_failure_rate > 0.3 {
            alerts.push(ProjectAlert {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                alert_type: AlertType::FailureRateSpike,
                severity: if recent_failure_rate > 0.7 {
                    AlertSeverity::Critical
                } else {
                    AlertSeverity::Warning
                },
                title: format!("High failure rate in {}", dept.name),
                description: format!(
                    "Recent failure rate {:.0}% (last {} tasks) vs overall {:.0}%",
                    recent_failure_rate * 100.0,
                    recent.len(),
                    overall_failure_rate * 100.0,
                ),
                department_id: Some(dept.id.clone()),
                agent_id: None,
                created_at: Utc::now(),
                acknowledged: false,
                acknowledged_at: None,
            });
        }
    }
}

fn detect_duration_anomaly(
    project_id: &str,
    episodes: &[Episode],
    alerts: &mut Vec<ProjectAlert>,
) {
    use std::collections::HashMap;

    let mut category_durations: HashMap<String, Vec<u64>> = HashMap::new();
    for ep in episodes {
        let cat = ep
            .task_category
            .clone()
            .unwrap_or_else(|| "uncategorized".to_string());
        category_durations
            .entry(cat)
            .or_default()
            .push(ep.duration_sec);
    }

    let overall_avg: f64 = if episodes.is_empty() {
        0.0
    } else {
        episodes.iter().map(|e| e.duration_sec as f64).sum::<f64>() / episodes.len() as f64
    };

    for (cat, durations) in &category_durations {
        if durations.len() < 3 {
            continue;
        }
        let recent: Vec<u64> = durations.iter().rev().take(5).copied().collect();
        let recent_avg = recent.iter().sum::<u64>() as f64 / recent.len() as f64;

        if recent_avg > overall_avg * 2.0 && overall_avg > 0.0 {
            alerts.push(ProjectAlert {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                alert_type: AlertType::DurationAnomaly,
                severity: AlertSeverity::Info,
                title: format!("Duration anomaly in category '{cat}'"),
                description: format!(
                    "Recent avg {:.0}s vs overall avg {:.0}s ({:.1}x slower)",
                    recent_avg,
                    overall_avg,
                    recent_avg / overall_avg,
                ),
                department_id: None,
                agent_id: None,
                created_at: Utc::now(),
                acknowledged: false,
                acknowledged_at: None,
            });
        }
    }
}

fn detect_agent_degradation(
    project_id: &str,
    episodes: &[Episode],
    alerts: &mut Vec<ProjectAlert>,
) {
    use std::collections::HashMap;

    let total_success = episodes.iter().filter(|e| e.outcome.is_success()).count();
    let overall_success_rate = if episodes.is_empty() {
        0.0
    } else {
        total_success as f64 / episodes.len() as f64
    };

    let mut agent_episodes: HashMap<String, Vec<&Episode>> = HashMap::new();
    for ep in episodes {
        agent_episodes
            .entry(ep.agent_id.clone())
            .or_default()
            .push(ep);
    }

    for (agent_id, eps) in &agent_episodes {
        let recent: Vec<&&Episode> = eps.iter().rev().take(5).collect();
        if recent.len() < 3 {
            continue;
        }
        let recent_successes = recent.iter().filter(|e| e.outcome.is_success()).count();
        let recent_success_rate = recent_successes as f64 / recent.len() as f64;

        if overall_success_rate - recent_success_rate > 0.3 {
            let dept_id = eps.last().map(|e| e.department_id.clone());
            alerts.push(ProjectAlert {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                alert_type: AlertType::AgentDegradation,
                severity: AlertSeverity::Warning,
                title: format!("Agent {agent_id} performance degraded"),
                description: format!(
                    "Recent success rate {:.0}% (last {} tasks) vs overall {:.0}%",
                    recent_success_rate * 100.0,
                    recent.len(),
                    overall_success_rate * 100.0,
                ),
                department_id: dept_id,
                agent_id: Some(agent_id.clone()),
                created_at: Utc::now(),
                acknowledged: false,
                acknowledged_at: None,
            });
        }
    }
}

fn detect_budget_burn_rate(
    project_id: &str,
    limit: f64,
    current_month_cost: f64,
    _episodes: &[Episode],
    alerts: &mut Vec<ProjectAlert>,
) {
    let now = Utc::now();
    let days_elapsed = now.day() as f64; // 1-based day of month
    if days_elapsed < 1.0 || limit <= 0.0 {
        return;
    }

    let projected = current_month_cost / days_elapsed * 30.0;
    let ratio = projected / limit;

    if ratio >= 1.5 {
        alerts.push(ProjectAlert {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            alert_type: AlertType::BudgetBurnRate,
            severity: AlertSeverity::Critical,
            title: "Budget burn rate critical".to_string(),
            description: format!(
                "Projected monthly cost ${:.0} exceeds {:.0}% of limit ${:.0}",
                projected,
                ratio * 100.0,
                limit,
            ),
            department_id: None,
            agent_id: None,
            created_at: Utc::now(),
            acknowledged: false,
            acknowledged_at: None,
        });
    } else if ratio >= 1.2 {
        alerts.push(ProjectAlert {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            alert_type: AlertType::BudgetBurnRate,
            severity: AlertSeverity::Warning,
            title: "Budget burn rate warning".to_string(),
            description: format!(
                "Projected monthly cost ${:.0} exceeds {:.0}% of limit ${:.0}",
                projected,
                ratio * 100.0,
                limit,
            ),
            department_id: None,
            agent_id: None,
            created_at: Utc::now(),
            acknowledged: false,
            acknowledged_at: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::entities::{DepartmentCategory, DepartmentSettings};
    use crate::domain::project::episode::EpisodeOutcome;

    fn make_episode(
        dept_id: &str,
        agent_id: &str,
        success: bool,
        duration: u64,
        category: Option<&str>,
    ) -> Episode {
        Episode {
            id: Uuid::new_v4().to_string(),
            project_id: "p1".into(),
            department_id: dept_id.into(),
            agent_id: agent_id.into(),
            task_id: "t1".into(),
            task_title: "test".into(),
            outcome: if success {
                EpisodeOutcome::Success {
                    summary: "ok".into(),
                }
            } else {
                EpisodeOutcome::Failed {
                    reason: "error".into(),
                }
            },
            files_changed: vec![],
            duration_sec: duration,
            created_at: Utc::now(),
            insights: vec![],
            trajectory: vec![],
            patch_accepted: None,
            feedback_reason: None,
            reviewer_decision: None,
            task_category: category.map(String::from),
        }
    }

    fn make_dept(id: &str, name: &str) -> Department {
        Department {
            id: id.into(),
            project_id: "p1".into(),
            name: name.into(),
            description: None,
            category: DepartmentCategory::Backend,
            workdir: "/tmp".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: DepartmentSettings::default(),
        }
    }

    #[tokio::test]
    async fn detect_failure_rate_spike_fires() {
        let depts = vec![make_dept("d1", "Backend")];
        let mut episodes: Vec<Episode> = (0..7)
            .map(|_| make_episode("d1", "a1", false, 10, None))
            .collect();
        episodes.extend((0..3).map(|_| make_episode("d1", "a1", true, 10, None)));
        episodes.extend((0..10).map(|_| make_episode("d2", "a2", true, 10, None)));

        let alerts = detect_anomalies(&PathBuf::from("/tmp"), "p1", &depts, &episodes, None, 0.0).await;
        assert!(
            alerts
                .iter()
                .any(|a| a.alert_type == AlertType::FailureRateSpike)
        );
    }

    #[tokio::test]
    async fn detect_agent_degradation_fires() {
        let depts = vec![make_dept("d1", "Backend")];
        let mut episodes: Vec<Episode> = (0..20)
            .map(|_| make_episode("d1", "good", true, 10, None))
            .collect();
        episodes.extend((0..5).map(|_| make_episode("d1", "bad", false, 10, None)));

        let alerts = detect_anomalies(&PathBuf::from("/tmp"), "p1", &depts, &episodes, None, 0.0).await;
        assert!(
            alerts
                .iter()
                .any(|a| a.alert_type == AlertType::AgentDegradation)
        );
    }

    #[tokio::test]
    async fn no_alerts_when_healthy() {
        let depts = vec![make_dept("d1", "Backend")];
        let episodes: Vec<Episode> = (0..10)
            .map(|_| make_episode("d1", "a1", true, 10, Some("build")))
            .collect();

        let alerts = detect_anomalies(&PathBuf::from("/tmp"), "p1", &depts, &episodes, None, 0.0).await;
        assert!(alerts.is_empty());
    }

    #[tokio::test]
    async fn record_and_read_alerts() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().to_path_buf();

        let alert = ProjectAlert {
            id: "a1".into(),
            project_id: "p1".into(),
            alert_type: AlertType::FailureRateSpike,
            severity: AlertSeverity::Warning,
            title: "test".into(),
            description: "test desc".into(),
            department_id: None,
            agent_id: None,
            created_at: Utc::now(),
            acknowledged: false,
            acknowledged_at: None,
        };

        record_alert(&base, &alert).await.unwrap();
        let read = read_alerts(&base, "p1", false, 10).await.unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].id, "a1");
    }

    #[tokio::test]
    async fn acknowledge_alert_works() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().to_path_buf();

        let alert = ProjectAlert {
            id: "a1".into(),
            project_id: "p1".into(),
            alert_type: AlertType::DurationAnomaly,
            severity: AlertSeverity::Info,
            title: "test".into(),
            description: "test".into(),
            department_id: None,
            agent_id: None,
            created_at: Utc::now(),
            acknowledged: false,
            acknowledged_at: None,
        };

        record_alert(&base, &alert).await.unwrap();
        let found = acknowledge_alert(&base, "p1", "a1").await.unwrap();
        assert!(found);

        let unacked = read_alerts(&base, "p1", false, 10).await.unwrap();
        assert!(unacked.is_empty());

        let all = read_alerts(&base, "p1", true, 10).await.unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].acknowledged);
    }

    #[tokio::test]
    async fn detect_budget_burn_rate_fires() {
        let depts = vec![make_dept("d1", "Backend")];
        // Need at least 1 episode for detect_anomalies to not short-circuit
        let episodes = vec![make_episode("d1", "a1", true, 10, None)];

        // budget limit = 100, current cost = 80
        // projected = 80 / day_of_month * 30 — on any day <= 20 this exceeds 120% of 100
        let alerts = detect_anomalies(
            &PathBuf::from("/tmp"),
            "p1",
            &depts,
            &episodes,
            Some(100.0),
            80.0,
        )
        .await;

        assert!(
            alerts
                .iter()
                .any(|a| a.alert_type == AlertType::BudgetBurnRate),
            "Expected BudgetBurnRate alert, got: {:?}",
            alerts.iter().map(|a| &a.alert_type).collect::<Vec<_>>()
        );
    }
}
