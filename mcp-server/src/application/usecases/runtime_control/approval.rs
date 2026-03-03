use chrono::Utc;
use serde_json::json;

use crate::application::{
    dto::runtime::RuntimeApprovalRuleItem, errors::ApplicationError, ports::outbound::RuntimePaths,
};

use super::policy::{ApprovalRuleDef, TRANSITION_COMPOUND_TO_CYCLE_END, build_transition_key};

#[allow(clippy::too_many_arguments)]
pub(super) async fn append_auto_approval_events(
    paths: &RuntimePaths,
    workdir: &str,
    directive_id: &str,
    work_id: &str,
    operating_mode: &str,
    risk_level: &str,
    policy_hash: &str,
    chief_agent_id: &str,
    ceo_actor: &str,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let now = Utc::now().to_rfc3339();
    let transitions = [
        ("PLAN", "WORK"),
        ("WORK", "REVIEW"),
        ("REVIEW", "COMPOUND"),
        ("COMPOUND", "CYCLE_END"),
    ];

    for (from_stage, to_stage) in transitions {
        let transition_key = build_transition_key(from_stage, to_stage);
        super::append_metrics_event(
            paths,
            json!({
                "eventType": "approval.validated",
                "timestamp": now,
                "workdir": workdir,
                "directiveId": directive_id,
                "workId": work_id,
                "operatingMode": operating_mode,
                "riskLevel": risk_level,
                "policyHash": policy_hash,
                "transitionKey": transition_key,
                "fromStage": from_stage,
                "toStage": to_stage,
                "requiredOrgLevels": ["orchestrator"],
                "requiresUserApproval": from_stage == "COMPOUND" && to_stage == "CYCLE_END",
                "allowed": true,
                "approver": {
                    "agentId": chief_agent_id,
                    "displayName": "auto-orchestrator",
                    "orgLevel": "orchestrator",
                    "roleName": "strategy-chief",
                },
                "reason": "directive auto-route approval",
            }),
            max_entries,
        )
        .await?;
    }

    super::append_metrics_event(
        paths,
        json!({
            "eventType": "approval.user-confirmed",
            "timestamp": Utc::now().to_rfc3339(),
            "workdir": workdir,
            "directiveId": directive_id,
            "workId": work_id,
            "operatingMode": operating_mode,
            "riskLevel": risk_level,
            "policyHash": policy_hash,
            "transitionKey": TRANSITION_COMPOUND_TO_CYCLE_END,
            "approved": true,
            "actor": ceo_actor,
            "note": "directive auto cycle",
        }),
        max_entries,
    )
    .await?;

    Ok(())
}

pub(super) fn find_approval_rule<'a>(
    rules: &'a [ApprovalRuleDef],
    from_stage: &str,
    to_stage: &str,
) -> Option<&'a ApprovalRuleDef> {
    rules
        .iter()
        .find(|rule| rule.from_stage == from_stage && rule.to_stage == to_stage)
}

pub(super) fn build_approval_rules(rules: &[ApprovalRuleDef]) -> Vec<RuntimeApprovalRuleItem> {
    rules
        .iter()
        .map(|rule| RuntimeApprovalRuleItem {
            from_stage: rule.from_stage.clone(),
            to_stage: rule.to_stage.clone(),
            transition_key: build_transition_key(&rule.from_stage, &rule.to_stage),
            required_org_levels: rule
                .required_org_levels
                .iter()
                .map(|level| level.to_string())
                .collect(),
            requires_user_approval: rule.requires_user_approval,
        })
        .collect()
}
