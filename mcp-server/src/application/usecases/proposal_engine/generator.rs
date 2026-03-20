use chrono::Utc;
use uuid::Uuid;

use crate::domain::project::entities::{Agent, Department};
use crate::domain::project::proposal::{
    EstimatedEffort, Impact, OpportunitySignal, Proposal, ProposalKind, ProposalOrigin,
    ProposalStatus, calculate_risk_score, infer_proposal_category,
};
use crate::domain::project::shared_context::{ContextType, SharedContext};

// ---------------------------------------------------------------------------
// ProposalGenerator
// ---------------------------------------------------------------------------

/// Generates [`Proposal`]s from cross-department impacts ([`SharedContext`])
/// or from periodic patrol findings.
pub struct ProposalGenerator;

impl ProposalGenerator {
    /// Create a [`Proposal`] from a [`SharedContext`] that was determined to
    /// affect `target_dept`.
    ///
    /// The generated proposal is addressed to the target department and
    /// references the detecting `target_agent`.
    pub fn generate_from_context(
        context: &SharedContext,
        target_dept: &Department,
        target_agent: &Agent,
    ) -> Proposal {
        let ct_display = context_type_display(&context.context_type);
        let title = format!("[Auto] {} — {}", ct_display, context.title);

        let truncated_content = truncate_to(context.content.as_str(), 500);
        let description = format!(
            "Department '{}' may need to respond to: {}",
            target_dept.name, truncated_content,
        );

        let reason = format!("Triggered by {} in source department", ct_display,);

        let estimated_impact = context_type_to_impact(&context.context_type);
        let category = infer_proposal_category(&title, &description);
        let fingerprint = format!(
            "ctx:{}:{}:{}",
            context.project_id, context.source_department_id, target_dept.id
        );
        let signal_summary = format!(
            "{} received shared context '{}'.",
            target_dept.name, context.title
        );

        let now = Utc::now();
        let mut proposal = Proposal {
            id: Uuid::new_v4().to_string(),
            project_id: context.project_id.clone(),
            source_department_id: context.source_department_id.clone(),
            source_agent_id: target_agent.id.clone(),
            target_department_ids: vec![target_dept.id.clone()],
            title,
            description,
            reason,
            estimated_impact,
            proposal_kind: ProposalKind::Task,
            category: category.clone(),
            origin: ProposalOrigin::SharedContext,
            confidence_score: 0.82,
            risk_score: 0.0,
            estimated_effort: EstimatedEffort::Medium,
            source_signals: vec![OpportunitySignal {
                signal_type: "shared_context".to_string(),
                severity: context_type_to_impact(&context.context_type),
                summary: signal_summary,
                origin: ProposalOrigin::SharedContext,
                suggested_category: category.clone(),
                metric_value: None,
                threshold: None,
                related_department_id: Some(target_dept.id.clone()),
                related_task_id: None,
                related_proposal_id: None,
            }],
            execution_plan_summary: Some(
                "Review the incoming change, identify affected flows, and queue the local follow-up work."
                    .to_string(),
            ),
            suggested_task_count: 1,
            requires_user_review: true,
            cli_enriched: false,
            fingerprint,
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: now,
            reviewed_at: None,
        };
        proposal.risk_score = calculate_risk_score(&proposal);
        proposal
    }

    /// Create a [`Proposal`] from a patrol finding.
    ///
    /// Both source and target department are the same (self-improvement).
    pub fn generate_from_patrol(
        title: String,
        description: String,
        impact: Impact,
        dept: &Department,
        agent: &Agent,
    ) -> Proposal {
        let now = Utc::now();
        let category = infer_proposal_category(&title, &description);
        let fingerprint = format!("patrol:{}:{}", dept.project_id, title.to_ascii_lowercase());
        let mut proposal = Proposal {
            id: Uuid::new_v4().to_string(),
            project_id: dept.project_id.clone(),
            source_department_id: dept.id.clone(),
            source_agent_id: agent.id.clone(),
            target_department_ids: vec![dept.id.clone()],
            category: category.clone(),
            title,
            description,
            reason: "Identified during periodic patrol analysis".to_string(),
            estimated_impact: impact,
            proposal_kind: ProposalKind::Task,
            origin: ProposalOrigin::Patrol,
            confidence_score: 0.72,
            risk_score: 0.0,
            estimated_effort: EstimatedEffort::Small,
            source_signals: vec![OpportunitySignal {
                signal_type: "patrol_suggestion".to_string(),
                severity: Impact::Medium,
                summary: format!("{} generated a patrol suggestion.", dept.name),
                origin: ProposalOrigin::Patrol,
                suggested_category: category,
                metric_value: None,
                threshold: None,
                related_department_id: Some(dept.id.clone()),
                related_task_id: None,
                related_proposal_id: None,
            }],
            execution_plan_summary: Some(
                "Turn the patrol finding into a focused implementation or review task.".to_string(),
            ),
            suggested_task_count: 1,
            requires_user_review: false,
            cli_enriched: false,
            fingerprint,
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: now,
            reviewed_at: None,
        };
        proposal.risk_score = calculate_risk_score(&proposal);
        proposal
    }

