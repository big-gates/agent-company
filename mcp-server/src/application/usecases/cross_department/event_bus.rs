use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, broadcast};

use crate::domain::project::proposal::Proposal;
use crate::domain::project::shared_context::{ContextType, SharedContext};
use crate::domain::project::task::Task;

// ---------------------------------------------------------------------------
// ProjectEvent
// ---------------------------------------------------------------------------

/// Events emitted within a project to coordinate cross-department work.
#[derive(Clone, Debug)]
pub enum ProjectEvent {
    TaskCompleted {
        project_id: String,
        department_id: String,
        task: Task,
    },
    ContextShared {
        context: SharedContext,
    },
    ProposalCreated {
        proposal: Proposal,
    },
    ImpactDetected {
        project_id: String,
        source_department_id: String,
        context_type: ContextType,
        description: String,
        affected_files: Vec<String>,
    },
}

// ---------------------------------------------------------------------------
// ProjectEventBus
// ---------------------------------------------------------------------------

/// Channel capacity for each project's broadcast channel.
const CHANNEL_CAPACITY: usize = 256;

/// In-memory event bus for broadcasting [`ProjectEvent`]s within a project.
///
/// Each project gets its own `broadcast` channel so subscribers only receive
/// events relevant to their project.
pub struct ProjectEventBus {
    /// project_id -> broadcast sender
    channels: Arc<Mutex<HashMap<String, broadcast::Sender<ProjectEvent>>>>,
}

impl ProjectEventBus {
    /// Creates a new, empty event bus.
    pub fn new() -> Self {
        Self {
            channels: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Returns the broadcast sender for `project_id`, creating one if it does
    /// not already exist.
    pub async fn get_or_create_channel(&self, project_id: &str) -> broadcast::Sender<ProjectEvent> {
        let mut channels = self.channels.lock().await;
        channels
            .entry(project_id.to_string())
            .or_insert_with(|| {
                let (tx, _) = broadcast::channel(CHANNEL_CAPACITY);
                tx
            })
            .clone()
    }

    /// Subscribes to events for the given `project_id`.
    pub async fn subscribe(&self, project_id: &str) -> broadcast::Receiver<ProjectEvent> {
        let tx = self.get_or_create_channel(project_id).await;
        tx.subscribe()
    }

    /// Publishes an event to all subscribers of `project_id`.
    ///
    /// If no subscribers are currently connected the event is silently dropped.
    pub async fn publish(&self, project_id: &str, event: ProjectEvent) {
        let tx = self.get_or_create_channel(project_id).await;
        tracing::debug!(
            project_id = %project_id,
            event = ?event,
            "publishing project event",
        );
        // Ignore SendError — it only occurs when there are zero receivers,
        // which is a normal condition.
        let _ = tx.send(event);
    }

    /// Removes the broadcast channel for `project_id`, if it exists.
    pub async fn remove_channel(&self, project_id: &str) {
        let mut channels = self.channels.lock().await;
        channels.remove(project_id);
        tracing::debug!(
            project_id = %project_id,
            "removed project event channel",
        );
    }
}

impl Default for ProjectEventBus {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    use crate::domain::project::task::{Task, TaskStatus};

    fn sample_task() -> Task {
        Task {
            id: "task-001".into(),
            project_id: "proj-001".into(),
            department_id: "dept-backend".into(),
            proposal_id: None,
            assigned_agent_id: "agent-001".into(),
            title: "Implement feature".into(),
            description: "Add new endpoint".into(),
            status: TaskStatus::Completed,
            priority: Default::default(),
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
            depends_on: vec![],
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
        }
    }

    #[tokio::test]
    async fn publish_and_subscribe() {
        let bus = ProjectEventBus::new();
        let mut rx = bus.subscribe("proj-001").await;

        let event = ProjectEvent::TaskCompleted {
            project_id: "proj-001".into(),
            department_id: "dept-backend".into(),
            task: sample_task(),
        };
        bus.publish("proj-001", event).await;

        let received = rx.recv().await;
        assert!(received.is_ok());
        match received.as_ref().ok() {
            Some(ProjectEvent::TaskCompleted {
                project_id,
                department_id,
                task,
            }) => {
                assert_eq!(project_id, "proj-001");
                assert_eq!(department_id, "dept-backend");
                assert_eq!(task.id, "task-001");
            }
            _ => panic!("expected TaskCompleted event"),
        }
    }

    #[tokio::test]
    async fn multiple_subscribers_receive_same_event() {
        let bus = ProjectEventBus::new();
        let mut rx1 = bus.subscribe("proj-002").await;
        let mut rx2 = bus.subscribe("proj-002").await;

        let event = ProjectEvent::ImpactDetected {
            project_id: "proj-002".into(),
            source_department_id: "dept-fe".into(),
            context_type: ContextType::ApiChange,
            description: "endpoint changed".into(),
            affected_files: vec!["src/api.rs".into()],
        };
        bus.publish("proj-002", event).await;

        let r1 = rx1.recv().await;
        let r2 = rx2.recv().await;
        assert!(r1.is_ok());
        assert!(r2.is_ok());

        // Both should be ImpactDetected.
        match r1.ok() {
            Some(ProjectEvent::ImpactDetected { project_id, .. }) => {
                assert_eq!(project_id, "proj-002");
            }
            _ => panic!("expected ImpactDetected"),
        }
        match r2.ok() {
            Some(ProjectEvent::ImpactDetected { project_id, .. }) => {
                assert_eq!(project_id, "proj-002");
            }
            _ => panic!("expected ImpactDetected"),
        }
    }

    #[tokio::test]
    async fn remove_channel_cleans_up() {
        let bus = ProjectEventBus::new();

        // Create a channel by subscribing.
        let _rx = bus.subscribe("proj-003").await;

        {
            let channels = bus.channels.lock().await;
            assert!(channels.contains_key("proj-003"));
        }

        bus.remove_channel("proj-003").await;

        {
            let channels = bus.channels.lock().await;
            assert!(!channels.contains_key("proj-003"));
        }
    }

    #[tokio::test]
    async fn publish_without_subscribers_does_not_panic() {
        let bus = ProjectEventBus::new();
        // No subscribers — should not panic or error.
        let event = ProjectEvent::ImpactDetected {
            project_id: "proj-orphan".into(),
            source_department_id: "dept-x".into(),
            context_type: ContextType::Announcement,
            description: "no one listening".into(),
            affected_files: vec![],
        };
        bus.publish("proj-orphan", event).await;
    }

    #[tokio::test]
    async fn different_projects_are_isolated() {
        let bus = ProjectEventBus::new();
        let mut rx_a = bus.subscribe("proj-a").await;
        let mut rx_b = bus.subscribe("proj-b").await;

        let event_a = ProjectEvent::ImpactDetected {
            project_id: "proj-a".into(),
            source_department_id: "dept-1".into(),
            context_type: ContextType::SchemaChange,
            description: "schema updated".into(),
            affected_files: vec!["schema.sql".into()],
        };
        bus.publish("proj-a", event_a).await;

        // rx_a should receive it.
        let r_a = rx_a.recv().await;
        assert!(r_a.is_ok());

        // rx_b should NOT have any message (try_recv should fail).
        let r_b = rx_b.try_recv();
        assert!(r_b.is_err());
    }
}
