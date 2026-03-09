use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};

use crate::{
    application::{
        dto::runtime::{
            RuntimeScalingDecisionItem, RuntimeScalingLeadStatus, RuntimeScalingMembersStatus,
            RuntimeScalingPolicyItem, RuntimeScalingStatusResponse,
        },
        errors::ApplicationError,
        ports::outbound::{RuntimePaths, RuntimeUserAgent},
    },
    domain::runtime::WorkTask,
};

use super::bounded_contexts::task::task_state_bucket;
use super::normalization::{normalize_task_risk, resolve_runtime_agent};
use super::organization_routing::{
    build_effective_reports_to_map, find_first_agent, resolve_group_root_id, sorted_agent_refs,
};
use super::policy::RISK_LEVEL_HIGH;

// ── Constants ────────────────────────────────────────────────────────────────

pub(super) const CAPACITY_CONTROLLER_EVALUATE: &str = "evaluate";
pub(super) const CAPACITY_CONTROLLER_DRAIN: &str = "drain";
pub(super) const CAPACITY_CONTROLLER_APPLY: &str = "apply";
pub(super) const ROLE_TYPE_LEAD: &str = "lead";
pub(super) const ROLE_TYPE_MEMBER: &str = "member";
pub(super) const ACTION_UP: &str = "up";
pub(super) const ACTION_DOWN: &str = "down";
pub(super) const ACTION_ACTIVATE: &str = "activate";
pub(super) const ACTION_DEACTIVATE: &str = "deactivate";

const AUTO_MANAGED_LEAD_PERSONA_SUMMARY: &str = "자동 활성화된 팀 리드";
const AUTO_MANAGED_LEAD_DISPLAY_PREFIX: &str = "Lead ";

// ── Structs ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CapacityControllerStateFile {
    pub(super) phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_evaluated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_applied_at: Option<String>,
    #[serde(default)]
    pub(super) draining_members: Vec<DrainingMemberState>,
}