    /// Check whether a proposal with a similar title already exists among
    /// proposals that are still `Pending` or `InProgress`.
    ///
    /// Uses a simple case-insensitive containment check: if either title
    /// contains the other, it is considered a duplicate.
    pub fn is_duplicate(new_title: &str, existing_proposals: &[Proposal]) -> bool {
        let new_lower = new_title.to_ascii_lowercase();
        for proposal in existing_proposals {
            let dominated_status = matches!(
                proposal.status,
                ProposalStatus::Pending | ProposalStatus::InProgress
            );
            if !dominated_status {
                continue;
            }
            let existing_lower = proposal.title.to_ascii_lowercase();
            if existing_lower.contains(&new_lower) || new_lower.contains(&existing_lower) {
                return true;
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Human-readable label for a [`ContextType`].
fn context_type_display(ct: &ContextType) -> &str {
    match ct {
        ContextType::ApiChange => "API Change",
        ContextType::SchemaChange => "Schema Change",
        ContextType::DependencyUpdate => "Dependency Update",
        ContextType::DesignChange => "Design Change",
        ContextType::BusinessRule => "Business Rule",
        ContextType::Announcement => "Announcement",
        ContextType::Custom(_) => "Custom Change",
    }
}

/// Map a [`ContextType`] to its default [`Impact`] level.
fn context_type_to_impact(ct: &ContextType) -> Impact {
    match ct {
        ContextType::ApiChange | ContextType::SchemaChange | ContextType::BusinessRule => {
            Impact::High
        }
        ContextType::DependencyUpdate | ContextType::DesignChange => Impact::Medium,
        ContextType::Announcement | ContextType::Custom(_) => Impact::Low,
    }
}

/// Truncate a string to at most `max_chars` characters, appending "..." if
/// truncated.
fn truncate_to(s: &str, max_chars: usize) -> String {
    if s.len() <= max_chars {
        return s.to_string();
    }
    let mut end = max_chars;
    while !s.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!("{}...", &s[..end])
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::entities::{
        AgentRole, AgentSettings, AgentType, DepartmentCategory, DepartmentSettings,
    };
    use std::path::PathBuf;

    fn make_context(ct: ContextType, content: &str) -> SharedContext {
        SharedContext {
            id: "ctx-001".into(),
            project_id: "proj-001".into(),
            source_department_id: "dept-backend".into(),
            context_type: ct,
            title: "Endpoint v2 migration".into(),
            content: content.to_string(),
            relevant_files: vec!["src/api.rs".into()],
            created_at: Utc::now(),
            consumed_by: vec![],
        }
    }

    fn make_department(id: &str, name: &str, category: DepartmentCategory) -> Department {
        Department {
            id: id.into(),
            project_id: "proj-001".into(),
            name: name.into(),
            description: None,
            category,
            workdir: PathBuf::from("/tmp/test"),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: DepartmentSettings::default(),
        }
    }

    fn make_agent(id: &str) -> Agent {
        Agent {
            id: id.into(),
            department_id: "dept-frontend".into(),
            project_id: "proj-001".into(),
            name: "Test Agent".into(),
            agent_type: AgentType::Claude,
            role: AgentRole {
                name: "frontend-dev".into(),
                description: "Frontend developer".into(),
                capabilities: vec!["react".into()],
            },
            model_override: None,
            is_active: true,
            created_at: Utc::now(),
            settings: AgentSettings::default(),
        }
    }

    // ── generate_from_context ────────────────────────────────────────────

    #[test]
    fn generate_from_context_creates_pending_proposal_with_correct_fields() {
        let ctx = make_context(ContextType::ApiChange, "Added pagination to /users");
        let dept = make_department("dept-frontend", "Frontend", DepartmentCategory::Frontend);
        let agent = make_agent("agent-fe-1");

        let proposal = ProposalGenerator::generate_from_context(&ctx, &dept, &agent);

        assert_eq!(proposal.status, ProposalStatus::Pending);
        assert!(proposal.title.contains("[Auto]"));
        assert!(proposal.title.contains("API Change"));
        assert!(proposal.title.contains("Endpoint v2 migration"));
        assert!(proposal.description.contains("Frontend"));
        assert!(proposal.description.contains("Added pagination"));
        assert_eq!(proposal.estimated_impact, Impact::High);
        assert_eq!(proposal.source_department_id, "dept-backend");
        assert_eq!(proposal.source_agent_id, "agent-fe-1");
        assert_eq!(proposal.target_department_ids, vec!["dept-frontend"]);
        assert!(proposal.reviewed_at.is_none());
        assert!(proposal.user_comment.is_none());
    }

    #[test]
    fn generate_from_context_truncates_long_content() {
        let long_content = "x".repeat(1000);
        let ctx = make_context(ContextType::SchemaChange, &long_content);
        let dept = make_department("dept-ml", "ML", DepartmentCategory::Ml);
        let agent = make_agent("agent-ml-1");

        let proposal = ProposalGenerator::generate_from_context(&ctx, &dept, &agent);

        // Description should contain truncated content (500 chars + "...")
        assert!(proposal.description.len() < 600);
        assert!(proposal.description.contains("..."));
    }

    #[test]
    fn generate_from_context_maps_context_types_to_impact() {
        let dept = make_department("dept-fe", "FE", DepartmentCategory::Frontend);
        let agent = make_agent("a1");

        let cases: Vec<(ContextType, Impact)> = vec![
            (ContextType::ApiChange, Impact::High),
            (ContextType::SchemaChange, Impact::High),
            (ContextType::BusinessRule, Impact::High),
            (ContextType::DependencyUpdate, Impact::Medium),
            (ContextType::DesignChange, Impact::Medium),
            (ContextType::Announcement, Impact::Low),
            (ContextType::Custom("misc".into()), Impact::Low),
        ];

        for (ct, expected_impact) in cases {
            let ctx = make_context(ct, "test");
            let proposal = ProposalGenerator::generate_from_context(&ctx, &dept, &agent);
            assert_eq!(
                proposal.estimated_impact, expected_impact,
                "mismatch for context type {:?}",
                ctx.context_type,
            );
        }
    }

    // ── generate_from_patrol ─────────────────────────────────────────────

    #[test]
    fn generate_from_patrol_creates_self_targeted_proposal() {
        let dept = make_department("dept-be", "Backend", DepartmentCategory::Backend);
        let agent = make_agent("a-be");

        let proposal = ProposalGenerator::generate_from_patrol(
            "Improve test coverage".into(),
            "Coverage is below 60%".into(),
            Impact::Medium,
            &dept,
            &agent,
        );

        assert_eq!(proposal.status, ProposalStatus::Pending);
        assert_eq!(proposal.title, "Improve test coverage");
        assert_eq!(proposal.estimated_impact, Impact::Medium);
        // Source and target are the same department
        assert_eq!(proposal.source_department_id, "dept-be");
        assert_eq!(proposal.target_department_ids, vec!["dept-be"]);
    }

    // ── is_duplicate ─────────────────────────────────────────────────────

    #[test]
    fn is_duplicate_detects_exact_match() {
        let existing = vec![make_proposal("API Change", ProposalStatus::Pending)];
        assert!(ProposalGenerator::is_duplicate("API Change", &existing));
    }

    #[test]
    fn is_duplicate_detects_case_insensitive_containment() {
        let existing = vec![make_proposal(
            "[Auto] API Change — Endpoint v2",
            ProposalStatus::Pending,
        )];
        assert!(ProposalGenerator::is_duplicate("api change", &existing));
    }

    #[test]
    fn is_duplicate_ignores_completed_proposals() {
        let existing = vec![make_proposal("API Change", ProposalStatus::Completed)];
        assert!(!ProposalGenerator::is_duplicate("API Change", &existing));
    }

    #[test]
    fn is_duplicate_ignores_rejected_proposals() {
        let existing = vec![make_proposal("API Change", ProposalStatus::Rejected)];
        assert!(!ProposalGenerator::is_duplicate("API Change", &existing));
    }

    #[test]
    fn is_duplicate_returns_false_for_no_match() {
        let existing = vec![make_proposal("Schema migration", ProposalStatus::Pending)];
        assert!(!ProposalGenerator::is_duplicate(
            "Dependency update",
            &existing
        ));
    }

    // ── helpers ──────────────────────────────────────────────────────────

    fn make_proposal(title: &str, status: ProposalStatus) -> Proposal {
        Proposal {
            id: Uuid::new_v4().to_string(),
            project_id: "proj-001".into(),
            source_department_id: "dept-be".into(),
            source_agent_id: "agent-1".into(),
            target_department_ids: vec!["dept-fe".into()],
            title: title.to_string(),
            description: "test".into(),
            reason: "test".into(),
            estimated_impact: Impact::Medium,
            proposal_kind: ProposalKind::Task,
            category: infer_proposal_category(title, "test"),
            origin: ProposalOrigin::Manual,
            confidence_score: 0.5,
            risk_score: 0.0,
            estimated_effort: EstimatedEffort::Small,
            source_signals: vec![],
            execution_plan_summary: None,
            suggested_task_count: 1,
            requires_user_review: false,
            cli_enriched: false,
            fingerprint: title.to_ascii_lowercase(),
            status,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        }
    }
}
