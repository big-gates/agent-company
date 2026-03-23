use serde::{Deserialize, Serialize};

use crate::domain::project::task::{Task, TaskPriority};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DifficultyLevel {
    Low,
    Medium,
    High,
    Critical,
}

impl std::fmt::Display for DifficultyLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Low => write!(f, "low"),
            Self::Medium => write!(f, "medium"),
            Self::High => write!(f, "high"),
            Self::Critical => write!(f, "critical"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DifficultyScore {
    pub score: f64,
    pub level: DifficultyLevel,
    pub factors: Vec<String>,
}

// ---------------------------------------------------------------------------
// Scoring
// ---------------------------------------------------------------------------

/// High-complexity keywords that increase difficulty score.
const HIGH_KEYWORDS: &[&str] = &[
    "refactor entire",
    "migration",
    "security",
    "authentication",
    "authorization",
    "breaking change",
    "architecture",
    "redesign",
    "rewrite",
    "distributed",
    "consensus",
    "backward compat",
];

/// Medium-complexity keywords.
const MEDIUM_KEYWORDS: &[&str] = &[
    "integrate",
    "optimize",
    "performance",
    "concurrency",
    "async",
    "database",
    "schema",
    "api design",
];

/// Score a task's difficulty based on description, category, priority, and
/// whether it involves cross-department collaboration.
pub fn score(task: &Task, has_cross_dept_dependency: bool) -> DifficultyScore {
    let mut raw: f64 = 0.0;
    let mut factors = Vec::new();
    let text = format!("{} {}", task.title, task.description).to_lowercase();

    // 1. Description length / complexity
    let word_count = text.split_whitespace().count();
    if word_count > 200 {
        raw += 0.15;
        factors.push(format!("long description ({word_count} words)"));
    } else if word_count > 100 {
        raw += 0.08;
        factors.push(format!("moderate description ({word_count} words)"));
    }

    // 2. High-complexity keywords
    for kw in HIGH_KEYWORDS {
        if text.contains(kw) {
            raw += 0.15;
            factors.push(format!("keyword: {kw}"));
        }
    }

    // 3. Medium-complexity keywords
    for kw in MEDIUM_KEYWORDS {
        if text.contains(kw) {
            raw += 0.08;
            factors.push(format!("keyword: {kw}"));
        }
    }

    // 4. Category-based baseline
    match task.category.as_deref() {
        Some("test") => {
            raw += 0.05;
            factors.push("category: test (low baseline)".into());
        }
        Some("bug") | Some("bugfix") => {
            raw += 0.25;
            factors.push("category: bug (medium baseline)".into());
        }
        Some("feature") => {
            raw += 0.35;
            factors.push("category: feature (high baseline)".into());
        }
        Some("refactor") => {
            raw += 0.35;
            factors.push("category: refactor (high baseline)".into());
        }
        _ => {
            raw += 0.20;
            factors.push("category: default (medium baseline)".into());
        }
    }

    // 5. Priority boost
    match task.priority {
        TaskPriority::Critical => {
            raw += 0.15;
            factors.push("priority: critical".into());
        }
        TaskPriority::High => {
            raw += 0.10;
            factors.push("priority: high".into());
        }
        _ => {}
    }

    // 6. Cross-department dependency
    if has_cross_dept_dependency {
        raw += 0.15;
        factors.push("cross-department dependency".into());
    }

    // Clamp to [0.0, 1.0]
    let score = raw.clamp(0.0, 1.0);

    let level = if score >= 0.75 {
        DifficultyLevel::Critical
    } else if score >= 0.50 {
        DifficultyLevel::High
    } else if score >= 0.25 {
        DifficultyLevel::Medium
    } else {
        DifficultyLevel::Low
    };

    DifficultyScore {
        score,
        level,
        factors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::task::{Task, TaskPriority, TaskStatus};
    use chrono::Utc;

    fn make_task(title: &str, desc: &str, category: Option<&str>, priority: TaskPriority) -> Task {
        Task {
            id: "t1".into(),
            department_id: "d1".into(),
            project_id: "p1".into(),
            proposal_id: None,
            title: title.into(),
            description: desc.into(),
            assigned_agent_id: "a1".into(),
            status: TaskStatus::Queued,
            priority,
            category: category.map(String::from),
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            depends_on: vec![],
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
        }
    }

    #[test]
    fn simple_test_task_is_low() {
        let task = make_task(
            "add unit test",
            "write a small test",
            Some("test"),
            TaskPriority::Normal,
        );
        let result = score(&task, false);
        assert_eq!(result.level, DifficultyLevel::Low);
        assert!(result.score < 0.25);
    }

    #[test]
    fn feature_with_security_is_high() {
        let task = make_task(
            "auth feature",
            "implement authentication and authorization for the API",
            Some("feature"),
            TaskPriority::High,
        );
        let result = score(&task, false);
        assert!(result.score >= 0.50, "score={}", result.score);
        assert!(result.level == DifficultyLevel::High || result.level == DifficultyLevel::Critical);
    }

    #[test]
    fn cross_dept_boosts_score() {
        let task = make_task(
            "simple fix",
            "fix a typo",
            Some("bug"),
            TaskPriority::Normal,
        );
        let without = score(&task, false);
        let with = score(&task, true);
        assert!(with.score > without.score);
        assert!(with.factors.iter().any(|f| f.contains("cross-department")));
    }

    #[test]
    fn critical_refactor_entire_is_critical() {
        let task = make_task(
            "refactor entire codebase",
            "refactor entire module with breaking change and migration of database schema",
            Some("refactor"),
            TaskPriority::Critical,
        );
        let result = score(&task, true);
        assert_eq!(result.level, DifficultyLevel::Critical);
        assert!(result.score >= 0.75);
    }

    #[test]
    fn score_is_clamped_to_one() {
        let task = make_task(
            "refactor entire rewrite security migration architecture",
            "refactor entire rewrite security migration architecture redesign distributed consensus breaking change authentication authorization database schema optimize performance concurrency async integrate backward compat api design",
            Some("refactor"),
            TaskPriority::Critical,
        );
        let result = score(&task, true);
        assert!(result.score <= 1.0);
    }
}