impl Default for CapacityControllerStateFile {
    fn default() -> Self {
        Self {
            phase: CAPACITY_CONTROLLER_EVALUATE.to_string(),
            last_evaluated_at: None,
            last_applied_at: None,
            draining_members: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DrainingMemberState {
    pub(super) agent_id: String,
    pub(super) chief_group_id: String,
    pub(super) requested_at: String,
}

#[derive(Debug, Clone)]
pub(super) struct CapacityGroupStats {
    pub(super) queue_depth: usize,
    pub(super) in_progress_work_orders: usize,
    pub(super) risk_high_count: usize,
    pub(super) weighted_backlog: usize,
    pub(super) lead_active: bool,
    pub(super) member_active: usize,
    pub(super) member_draining: usize,
    pub(super) chief_agent_id: Option<String>,
    pub(super) lead_agent_ids: Vec<String>,
    pub(super) member_agent_ids: Vec<String>,
}

#[derive(Debug, Clone)]
pub(super) struct PlannedScalingDecision {
    pub(super) role_type: String,
    pub(super) action: String,
    pub(super) delta: usize,
    pub(super) reason: String,
}

// ── Path helpers ─────────────────────────────────────────────────────────────

pub(super) fn scaling_policy_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("state").join("capacity-policy.json")
}

pub(super) fn capacity_controller_state_path(paths: &RuntimePaths) -> PathBuf {
    paths
        .company_dir
        .join("state")
        .join("capacity-controller.json")
}

pub(super) fn scaling_log_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("logs").join("scaling.ndjson")
}

// ── Default policy ───────────────────────────────────────────────────────────

pub(super) fn default_scaling_policy(_operating_mode: &str) -> RuntimeScalingPolicyItem {
    RuntimeScalingPolicyItem {
        min_members: 0,
        max_members: 6,
        target_throughput_per_member: 2,
        evaluation_interval_sec: 60,
        cooldown_sec: 600,
    }
}

// ── Read / Write helpers ─────────────────────────────────────────────────────

pub(super) async fn read_scaling_policy_for_paths(
    paths: &RuntimePaths,
    operating_mode: &str,
) -> Result<RuntimeScalingPolicyItem, ApplicationError> {
    let path = scaling_policy_path(paths);
    if !path.exists() {
        let default = default_scaling_policy(operating_mode);
        write_scaling_policy_for_paths(paths, &default).await?;
        return Ok(default);
    }

    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<RuntimeScalingPolicyItem>(&raw)
        .unwrap_or_else(|_| default_scaling_policy(operating_mode));
    Ok(parsed)
}

pub(super) async fn write_scaling_policy_for_paths(
    paths: &RuntimePaths,
    policy: &RuntimeScalingPolicyItem,
) -> Result<(), ApplicationError> {
    let path = scaling_policy_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(policy)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

pub(super) async fn read_capacity_controller_state_for_paths(
    paths: &RuntimePaths,
) -> Result<CapacityControllerStateFile, ApplicationError> {
    let path = capacity_controller_state_path(paths);
    if !path.exists() {
        let default = CapacityControllerStateFile::default();
        write_capacity_controller_state_for_paths(paths, &default).await?;
        return Ok(default);
    }

    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<CapacityControllerStateFile>(&raw)
        .unwrap_or_else(|_| CapacityControllerStateFile::default());
    Ok(parsed)
}

pub(super) async fn write_capacity_controller_state_for_paths(
    paths: &RuntimePaths,
    state: &CapacityControllerStateFile,
) -> Result<(), ApplicationError> {
    let path = capacity_controller_state_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(state)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

// ── Logging ──────────────────────────────────────────────────────────────────

pub(super) async fn append_scaling_log_event(
    paths: &RuntimePaths,
    event: Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let path = scaling_log_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string(&event)?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await?;
    file.write_all(encoded.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    trim_ndjson_file(&path, max_entries).await?;
    Ok(())
}

async fn trim_ndjson_file(path: &Path, max_entries: usize) -> Result<(), ApplicationError> {
    if max_entries == 0 {
        return Ok(());
    }
    if !path.exists() {
        return Ok(());
    }

    let raw = fs::read_to_string(path).await?;
    let mut lines = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if lines.len() <= max_entries {
        return Ok(());
    }
    let start = lines.len().saturating_sub(max_entries);
    lines = lines[start..].to_vec();
    let output = format!("{}\n", lines.join("\n"));
    fs::write(path, output).await?;
    Ok(())
}

// ── Computation ──────────────────────────────────────────────────────────────

pub(super) fn compute_capacity_group_stats(
    agents: &[RuntimeUserAgent],
    tasks: &[WorkTask],
    draining_members: &[DrainingMemberState],
) -> HashMap<String, CapacityGroupStats> {
    let reports_to_map = build_effective_reports_to_map(agents);
    let mut group_by_agent = HashMap::<String, String>::new();
    let mut groups = HashMap::<String, CapacityGroupStats>::new();

    for agent in agents {
        let group_id = resolve_group_root_id(&agent.id, &reports_to_map);
        group_by_agent.insert(agent.id.clone(), group_id.clone());
        let entry = groups
            .entry(group_id.clone())
            .or_insert(CapacityGroupStats {
                queue_depth: 0,
                in_progress_work_orders: 0,
                risk_high_count: 0,
                weighted_backlog: 0,
                lead_active: false,
                member_active: 0,
                member_draining: 0,
                chief_agent_id: None,
                lead_agent_ids: vec![],
                member_agent_ids: vec![],
            });

        match agent.org_level.as_str() {
            "orchestrator" | "chief" => {
                if entry.chief_agent_id.is_none() {
                    entry.chief_agent_id = Some(agent.id.clone());
                }
            }
            "worker" | "lead" | "member" => {
                entry.member_active += 1;
                entry.member_agent_ids.push(agent.id.clone());
            }
            _ => {}
        }
    }

    let resolved_single_group = if groups.len() == 1 {
        groups.keys().next().cloned()
    } else {
        None
    };

    for task in tasks {
        let matched_assignee = resolve_runtime_agent(agents, &task.assignee)
            .ok()
            .flatten()
            .map(|agent| agent.id.clone());
        let group_id = matched_assignee
            .as_ref()
            .and_then(|agent_id| group_by_agent.get(agent_id))
            .cloned()
            .or_else(|| resolved_single_group.clone());
        let Some(group_id) = group_id else {
            continue;
        };
        let Some(group) = groups.get_mut(group_id.as_str()) else {
            continue;
        };

        let state = task_state_bucket(&task.status);
        let risk_level = normalize_task_risk(task);
        if state == "queue" {
            group.queue_depth += 1;
        }
        if state == "in-progress" {
            group.in_progress_work_orders += 1;
        }
        if state != "done" {
            if risk_level == RISK_LEVEL_HIGH {
                group.risk_high_count += 1;
                group.weighted_backlog += 3;
            } else {
                group.weighted_backlog += 1;
            }
        }
    }

    for draining in draining_members {
        if let Some(group) = groups.get_mut(draining.chief_group_id.as_str()) {
            group.member_draining += 1;
        }
    }

    groups
}

pub(super) fn first_chief_group_id(agents: &[RuntimeUserAgent]) -> Option<String> {
    let reports_to = build_effective_reports_to_map(agents);
    sorted_agent_refs(agents)
        .into_iter()
        .find(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
        .map(|agent| resolve_group_root_id(&agent.id, &reports_to))
}

pub(super) fn build_scaling_status_response(
    workdir: &str,
    chief_group_id: &str,
    stats: Option<&CapacityGroupStats>,
    controller_state: &CapacityControllerStateFile,
    policy: &RuntimeScalingPolicyItem,
) -> RuntimeScalingStatusResponse {
    if let Some(group) = stats {
        let throughput = std::cmp::max(1, policy.target_throughput_per_member as usize);
        let mut desired = ((group.weighted_backlog as f64) / throughput as f64).ceil() as usize;
        desired = desired.max(policy.min_members as usize);
        desired = desired.min(policy.max_members as usize);
        return RuntimeScalingStatusResponse {
            workdir: workdir.to_string(),
            chief_group_id: chief_group_id.to_string(),
            queue_depth: group.queue_depth,
            in_progress_work_orders: group.in_progress_work_orders,
            risk_high_count: group.risk_high_count,
            lead: RuntimeScalingLeadStatus {
                required: group.risk_high_count > 0
                    || group.in_progress_work_orders >= 2
                    || group.queue_depth >= 3,
                active: group.lead_active,
            },
            members: RuntimeScalingMembersStatus {
                desired,
                active: group.member_active,
                draining: group.member_draining,
            },
            controller_state: controller_state.phase.clone(),
            last_evaluated_at: controller_state.last_evaluated_at.clone(),
        };
    }

    RuntimeScalingStatusResponse {
        workdir: workdir.to_string(),
        chief_group_id: chief_group_id.to_string(),
        queue_depth: 0,
        in_progress_work_orders: 0,
        risk_high_count: 0,
        lead: RuntimeScalingLeadStatus {
            required: false,
            active: false,
        },
        members: RuntimeScalingMembersStatus {
            desired: 0,
            active: 0,
            draining: 0,
        },
        controller_state: controller_state.phase.clone(),
        last_evaluated_at: controller_state.last_evaluated_at.clone(),
    }
}

pub(super) fn build_reconcile_decisions(
    stats: &CapacityGroupStats,
    policy: &RuntimeScalingPolicyItem,
) -> Vec<PlannedScalingDecision> {
    let mut decisions = Vec::<PlannedScalingDecision>::new();
    let throughput = std::cmp::max(1, policy.target_throughput_per_member as usize);
    let mut desired_member_count =
        ((stats.weighted_backlog as f64) / (throughput as f64)).ceil() as usize;
    desired_member_count = desired_member_count.max(policy.min_members as usize);
    desired_member_count = desired_member_count.min(policy.max_members as usize);
    let required_lead =
        stats.risk_high_count > 0 || stats.in_progress_work_orders >= 2 || stats.queue_depth >= 3;
    if required_lead && !stats.lead_active {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_LEAD.to_string(),
            action: ACTION_ACTIVATE.to_string(),
            delta: 1,
            reason: "lead-required-by-load".to_string(),
        });
    }
    if !required_lead
        && stats.lead_active
        && stats.in_progress_work_orders <= 1
        && stats.risk_high_count == 0
    {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_LEAD.to_string(),
            action: ACTION_DEACTIVATE.to_string(),
            delta: 1,
            reason: "lead-idle-deactivate".to_string(),
        });
    }

    if desired_member_count > stats.member_active {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_MEMBER.to_string(),
            action: ACTION_UP.to_string(),
            delta: (desired_member_count - stats.member_active).min(1),
            reason: "weighted-backlog-over-target".to_string(),
        });
    } else if desired_member_count < stats.member_active && stats.risk_high_count == 0 {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_MEMBER.to_string(),
            action: ACTION_DOWN.to_string(),
            delta: (stats.member_active - desired_member_count).min(1),
            reason: "idle-capacity-drain".to_string(),
        });
    }

    decisions
}

