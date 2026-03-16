use chrono::Utc;
use uuid::Uuid;

use crate::domain::project::proposal::{Proposal, ProposalStatus};

use super::patrol_analyzer::PatrolSuggestion;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Converts [`PatrolSuggestion`]s into [`Proposal`]s, skipping duplicates.
///
/// A duplicate is detected when an existing proposal has the same title
/// (case-insensitive) and is still `Pending` or `InProgress`.
pub fn generate_proposals_from_patrol(
    project_id: &str,
    department_id: &str,
    agent_id: &str,
    suggestions: &[PatrolSuggestion],
    existing_proposals: &[Proposal],
) -> Vec<Proposal> {
    let active_titles: Vec<String> = existing_proposals
        .iter()
        .filter(|p| {
            matches!(
                p.status,
                ProposalStatus::Pending | ProposalStatus::InProgress
            )
        })
        .map(|p| p.title.to_ascii_lowercase())
        .collect();

    suggestions
        .iter()
        .filter(|s| !active_titles.contains(&s.title.to_ascii_lowercase()))
        .map(|s| Proposal {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            source_department_id: department_id.to_string(),
            source_agent_id: agent_id.to_string(),
            target_department_ids: vec![department_id.to_string()],
            title: s.title.clone(),
            description: s.description.clone(),
            reason: format!("Patrol analysis: {}", s.suggestion_type),
            estimated_impact: s.estimated_impact.clone(),
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::proposal::Impact;

    fn sample_suggestion(title: &str) -> PatrolSuggestion {
        PatrolSuggestion {
            title: title.to_string(),
            description: "desc".into(),
            estimated_impact: Impact::Medium,
            suggestion_type: "audit".into(),
        }
    }

    fn sample_proposal(title: &str, status: ProposalStatus) -> Proposal {
        Proposal {
            id: "existing".into(),
            project_id: "p1".into(),
            source_department_id: "d1".into(),
            source_agent_id: "a1".into(),
            target_department_ids: vec!["d1".into()],
            title: title.to_string(),
            description: "".into(),
            reason: "".into(),
            estimated_impact: Impact::Low,
            status,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        }
    }

    #[test]
    fn generates_proposals_from_suggestions() {
        let suggestions = vec![
            sample_suggestion("Fix flaky tests"),
            sample_suggestion("Review coverage"),
        ];
        let proposals = generate_proposals_from_patrol("p1", "d1", "a1", &suggestions, &[]);
        assert_eq!(proposals.len(), 2);
        assert_eq!(proposals[0].title, "Fix flaky tests");
        assert_eq!(proposals[1].title, "Review coverage");
        assert_eq!(proposals[0].status, ProposalStatus::Pending);
        assert_eq!(proposals[0].source_department_id, "d1");
    }

    #[test]
    fn skips_duplicate_pending_proposals() {
        let suggestions = vec![sample_suggestion("Fix Flaky Tests")];
        let existing = vec![sample_proposal("fix flaky tests", ProposalStatus::Pending)];
        let proposals = generate_proposals_from_patrol("p1", "d1", "a1", &suggestions, &existing);
        assert!(proposals.is_empty());
    }

    #[test]
    fn skips_duplicate_in_progress_proposals() {
        let suggestions = vec![sample_suggestion("Fix tests")];
        let existing = vec![sample_proposal("Fix Tests", ProposalStatus::InProgress)];
        let proposals = generate_proposals_from_patrol("p1", "d1", "a1", &suggestions, &existing);
        assert!(proposals.is_empty());
    }

    #[test]
    fn allows_completed_duplicate_titles() {
        let suggestions = vec![sample_suggestion("Fix tests")];
        let existing = vec![sample_proposal("Fix tests", ProposalStatus::Completed)];
        let proposals = generate_proposals_from_patrol("p1", "d1", "a1", &suggestions, &existing);
        assert_eq!(proposals.len(), 1);
    }

    #[test]
    fn empty_suggestions_returns_empty() {
        let proposals = generate_proposals_from_patrol("p1", "d1", "a1", &[], &[]);
        assert!(proposals.is_empty());
    }

    #[test]
    fn proposal_fields_are_correct() {
        let suggestions = vec![sample_suggestion("Test suggestion")];
        let proposals =
            generate_proposals_from_patrol("proj-1", "dept-1", "agent-1", &suggestions, &[]);
        assert_eq!(proposals.len(), 1);
        let p = &proposals[0];
        assert_eq!(p.project_id, "proj-1");
        assert_eq!(p.source_department_id, "dept-1");
        assert_eq!(p.source_agent_id, "agent-1");
        assert_eq!(p.target_department_ids, vec!["dept-1"]);
        assert_eq!(p.reason, "Patrol analysis: audit");
        assert!(!p.id.is_empty());
    }
}
