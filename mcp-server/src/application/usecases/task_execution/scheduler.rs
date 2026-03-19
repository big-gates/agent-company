use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use tokio::sync::Mutex;

use crate::domain::project::agent_profile::AgentProfile;
use crate::domain::project::entities::Agent;
use crate::domain::project::task::TaskPriority;

// ---------------------------------------------------------------------------
// PrioritizedTask — wrapper for BinaryHeap ordering
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Eq, PartialEq)]
struct PrioritizedTask {
    priority: TaskPriority,
    created_at: DateTime<Utc>,
    task_id: String,
}

impl Ord for PrioritizedTask {
    fn cmp(&self, other: &Self) -> Ordering {
        // Higher priority first, then older tasks first (ascending created_at)
        self.priority
            .cmp(&other.priority)
            .then_with(|| other.created_at.cmp(&self.created_at))
    }
}

impl PartialOrd for PrioritizedTask {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------------------
// TaskScheduler
// ---------------------------------------------------------------------------

/// Per-department priority-based task scheduler that tracks agent availability.
#[derive(Clone)]
pub(crate) struct TaskScheduler {
    /// department_id -> priority queue of pending tasks
    queues: Arc<Mutex<HashMap<String, BinaryHeap<PrioritizedTask>>>>,
    /// agent_id -> currently running task ID
    running: Arc<Mutex<HashMap<String, String>>>,
}

impl TaskScheduler {
    pub(crate) fn new() -> Self {
        Self {
            queues: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Add a task to the department's priority queue.
    pub(crate) async fn enqueue(
        &self,
        dept_id: &str,
        task_id: &str,
        priority: TaskPriority,
        created_at: DateTime<Utc>,
    ) {
        let mut queues = self.queues.lock().await;
        queues
            .entry(dept_id.to_string())
            .or_default()
            .push(PrioritizedTask {
                priority,
                created_at,
                task_id: task_id.to_string(),
            });
    }

    /// Pop the highest-priority task from the department's queue.
    pub(crate) async fn dequeue(&self, dept_id: &str) -> Option<String> {
        let mut queues = self.queues.lock().await;
        queues
            .get_mut(dept_id)
            .and_then(|q| q.pop())
            .map(|pt| pt.task_id)
    }

    /// Record that this agent is now running the given task.
    pub(crate) async fn mark_running(&self, agent_id: &str, task_id: &str) {
        let mut running = self.running.lock().await;
        running.insert(agent_id.to_string(), task_id.to_string());
    }

    /// Remove agent from the running map (task finished or failed).
    pub(crate) async fn mark_completed(&self, agent_id: &str) {
        let mut running = self.running.lock().await;
        running.remove(agent_id);
    }

    /// Check if the agent currently has a running task.
    pub(crate) async fn is_agent_busy(&self, agent_id: &str) -> bool {
        let running = self.running.lock().await;
        running.contains_key(agent_id)
    }

    /// Return the number of pending tasks in the department queue.
    pub(crate) async fn get_queue_length(&self, dept_id: &str) -> usize {
        let queues = self.queues.lock().await;
        queues.get(dept_id).map_or(0, |q| q.len())
    }

    /// Get agent-wise queue depth from the running map.
    pub(crate) async fn get_agent_queue_depths(&self) -> HashMap<String, usize> {
        let running = self.running.lock().await;
        let mut depths: HashMap<String, usize> = HashMap::new();
        for agent_id in running.keys() {
            *depths.entry(agent_id.clone()).or_default() += 1;
        }
        depths
    }

    /// Find the first agent that is active and not currently busy.
    /// Returns the agent's ID, or `None` if all agents are busy/inactive.
    pub(crate) async fn select_available_agent(&self, agents: &[Agent]) -> Option<String> {
        let running = self.running.lock().await;
        for agent in agents {
            if agent.is_active && !running.contains_key(&agent.id) {
                return Some(agent.id.clone());
            }
        }
        None
    }

    /// Select the best available agent based on performance profiles.
    /// Falls back to first-available if no profiles match.
    pub(crate) async fn select_best_agent(
        &self,
        agents: &[Agent],
        profiles: &HashMap<String, AgentProfile>,
        task_category: Option<&str>,
    ) -> Option<String> {
        let running = self.running.lock().await;
        let available: Vec<&Agent> = agents
            .iter()
            .filter(|a| a.is_active && !running.contains_key(&a.id))
            .collect();

        if available.is_empty() {
            return None;
        }

        // If no category or no profiles, return first available
        let cat = match task_category {
            Some(c) if !profiles.is_empty() => c,
            _ => return available.first().map(|a| a.id.clone()),
        };

        // Compute queue depths for load balancing
        let depths = {
            // running lock is already held above, so we compute from it directly
            let mut d: HashMap<String, usize> = HashMap::new();
            for aid in running.keys() {
                *d.entry(aid.clone()).or_default() += 1;
            }
            d
        };
        let max_depth = depths.values().copied().max().unwrap_or(1).max(1) as f64;

        let mut best_id = available[0].id.clone();
        let mut best_score: f64 = f64::NEG_INFINITY;

        for agent in &available {
            let success_rate = profiles
                .get(&agent.id)
                .and_then(|p| p.success_rate_by_category.get(cat).copied())
                .unwrap_or(0.5);
            let queue_depth = *depths.get(&agent.id).unwrap_or(&0) as f64;
            let score = success_rate * 0.6 + (1.0 - queue_depth / max_depth) * 0.4;
            if score > best_score {
                best_score = score;
                best_id = agent.id.clone();
            }
        }

        Some(best_id)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::entities::{AgentRole, AgentSettings, AgentType};
    use chrono::{Duration, Utc};

    fn make_agent(id: &str, active: bool) -> Agent {
        Agent {
            id: id.into(),
            department_id: "dept-001".into(),
            project_id: "proj-001".into(),
            name: format!("Agent {}", id),
            agent_type: AgentType::Claude,
            role: AgentRole {
                name: "dev".into(),
                description: "Developer".into(),
                capabilities: vec![],
            },
            model_override: None,
            is_active: active,
            created_at: Utc::now(),
            settings: AgentSettings::default(),
        }
    }

    #[tokio::test]
    async fn enqueue_and_dequeue_fifo_same_priority() {
        let scheduler = TaskScheduler::new();
        let now = Utc::now();
        scheduler
            .enqueue("dept-1", "task-a", TaskPriority::Normal, now)
            .await;
        scheduler
            .enqueue(
                "dept-1",
                "task-b",
                TaskPriority::Normal,
                now + Duration::seconds(1),
            )
            .await;
        scheduler
            .enqueue(
                "dept-1",
                "task-c",
                TaskPriority::Normal,
                now + Duration::seconds(2),
            )
            .await;

        assert_eq!(scheduler.get_queue_length("dept-1").await, 3);

        // Same priority → older first (FIFO behavior)
        assert_eq!(scheduler.dequeue("dept-1").await, Some("task-a".into()));
        assert_eq!(scheduler.dequeue("dept-1").await, Some("task-b".into()));
        assert_eq!(scheduler.get_queue_length("dept-1").await, 1);
        assert_eq!(scheduler.dequeue("dept-1").await, Some("task-c".into()));
        assert_eq!(scheduler.dequeue("dept-1").await, None);
    }

    #[tokio::test]
    async fn dequeue_empty_returns_none() {
        let scheduler = TaskScheduler::new();
        assert_eq!(scheduler.dequeue("nonexistent").await, None);
        assert_eq!(scheduler.get_queue_length("nonexistent").await, 0);
    }

    #[tokio::test]
    async fn higher_priority_dequeued_first() {
        let scheduler = TaskScheduler::new();
        let now = Utc::now();

        // Enqueue in order: normal, then critical, then low
        scheduler
            .enqueue("dept-1", "task-normal", TaskPriority::Normal, now)
            .await;
        scheduler
            .enqueue(
                "dept-1",
                "task-critical",
                TaskPriority::Critical,
                now + Duration::seconds(1),
            )
            .await;
        scheduler
            .enqueue(
                "dept-1",
                "task-low",
                TaskPriority::Low,
                now - Duration::seconds(10),
            )
            .await;
        scheduler
            .enqueue(
                "dept-1",
                "task-high",
                TaskPriority::High,
                now + Duration::seconds(2),
            )
            .await;

        // Critical > High > Normal > Low
        assert_eq!(
            scheduler.dequeue("dept-1").await,
            Some("task-critical".into())
        );
        assert_eq!(scheduler.dequeue("dept-1").await, Some("task-high".into()));
        assert_eq!(
            scheduler.dequeue("dept-1").await,
            Some("task-normal".into())
        );
        assert_eq!(scheduler.dequeue("dept-1").await, Some("task-low".into()));
    }

    #[tokio::test]
    async fn mark_running_and_completed() {
        let scheduler = TaskScheduler::new();

        assert!(!scheduler.is_agent_busy("agent-1").await);

        scheduler.mark_running("agent-1", "task-x").await;
        assert!(scheduler.is_agent_busy("agent-1").await);

        scheduler.mark_completed("agent-1").await;
        assert!(!scheduler.is_agent_busy("agent-1").await);
    }

    #[tokio::test]
    async fn select_available_agent_skips_busy_and_inactive() {
        let scheduler = TaskScheduler::new();

        let agents = vec![
            make_agent("a1", false), // inactive
            make_agent("a2", true),  // active, will be busy
            make_agent("a3", true),  // active, available
        ];

        scheduler.mark_running("a2", "task-1").await;

        let selected = scheduler.select_available_agent(&agents).await;
        assert_eq!(selected, Some("a3".into()));
    }

    #[tokio::test]
    async fn select_available_agent_returns_none_when_all_busy() {
        let scheduler = TaskScheduler::new();

        let agents = vec![make_agent("a1", true)];
        scheduler.mark_running("a1", "task-1").await;

        assert_eq!(scheduler.select_available_agent(&agents).await, None);
    }

    #[tokio::test]
    async fn separate_department_queues() {
        let scheduler = TaskScheduler::new();
        let now = Utc::now();
        scheduler
            .enqueue("dept-a", "task-1", TaskPriority::Normal, now)
            .await;
        scheduler
            .enqueue("dept-b", "task-2", TaskPriority::Normal, now)
            .await;
        scheduler
            .enqueue(
                "dept-a",
                "task-3",
                TaskPriority::Normal,
                now + Duration::seconds(1),
            )
            .await;

        assert_eq!(scheduler.get_queue_length("dept-a").await, 2);
        assert_eq!(scheduler.get_queue_length("dept-b").await, 1);

        assert_eq!(scheduler.dequeue("dept-b").await, Some("task-2".into()));
        assert_eq!(scheduler.dequeue("dept-a").await, Some("task-1".into()));
    }

    #[tokio::test]
    async fn select_best_agent_by_category() {
        let scheduler = TaskScheduler::new();
        let agents = vec![
            make_agent("a1", true),
            make_agent("a2", true),
        ];

        let mut profiles = HashMap::new();
        let mut p1 = AgentProfile::default();
        p1.success_rate_by_category.insert("backend".into(), 0.6);
        profiles.insert("a1".into(), p1);

        let mut p2 = AgentProfile::default();
        p2.success_rate_by_category.insert("backend".into(), 0.9);
        profiles.insert("a2".into(), p2);

        let selected = scheduler
            .select_best_agent(&agents, &profiles, Some("backend"))
            .await;
        assert_eq!(selected, Some("a2".into()));
    }

    #[tokio::test]
    async fn select_best_agent_fallback_no_profiles() {
        let scheduler = TaskScheduler::new();
        let agents = vec![make_agent("a1", true), make_agent("a2", true)];
        let profiles = HashMap::new();

        let selected = scheduler
            .select_best_agent(&agents, &profiles, Some("backend"))
            .await;
        assert_eq!(selected, Some("a1".into()));
    }

    #[tokio::test]
    async fn select_best_agent_load_balancing() {
        let scheduler = TaskScheduler::new();
        let agents = vec![
            make_agent("a1", true),
            make_agent("a2", true),
        ];

        // a1 has better success rate but is busy
        scheduler.mark_running("a1", "task-1").await;

        let mut profiles = HashMap::new();
        let mut p1 = AgentProfile::default();
        p1.success_rate_by_category.insert("backend".into(), 0.95);
        profiles.insert("a1".into(), p1);

        let mut p2 = AgentProfile::default();
        p2.success_rate_by_category.insert("backend".into(), 0.7);
        profiles.insert("a2".into(), p2);

        // a1 is busy so should not be selected (filtered out as busy)
        let selected = scheduler
            .select_best_agent(&agents, &profiles, Some("backend"))
            .await;
        // a2 is the only available agent
        assert_eq!(selected, Some("a2".into()));
    }

    #[tokio::test]
    async fn get_agent_queue_depths_works() {
        let scheduler = TaskScheduler::new();
        scheduler.mark_running("a1", "task-1").await;
        scheduler.mark_running("a2", "task-2").await;
        let depths = scheduler.get_agent_queue_depths().await;
        assert_eq!(depths.get("a1"), Some(&1));
        assert_eq!(depths.get("a2"), Some(&1));
        assert_eq!(depths.get("a3"), None);
    }
}
