use crate::domain::project::entities::DepartmentCategory;
use crate::domain::project::proposal::Impact;
use crate::domain::project::task::{Task, TaskStatus};

// ---------------------------------------------------------------------------
// PatrolSuggestion
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct PatrolSuggestion {
    pub title: String,
    pub description: String,
    pub estimated_impact: Impact,
    pub suggestion_type: String,
}

// ---------------------------------------------------------------------------
// PatrolResult (returned to callers)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, serde::Serialize)]
pub struct PatrolResult {
    pub suggestions_count: usize,
    pub proposals_created: usize,
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Pure function — no I/O.  Analyzes department task data and produces
/// improvement suggestions (max 3).
pub fn analyze_department(
    category: &DepartmentCategory,
    tasks: &[Task],
    total_completed: u32,
    total_failed: u32,
) -> Vec<PatrolSuggestion> {
    let mut suggestions = Vec::new();

    // 1. High failure rate audit (> 30%)
    let total = total_completed + total_failed;
    if total > 0 {
        let failure_rate = f64::from(total_failed) / f64::from(total);
        if failure_rate > 0.3 {
            suggestions.push(PatrolSuggestion {
                title: "High failure rate audit".into(),
                description: format!(
                    "Failure rate is {:.0}% ({} failed / {} total). \
                     Review recent failures for common root causes.",
                    failure_rate * 100.0,
                    total_failed,
                    total,
                ),
                estimated_impact: Impact::High,
                suggestion_type: "audit".into(),
            });
        }
    }

    // 2. Stale queued tasks (created > 1 hour ago, still queued)
    let now = chrono::Utc::now();
    let stale_count = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Queued && (now - t.created_at).num_seconds() > 3600)
        .count();

    if stale_count > 0 {
        suggestions.push(PatrolSuggestion {
            title: "Stale task review".into(),
            description: format!(
                "{} task(s) have been queued for over 1 hour. \
                 Consider re-prioritizing or investigating blockers.",
                stale_count,
            ),
            estimated_impact: Impact::Medium,
            suggestion_type: "review".into(),
        });
    }

    // 3. Category-specific static suggestions
    if suggestions.len() < 3 {
        if let Some(cat_suggestion) = category_suggestion(category) {
            suggestions.push(cat_suggestion);
        }
    }

    suggestions.truncate(3);
    suggestions
}

fn category_suggestion(category: &DepartmentCategory) -> Option<PatrolSuggestion> {
    match category {
        DepartmentCategory::Backend => Some(PatrolSuggestion {
            title: "Backend test coverage check".into(),
            description: "Review test coverage for critical API endpoints and business logic."
                .into(),
            estimated_impact: Impact::Low,
            suggestion_type: "optimization".into(),
        }),
        DepartmentCategory::Frontend => Some(PatrolSuggestion {
            title: "Frontend accessibility review".into(),
            description: "Audit key user flows for WCAG 2.1 AA compliance and keyboard navigation."
                .into(),
            estimated_impact: Impact::Low,
            suggestion_type: "optimization".into(),
        }),
        DepartmentCategory::Qa => Some(PatrolSuggestion {
            title: "QA coverage gap analysis".into(),
            description: "Identify untested paths and edge cases in recent feature changes.".into(),
            estimated_impact: Impact::Medium,
            suggestion_type: "audit".into(),
        }),
        DepartmentCategory::DevOps => Some(PatrolSuggestion {
            title: "Pipeline health check".into(),
            description:
                "Review CI/CD pipeline for flaky tests, slow stages, and configuration drift."
                    .into(),
            estimated_impact: Impact::Low,
            suggestion_type: "optimization".into(),
        }),
        DepartmentCategory::Mobile => Some(PatrolSuggestion {
            title: "Mobile bundle size review".into(),
            description:
                "Audit app bundle size and identify opportunities for reducing build artifacts."
                    .into(),
            estimated_impact: Impact::Low,
            suggestion_type: "optimization".into(),
        }),
        DepartmentCategory::Design => Some(PatrolSuggestion {
            title: "Design token consistency check".into(),
            description: "Verify design token usage across components for visual consistency."
                .into(),
            estimated_impact: Impact::Low,
            suggestion_type: "review".into(),
        }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_task(status: TaskStatus, age_secs: i64) -> Task {
        Task {
            id: format!("t-{}", age_secs),
            project_id: "p".into(),
            department_id: "d".into(),
            proposal_id: None,
            assigned_agent_id: "a".into(),
            title: "T".into(),
            description: "D".into(),
            status,
            priority: crate::domain::project::task::TaskPriority::Normal,
            result: None,
            created_at: Utc::now() - chrono::Duration::seconds(age_secs),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
        }
    }

    #[test]
    fn high_failure_rate_triggers_audit() {
        let tasks = vec![make_task(TaskStatus::Failed, 10)];
        let suggestions = analyze_department(&DepartmentCategory::Backend, &tasks, 2, 5);
        assert!(
            suggestions
                .iter()
                .any(|s| s.title == "High failure rate audit")
        );
    }

    #[test]
    fn stale_queued_task_triggers_review() {
        let tasks = vec![make_task(TaskStatus::Queued, 7200)]; // 2 hours old
        let suggestions = analyze_department(&DepartmentCategory::Frontend, &tasks, 10, 0);
        assert!(suggestions.iter().any(|s| s.title == "Stale task review"));
    }

    #[test]
    fn healthy_department_gets_category_suggestion() {
        let tasks = vec![make_task(TaskStatus::Completed, 60)];
        let suggestions = analyze_department(&DepartmentCategory::Backend, &tasks, 10, 1);
        // Failure rate 1/11 < 30%, no stale tasks → only category suggestion
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].title, "Backend test coverage check");
    }

    #[test]
    fn empty_tasks_with_no_stats() {
        let suggestions = analyze_department(&DepartmentCategory::Qa, &[], 0, 0);
        // Only category suggestion
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].title, "QA coverage gap analysis");
    }

    #[test]
    fn max_three_suggestions() {
        // High failure + stale task + category = at most 3
        let tasks = vec![make_task(TaskStatus::Queued, 7200)];
        let suggestions = analyze_department(&DepartmentCategory::DevOps, &tasks, 2, 5);
        assert!(suggestions.len() <= 3);
    }

    #[test]
    fn unknown_category_no_static_suggestion() {
        let suggestions =
            analyze_department(&DepartmentCategory::Custom("data-eng".into()), &[], 10, 0);
        assert!(suggestions.is_empty());
    }
}
