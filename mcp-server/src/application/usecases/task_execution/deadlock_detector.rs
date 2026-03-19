use crate::domain::project::task::Task;
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------------
// DeadlockReport
// ---------------------------------------------------------------------------

/// Result of deadlock detection: cycles + timed-out blocked tasks.
#[derive(Debug, Clone)]
pub struct DeadlockReport {
    /// Each cycle is a list of task IDs forming a dependency loop.
    pub cycles: Vec<Vec<String>>,
    /// Task IDs that have exceeded their block timeout.
    pub timed_out: Vec<String>,
}

/// Detect circular dependencies (DFS-based) and timed-out blocked tasks.
pub fn detect_deadlocks(tasks: &[Task]) -> DeadlockReport {
    let mut cycles = Vec::new();
    let mut timed_out = Vec::new();

    // Build adjacency: task_id -> list of dependency task_ids
    let task_map: HashMap<&str, &Task> = tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let adj: HashMap<&str, Vec<&str>> = tasks
        .iter()
        .map(|t| {
            let deps: Vec<&str> = t.depends_on.iter().map(|s| s.as_str()).collect();
            (t.id.as_str(), deps)
        })
        .collect();

    // DFS cycle detection
    let mut visited: HashSet<&str> = HashSet::new();
    let mut on_stack: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&str> = Vec::new();

    for task in tasks {
        if !visited.contains(task.id.as_str()) {
            dfs_cycle(
                task.id.as_str(),
                &adj,
                &mut visited,
                &mut on_stack,
                &mut stack,
                &mut cycles,
            );
        }
    }

    // Timeout detection
    for task in tasks {
        if task.is_block_timed_out() {
            timed_out.push(task.id.clone());
        }
    }

    // Drop unused binding
    let _ = task_map;

    DeadlockReport { cycles, timed_out }
}

fn dfs_cycle<'a>(
    node: &'a str,
    adj: &HashMap<&'a str, Vec<&'a str>>,
    visited: &mut HashSet<&'a str>,
    on_stack: &mut HashSet<&'a str>,
    stack: &mut Vec<&'a str>,
    cycles: &mut Vec<Vec<String>>,
) {
    visited.insert(node);
    on_stack.insert(node);
    stack.push(node);

    if let Some(neighbors) = adj.get(node) {
        for &neighbor in neighbors {
            if !visited.contains(neighbor) {
                dfs_cycle(neighbor, adj, visited, on_stack, stack, cycles);
            } else if on_stack.contains(neighbor) {
                // Found a cycle: extract it from the stack
                let cycle_start = stack.iter().position(|&n| n == neighbor).unwrap_or(0);
                let cycle: Vec<String> = stack[cycle_start..]
                    .iter()
                    .map(|s| s.to_string())
                    .collect();
                if cycle.len() >= 2 {
                    cycles.push(cycle);
                }
            }
        }
    }

    stack.pop();
    on_stack.remove(node);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::task::{Task, TaskPriority, TaskStatus};
    use chrono::Utc;

    fn make_task(id: &str, deps: Vec<&str>) -> Task {
        Task {
            id: id.into(),
            project_id: "p".into(),
            department_id: "d".into(),
            proposal_id: None,
            assigned_agent_id: "a".into(),
            title: "T".into(),
            description: "D".into(),
            status: if deps.is_empty() {
                TaskStatus::Queued
            } else {
                TaskStatus::Blocked
            },
            priority: TaskPriority::Normal,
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
            category: None,
            depends_on: deps.iter().map(|s| s.to_string()).collect(),
            blocked_reason: None,
            blocked_at: if deps.is_empty() { None } else { Some(Utc::now()) },
            block_timeout_minutes: 60,
        }
    }

    #[test]
    fn no_deadlock_simple() {
        let tasks = vec![
            make_task("t1", vec![]),
            make_task("t2", vec!["t1"]),
            make_task("t3", vec!["t2"]),
        ];
        let report = detect_deadlocks(&tasks);
        assert!(report.cycles.is_empty());
        assert!(report.timed_out.is_empty());
    }

    #[test]
    fn detects_simple_cycle() {
        let tasks = vec![
            make_task("t1", vec!["t2"]),
            make_task("t2", vec!["t1"]),
        ];
        let report = detect_deadlocks(&tasks);
        assert!(!report.cycles.is_empty(), "should detect t1<->t2 cycle");
    }

    #[test]
    fn detects_timed_out() {
        let mut task = make_task("t1", vec!["t2"]);
        task.blocked_at = Some(Utc::now() - chrono::Duration::minutes(120));
        task.block_timeout_minutes = 60;
        let tasks = vec![task, make_task("t2", vec![])];
        let report = detect_deadlocks(&tasks);
        assert!(report.timed_out.contains(&"t1".to_string()));
    }
}
