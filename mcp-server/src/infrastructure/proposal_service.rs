use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::Utc;
use uuid::Uuid;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, project_store::ProjectStore,
    proposal_store::ProposalStore, task_store::TaskStore,
};
use crate::application::usecases::task_execution::scheduler::TaskScheduler;
use crate::domain::project::proposal::*;
use crate::domain::project::task::*;
use crate::infrastructure::learning_service::LearningService;

use super::project_service::infer_task_category;

// ---------------------------------------------------------------------------
// ProposalService
// ---------------------------------------------------------------------------

/// Handles proposal approval, rejection, and autonomy audit recording.
pub struct ProposalService {
    base_dir: PathBuf,
}

impl ProposalService {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn proposal_store(&self) -> ProposalStore {
        ProposalStore::new(self.base_dir.clone())
    }

    fn agent_store(&self) -> AgentStore {
        AgentStore::new(self.base_dir.clone())
    }

    fn department_store(&self) -> DepartmentStore {
        DepartmentStore::new(self.base_dir.clone())
    }

    fn project_store(&self) -> ProjectStore {
        ProjectStore::new(self.base_dir.clone())
    }

    fn task_store(&self) -> TaskStore {
        TaskStore::new(self.base_dir.clone())
    }

    /// Approve a proposal and create tasks for each target department.
    pub async fn approve_proposal(
        &self,
        project_id: &str,
        proposal_id: &str,
        comment: Option<String>,
        scheduler: &TaskScheduler,
        learning: &LearningService,
    ) -> Result<Vec<Task>> {
        let proposal_store = self.proposal_store();
        let mut proposal = proposal_store
            .get_proposal(project_id, proposal_id)
            .await?
            .with_context(|| format!("proposal not found: {proposal_id}"))?;

        proposal.status = ProposalStatus::Approved;
        proposal.reviewed_at = Some(Utc::now());
        proposal.user_comment = comment.clone();
        proposal_store.save_proposal(&proposal).await?;

        let mut created_tasks = Vec::new();
        let agent_store = self.agent_store();
        let dept_store = self.department_store();

        for target_dept_id in &proposal.target_department_ids {
            // Find departments to get their agents
            let dept = match dept_store
                .get_department(project_id, target_dept_id)
                .await?
            {
                Some(d) => d,
                None => {
                    tracing::warn!(
                        dept_id = %target_dept_id,
                        "target department not found for approved proposal"
                    );
                    continue;
                }
            };

            let agents = agent_store
                .list_agents(project_id, &dept.id)
                .await
                .unwrap_or_default();
            // D-12: Smart agent selection
            let profiles = learning.get_agent_profiles(project_id, &dept.id).await;
            let available_agent_id = scheduler
                .select_best_agent(&agents, &profiles, None)
                .await
                .or_else(|| agents.first().map(|a| a.id.clone()));

            let assigned_agent_id = match available_agent_id {
                Some(id) => id,
                None => {
                    tracing::warn!(
                        dept_id = %target_dept_id,
                        "no agents in target department for approved proposal"
                    );
                    continue;
                }
            };

            let task_description = if let Some(ref c) = comment {
                format!(
                    "Reason: {}\n\nReviewer comment: {}\n\nOriginal description: {}",
                    proposal.reason, c, proposal.description,
                )
            } else {
                format!(
                    "Reason: {}\n\nOriginal description: {}",
                    proposal.reason, proposal.description,
                )
            };

            // Map impact to task priority
            let priority = match &proposal.estimated_impact {
                Impact::Critical => TaskPriority::Critical,
                Impact::High => TaskPriority::High,
                Impact::Medium => TaskPriority::Normal,
                Impact::Low => TaskPriority::Low,
            };

            let now = Utc::now();
            let task_title = format!("[Proposal] {}", proposal.title);
            let resolved_category = infer_task_category(&task_title, &task_description);
            let task = Task {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                department_id: target_dept_id.clone(),
                proposal_id: Some(proposal_id.to_string()),
                assigned_agent_id,
                title: task_title,
                description: task_description,
                status: TaskStatus::Queued,
                priority: priority.clone(),
                result: None,
                created_at: now,
                started_at: None,
                completed_at: None,
                retry_count: 0,
                max_retries: 0,
                retry_context: None,
                interactions: vec![],
                continuation_count: 0,
                tags: vec![],
                category: resolved_category,
                depends_on: vec![],
                blocked_reason: None,
                blocked_at: None,
                block_timeout_minutes: 60,
            };

            self.task_store().save_task(&task).await?;
            scheduler
                .enqueue(target_dept_id, &task.id, priority, now)
                .await;
            created_tasks.push(task);
        }

        tracing::info!(
            proposal_id = %proposal_id,
            tasks_created = created_tasks.len(),
            "proposal approved, tasks created"
        );

        // Record autonomy audit for manual approval
        {
            let project = self.project_store().get_project(project_id).await.ok().flatten();
            let autonomy = project.as_ref().map(|p| p.settings.autonomy_level).unwrap_or(0);
            let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                timestamp: Utc::now(),
                decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalManualApproval {
                    proposal_id: proposal_id.to_string(),
                    user_comment: comment,
                },
                autonomy_level: autonomy,
                outcome: crate::infrastructure::autonomy_audit::AutonomyOutcome::Success,
            };
            if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                &self.base_dir, project_id, &audit_decision,
            ).await {
                tracing::warn!(error = %e, "Failed to record autonomy audit for manual approval");
            }
        }

        Ok(created_tasks)
    }

    /// Reject a proposal.
    pub async fn reject_proposal(&self, project_id: &str, proposal_id: &str) -> Result<()> {
        let proposal_store = self.proposal_store();
        let mut proposal = proposal_store
            .get_proposal(project_id, proposal_id)
            .await?
            .with_context(|| format!("proposal not found: {proposal_id}"))?;

        proposal.status = ProposalStatus::Rejected;
        proposal.reviewed_at = Some(Utc::now());
        proposal_store.save_proposal(&proposal).await?;

        // Record autonomy audit for manual rejection
        {
            let project = self.project_store().get_project(project_id).await.ok().flatten();
            let autonomy = project.as_ref().map(|p| p.settings.autonomy_level).unwrap_or(0);
            let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                timestamp: Utc::now(),
                decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalManualRejection {
                    proposal_id: proposal_id.to_string(),
                    user_comment: None,
                },
                autonomy_level: autonomy,
                outcome: crate::infrastructure::autonomy_audit::AutonomyOutcome::Success,
            };
            if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                &self.base_dir, project_id, &audit_decision,
            ).await {
                tracing::warn!(error = %e, "Failed to record autonomy audit for rejection");
            }
        }

        tracing::info!(proposal_id = %proposal_id, "proposal rejected");
        Ok(())
    }
}