pub(super) fn choose_parent_for_new_member(
    chief_group_id: &str,
    agents: &[RuntimeUserAgent],
) -> Option<String> {
    // Workers report directly to orchestrator
    find_first_agent(agents, |agent| agent.id == chief_group_id)
        .map(|agent| agent.id.clone())
}

pub(super) fn resolve_scaling_apply_event_type(applied: &[RuntimeScalingDecisionItem]) -> &'static str {
    if applied.is_empty() {
        return "scaling.evaluated";
    }

    if applied
        .iter()
        .any(|decision| decision.role_type == ROLE_TYPE_LEAD && decision.action == ACTION_ACTIVATE)
    {
        return "lead.activated";
    }
    if applied.iter().any(|decision| {
        decision.role_type == ROLE_TYPE_LEAD && decision.action == ACTION_DEACTIVATE
    }) {
        return "lead.deactivated";
    }
    if applied.iter().any(|decision| decision.action == ACTION_UP) {
        return "scaling.up";
    }
    if applied
        .iter()
        .any(|decision| decision.action == ACTION_DOWN)
    {
        return "scaling.down";
    }
    "scaling.evaluated"
}

pub(super) fn is_auto_managed_lead(agent: &RuntimeUserAgent) -> bool {
    if agent.org_level != "worker" && agent.org_level != "lead" {
        return false;
    }

    let persona = agent.persona_summary.trim();
    if persona == AUTO_MANAGED_LEAD_PERSONA_SUMMARY {
        return true;
    }

    agent
        .display_name
        .starts_with(AUTO_MANAGED_LEAD_DISPLAY_PREFIX)
}
