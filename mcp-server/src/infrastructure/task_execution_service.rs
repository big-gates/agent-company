use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::Utc;
use uuid::Uuid;

use crate::adapters::outbound::persistence::{
    task_store::TaskStore, workflow_template_store::WorkflowTemplateStore,
};
use crate::domain::project::task::*;
use crate::domain::project::workflow_template::{TemplateStep, WorkflowTemplate};

use crate::application::usecases::task_execution::scheduler::TaskScheduler;

// ---------------------------------------------------------------------------
// TaskExecutionService
// ---------------------------------------------------------------------------

/// Handles task execution, retries, cancellation, continuous execution,
/// and workflow template management.
pub struct TaskExecutionService {
    base_dir: PathBuf,
}

impl TaskExecutionService {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn task_store(&self) -> TaskStore {
        TaskStore::new(self.base_dir.clone())
    }

    fn workflow_store(&self) -> WorkflowTemplateStore {
        WorkflowTemplateStore::new(self.base_dir.clone())
    }

    /// Retry a failed task by resetting its status and re-enqueueing.
    pub async fn retry_task(
        &self,
        project_id: &str,
        dept_id: &str,
        task_id: &str,
        scheduler: &TaskScheduler,
    ) -> Result<Task> {
        let store = self.task_store();
        let mut task = store
            .get_task(project_id, dept_id, task_id)
            .await?
            .with_context(|| format!("task not found: {task_id}"))?;

        if task.status != TaskStatus::Failed {
            anyhow::bail!(
                "Can only retry tasks with Failed status (current: {:?})",
                task.status
            );
        }

        task.status = TaskStatus::Queued;
        task.retry_count += 1;
        task.started_at = None;
        task.completed_at = None;
        store.save_task(&task).await?;

        scheduler
            .enqueue(dept_id, task_id, task.priority.clone(), task.created_at)
            .await;

        Ok(task)
    }

    /// Create a reusable workflow template.
    pub async fn create_workflow_template(
        &self,
        project_id: &str,
        name: String,
        description: Option<String>,
        steps: Vec<TemplateStep>,
    ) -> Result<WorkflowTemplate> {
        let mut all_vars = Vec::new();
        for step in &steps {
            all_vars.extend(
                crate::domain::project::workflow_template::extract_variables(&step.title_pattern),
            );
            all_vars.extend(
                crate::domain::project::workflow_template::extract_variables(
                    &step.description_pattern,
                ),
            );
        }
        all_vars.sort();
        all_vars.dedup();
        let variables = all_vars;
        let template = WorkflowTemplate {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            name,
            description: description.unwrap_or_default(),
            steps,
            created_at: Utc::now(),
            updated_at: Utc::now(),
            variables,
        };

        let store = self.workflow_store();
        store.save_template(&template).await?;

        Ok(template)
    }

    /// Execute a workflow template, creating tasks for each step.
    pub async fn execute_workflow_template(
        &self,
        project_id: &str,
        template_id: &str,
        params: &std::collections::HashMap<String, String>,
        scheduler: &TaskScheduler,
    ) -> Result<Vec<Task>> {
        let store = self.workflow_store();
        let template = store
            .get_template(project_id, template_id)
            .await?
            .with_context(|| format!("template not found: {template_id}"))?;

        let task_store = self.task_store();
        let mut created_tasks = Vec::new();
        let mut step_id_to_task_id: std::collections::HashMap<usize, String> =
            std::collections::HashMap::new();

        for (idx, step) in template.steps.iter().enumerate() {
            // Substitute parameters in title and description patterns
            let mut title = step.title_pattern.clone();
            let mut description = step.description_pattern.clone();
            for (key, value) in params {
                title = title.replace(&format!("{{{{{key}}}}}"), value);
                description = description.replace(&format!("{{{{{key}}}}}"), value);
            }

            let task_id = Uuid::new_v4().to_string();

            // Resolve dependencies
            let depends_on: Vec<String> = step
                .depends_on_step
                .iter()
                .filter_map(|dep_idx| step_id_to_task_id.get(dep_idx).cloned())
                .collect();

            let is_blocked = !depends_on.is_empty();
            let status = if is_blocked {
                TaskStatus::Blocked
            } else {
                TaskStatus::Queued
            };

            let task = Task {
                id: task_id.clone(),
                project_id: project_id.to_string(),
                department_id: step.department_id.clone(),
                proposal_id: None,
                assigned_agent_id: String::new(),
                title,
                description,
                status,
                priority: step.priority.clone(),
                result: None,
                created_at: Utc::now(),
                started_at: None,
                completed_at: None,
                retry_count: 0,
                max_retries: 2,
                retry_context: None,
                interactions: vec![],
                continuation_count: 0,
                tags: vec![format!("workflow:{}", template.id), format!("step:{}", idx)],
                category: step.category.clone(),
                depends_on,
                blocked_reason: if is_blocked {
                    Some("Waiting for prerequisite workflow steps".to_string())
                } else {
                    None
                },
                blocked_at: if is_blocked { Some(Utc::now()) } else { None },
                block_timeout_minutes: 120,
            };

            task_store.save_task(&task).await?;

            if task.status == TaskStatus::Queued {
                scheduler
                    .enqueue(
                        &step.department_id,
                        &task_id,
                        task.priority.clone(),
                        task.created_at,
                    )
                    .await;
            }

            step_id_to_task_id.insert(idx, task_id);
            created_tasks.push(task);
        }

        Ok(created_tasks)
    }
}
