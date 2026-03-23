use std::collections::HashMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::warn;
use uuid::Uuid;

use crate::domain::project::entities::Department;
use crate::domain::project::episode::Episode;

// ---------------------------------------------------------------------------
// Health report model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthReport {
    pub id: String,
    pub project_id: String,
    pub generated_at: DateTime<Utc>,
    pub metrics: OverallMetrics,
    pub trends: TrendComparison,
    pub top_agents: Vec<AgentRanking>,
    pub problematic_categories: Vec<CategoryIssue>,
    pub active_alerts_count: u32,
    pub recommendations: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OverallMetrics {
    pub total_tasks: u32,
    pub completed: u32,
    pub failed: u32,
    pub success_rate: f64,
    pub avg_duration_sec: f64,
    pub total_agents: u32,
    pub total_departments: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrendComparison {
    pub current_period_tasks: u32,
    pub previous_period_tasks: u32,
    pub current_success_rate: f64,
    pub previous_success_rate: f64,
    pub current_avg_duration: f64,
    pub previous_avg_duration: f64,
    pub tasks_direction: String,
    pub success_direction: String,
    pub duration_direction: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRanking {
    pub agent_id: String,
    pub department_id: String,
    pub success_rate: f64,
    pub total_tasks: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryIssue {
    pub category: String,
    pub success_rate: f64,
    pub avg_duration_sec: f64,
    pub task_count: u32,
    pub issue: String,
}

// ---------------------------------------------------------------------------
// Report generation
// ---------------------------------------------------------------------------

pub async fn generate_report(
    base_dir: &std::path::Path,
    project_id: &str,
    departments: &[Department],
    episodes: &[Episode],
    active_alerts_count: u32,
    total_agents: u32,
) -> Result<HealthReport> {
    let now = Utc::now();

    // Overall metrics
    let total_tasks = episodes.len() as u32;
    let completed = episodes.iter().filter(|e| e.outcome.is_success()).count() as u32;
    let failed = total_tasks - completed;
    let success_rate = if total_tasks > 0 {
        completed as f64 / total_tasks as f64 * 100.0
    } else {
        0.0
    };
    let avg_duration = if total_tasks > 0 {
        episodes.iter().map(|e| e.duration_sec as f64).sum::<f64>() / total_tasks as f64
    } else {
        0.0
    };

    let metrics = OverallMetrics {
        total_tasks,
        completed,
        failed,
        success_rate,
        avg_duration_sec: avg_duration,
        total_agents,
        total_departments: departments.len() as u32,
    };

    // Trend comparison (this week vs last week)
    let seven_days_ago = now - Duration::days(7);
    let fourteen_days_ago = now - Duration::days(14);

    let current_period: Vec<&Episode> = episodes
        .iter()
        .filter(|e| e.created_at >= seven_days_ago)
        .collect();
    let previous_period: Vec<&Episode> = episodes
        .iter()
        .filter(|e| e.created_at >= fourteen_days_ago && e.created_at < seven_days_ago)
        .collect();

    let current_success_rate = calc_success_rate(&current_period);
    let previous_success_rate = calc_success_rate(&previous_period);
    let current_avg_dur = calc_avg_duration(&current_period);
    let previous_avg_dur = calc_avg_duration(&previous_period);

    let trends = TrendComparison {
        current_period_tasks: current_period.len() as u32,
        previous_period_tasks: previous_period.len() as u32,
        current_success_rate,
        previous_success_rate,
        current_avg_duration: current_avg_dur,
        previous_avg_duration: previous_avg_dur,
        tasks_direction: direction(current_period.len() as f64, previous_period.len() as f64),
        success_direction: direction(current_success_rate, previous_success_rate),
        duration_direction: direction(previous_avg_dur, current_avg_dur), // lower is better
    };

    // Top agents by success rate (min 3 tasks)
    let mut agent_stats: HashMap<String, (u32, u32, String)> = HashMap::new(); // (success, total, dept)
    for ep in episodes {
        let entry =
            agent_stats
                .entry(ep.agent_id.clone())
                .or_insert((0, 0, ep.department_id.clone()));
        if ep.outcome.is_success() {
            entry.0 += 1;
        }
        entry.1 += 1;
    }

    let mut top_agents: Vec<AgentRanking> = agent_stats
        .iter()
        .filter(|(_, (_, total, _))| *total >= 3)
        .map(|(agent_id, (success, total, dept_id))| AgentRanking {
            agent_id: agent_id.clone(),
            department_id: dept_id.clone(),
            success_rate: *success as f64 / *total as f64 * 100.0,
            total_tasks: *total,
        })
        .collect();
    top_agents.sort_by(|a, b| {
        b.success_rate
            .partial_cmp(&a.success_rate)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    top_agents.truncate(5);

    // Problematic categories
    let mut cat_stats: HashMap<String, (u32, u32, Vec<u64>)> = HashMap::new(); // (success, total, durations)
    for ep in episodes {
        let cat = ep
            .task_category
            .clone()
            .unwrap_or_else(|| "uncategorized".into());
        let entry = cat_stats.entry(cat).or_insert((0, 0, vec![]));
        if ep.outcome.is_success() {
            entry.0 += 1;
        }
        entry.1 += 1;
        entry.2.push(ep.duration_sec);
    }

    let mut problematic_categories = Vec::new();
    for (cat, (success, total, durations)) in &cat_stats {
        if *total < 3 {
            continue;
        }
        let cat_success_rate = *success as f64 / *total as f64 * 100.0;
        let cat_avg_dur = durations.iter().sum::<u64>() as f64 / durations.len() as f64;

        if cat_success_rate < 50.0 {
            problematic_categories.push(CategoryIssue {
                category: cat.clone(),
                success_rate: cat_success_rate,
                avg_duration_sec: cat_avg_dur,
                task_count: *total,
                issue: format!("Low success rate ({:.0}%)", cat_success_rate),
            });
        } else if avg_duration > 0.0 && cat_avg_dur > avg_duration * 2.0 {
            problematic_categories.push(CategoryIssue {
                category: cat.clone(),
                success_rate: cat_success_rate,
                avg_duration_sec: cat_avg_dur,
                task_count: *total,
                issue: format!(
                    "Slow execution ({:.0}s avg, {:.1}x overall)",
                    cat_avg_dur,
                    cat_avg_dur / avg_duration,
                ),
            });
        }
    }

    // Recommendations
    let mut recommendations = Vec::new();
    for issue in &problematic_categories {
        if issue.success_rate < 50.0 {
            recommendations.push(format!(
                "Category '{}' has low success rate ({:.0}%). Consider assigning more capable agents or breaking down tasks.",
                issue.category, issue.success_rate,
            ));
        }
    }
    if success_rate < 70.0 && total_tasks > 5 {
        recommendations.push(
            "Overall success rate is below 70%. Review failed tasks for common patterns.".into(),
        );
    }
    if active_alerts_count > 5 {
        recommendations.push(format!(
            "{active_alerts_count} active alerts. Review and acknowledge resolved issues."
        ));
    }
    if trends.duration_direction == "down" {
        recommendations.push(
            "Task durations are increasing. Check for resource contention or complexity growth."
                .into(),
        );
    }

    let report = HealthReport {
        id: Uuid::new_v4().to_string(),
        project_id: project_id.to_string(),
        generated_at: now,
        metrics,
        trends,
        top_agents,
        problematic_categories,
        active_alerts_count,
        recommendations,
    };

    // Save report
    let dir = base_dir
        .join("projects")
        .join(project_id)
        .join("health-reports");
    fs::create_dir_all(&dir).await?;
    let path = dir.join(format!("{}.json", report.id));
    let json = serde_json::to_string_pretty(&report)?;
    fs::write(&path, format!("{json}\n")).await?;

    Ok(report)
}

pub async fn list_reports(
    base_dir: &std::path::Path,
    project_id: &str,
    limit: usize,
) -> Result<Vec<HealthReport>> {
    let dir = base_dir
        .join("projects")
        .join(project_id)
        .join("health-reports");
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut reports = Vec::new();
    let mut entries = match fs::read_dir(&dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(e).with_context(|| format!("failed to read dir: {}", dir.display()));
        }
    };

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        match fs::read_to_string(&path).await {
            Ok(data) => match serde_json::from_str::<HealthReport>(&data) {
                Ok(report) => reports.push(report),
                Err(e) => warn!("skipping malformed report {}: {e}", path.display()),
            },
            Err(e) => warn!("failed to read report {}: {e}", path.display()),
        }
    }

    reports.sort_by(|a, b| b.generated_at.cmp(&a.generated_at));
    if limit > 0 {
        reports.truncate(limit);
    }
    Ok(reports)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn calc_success_rate(episodes: &[&Episode]) -> f64 {
    if episodes.is_empty() {
        return 0.0;
    }
    let success = episodes.iter().filter(|e| e.outcome.is_success()).count();
    success as f64 / episodes.len() as f64 * 100.0
}

fn calc_avg_duration(episodes: &[&Episode]) -> f64 {
    if episodes.is_empty() {
        return 0.0;
    }
    episodes.iter().map(|e| e.duration_sec as f64).sum::<f64>() / episodes.len() as f64
}

fn direction(current: f64, previous: f64) -> String {
    if previous == 0.0 && current == 0.0 {
        "stable".into()
    } else if current > previous * 1.05 {
        "up".into()
    } else if current < previous * 0.95 {
        "down".into()
    } else {
        "stable".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::entities::{DepartmentCategory, DepartmentSettings};
    use crate::domain::project::episode::EpisodeOutcome;

    fn make_episode(success: bool, duration: u64, category: Option<&str>) -> Episode {
        Episode {
            id: Uuid::new_v4().to_string(),
            project_id: "p1".into(),
            department_id: "d1".into(),
            agent_id: "a1".into(),
            task_id: "t1".into(),
            task_title: "test".into(),
            outcome: if success {
                EpisodeOutcome::Success {
                    summary: "ok".into(),
                }
            } else {
                EpisodeOutcome::Failed {
                    reason: "err".into(),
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

    fn make_dept(id: &str) -> Department {
        Department {
            id: id.into(),
            project_id: "p1".into(),
            name: id.into(),
            description: None,
            category: DepartmentCategory::Backend,
            workdir: "/tmp".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: DepartmentSettings::default(),
        }
    }

    #[tokio::test]
    async fn generate_report_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let report = generate_report(
            &tmp.path().to_path_buf(),
            "p1",
            &[make_dept("d1")],
            &[],
            0,
            1,
        )
        .await
        .unwrap();

        assert_eq!(report.metrics.total_tasks, 0);
        assert_eq!(report.metrics.success_rate, 0.0);
    }

    #[tokio::test]
    async fn generate_report_with_data() {
        let tmp = tempfile::tempdir().unwrap();
        let episodes: Vec<Episode> = (0..8)
            .map(|_| make_episode(true, 60, Some("build")))
            .chain((0..2).map(|_| make_episode(false, 120, Some("test"))))
            .collect();

        let report = generate_report(
            &tmp.path().to_path_buf(),
            "p1",
            &[make_dept("d1")],
            &episodes,
            2,
            3,
        )
        .await
        .unwrap();

        assert_eq!(report.metrics.total_tasks, 10);
        assert_eq!(report.metrics.completed, 8);
        assert_eq!(report.metrics.failed, 2);
        assert!((report.metrics.success_rate - 80.0).abs() < 0.1);
        assert_eq!(report.active_alerts_count, 2);
    }

    #[tokio::test]
    async fn list_reports_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let reports = list_reports(&tmp.path().to_path_buf(), "p1", 10)
            .await
            .unwrap();
        assert!(reports.is_empty());
    }

    #[tokio::test]
    async fn generate_and_list_reports() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().to_path_buf();
        let episodes: Vec<Episode> = (0..5).map(|_| make_episode(true, 30, None)).collect();

        generate_report(&base, "p1", &[make_dept("d1")], &episodes, 0, 1)
            .await
            .unwrap();
        generate_report(&base, "p1", &[make_dept("d1")], &episodes, 0, 1)
            .await
            .unwrap();

        let reports = list_reports(&base, "p1", 10).await.unwrap();
        assert_eq!(reports.len(), 2);
    }

    #[test]
    fn direction_helper() {
        assert_eq!(direction(10.0, 5.0), "up");
        assert_eq!(direction(5.0, 10.0), "down");
        assert_eq!(direction(10.0, 10.0), "stable");
        assert_eq!(direction(0.0, 0.0), "stable");
    }
}
