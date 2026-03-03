use std::collections::{HashMap, HashSet};

use crate::{
    application::{
        dto::runtime::{RuntimeOrgChartGroupItem, RuntimeOrgChartNodeItem},
        errors::ApplicationError,
        ports::outbound::RuntimeUserAgent,
    },
    domain::runtime::{
        entities::WorkTask,
        services::ExecutionMode,
    },
};

use super::{can_report_to, normalize_task_risk, policy::RISK_LEVEL_HIGH, resolve_runtime_agent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkExecutionMode {
    Auto,
    Single,
    Multi,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct WorkMemberScoringPolicy {
    pub(super) base_implementation_profile_bonus: i32,
    pub(super) backend_match_bonus: i32,
    pub(super) backend_fallback_bonus: i32,
    pub(super) rag_match_bonus: i32,
    pub(super) rag_fallback_bonus: i32,
    pub(super) frontend_match_bonus: i32,
    pub(super) frontend_fallback_bonus: i32,
    pub(super) quality_match_bonus: i32,
    pub(super) quality_fallback_bonus: i32,
    pub(super) high_risk_bonus: i32,
}

impl WorkMemberScoringPolicy {
    fn sanitized(self) -> Self {
        Self {
            base_implementation_profile_bonus: self.base_implementation_profile_bonus.max(0),
            backend_match_bonus: self.backend_match_bonus.max(0),
            backend_fallback_bonus: self.backend_fallback_bonus.max(0),
            rag_match_bonus: self.rag_match_bonus.max(0),
            rag_fallback_bonus: self.rag_fallback_bonus.max(0),
            frontend_match_bonus: self.frontend_match_bonus.max(0),
            frontend_fallback_bonus: self.frontend_fallback_bonus.max(0),
            quality_match_bonus: self.quality_match_bonus.max(0),
            quality_fallback_bonus: self.quality_fallback_bonus.max(0),
            high_risk_bonus: self.high_risk_bonus.max(0),
        }
    }
}

impl Default for WorkMemberScoringPolicy {
    fn default() -> Self {
        Self {
            // 기존 하드코딩 점수를 정책값으로 승격:
            // implementation/profile=+2, 도메인 매치=+6, 비매치 fallback=+1, high-risk=+2
            base_implementation_profile_bonus: 2,
            backend_match_bonus: 6,
            backend_fallback_bonus: 1,
            rag_match_bonus: 6,
            rag_fallback_bonus: 1,
            frontend_match_bonus: 6,
            frontend_fallback_bonus: 1,
            quality_match_bonus: 4,
            quality_fallback_bonus: 1,
            high_risk_bonus: 2,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct WorkRoutingPolicy {
    pub(super) multi_target_files_threshold: usize,
    pub(super) multi_domain_threshold: usize,
    pub(super) multi_required_roles_threshold: usize,
    pub(super) multi_low_risk_member_limit: usize,
    pub(super) multi_high_risk_member_limit: usize,
    pub(super) scoring: WorkMemberScoringPolicy,
    /// experience_store에서 계산된 에이전트별 보너스 (Phase 7)
    /// key: agent_id, value: clamp(-15, +15) 점수
    pub(super) experience_bonus_by_agent_id: HashMap<String, i32>,
    /// Phase 52: expertise-scores.json 기반 도메인 전문성 보너스
    /// key: agent_id, value: 보너스 점수 (최대 +10)
    pub(super) expertise_bonus_by_agent_id: HashMap<String, i32>,
}

impl WorkRoutingPolicy {
    pub(super) fn sanitized(self) -> Self {
        Self {
            multi_target_files_threshold: self.multi_target_files_threshold.max(1),
            multi_domain_threshold: self.multi_domain_threshold.max(1),
            multi_required_roles_threshold: self.multi_required_roles_threshold.max(1),
            multi_low_risk_member_limit: self.multi_low_risk_member_limit.max(1),
            multi_high_risk_member_limit: self.multi_high_risk_member_limit.max(1),
            scoring: self.scoring.sanitized(),
            experience_bonus_by_agent_id: self.experience_bonus_by_agent_id,
            expertise_bonus_by_agent_id: self.expertise_bonus_by_agent_id,
        }
    }
}

pub(super) fn infer_org_level_from_role_name(role_name: &str) -> String {
    let normalized = role_name.trim().to_lowercase();
    if normalized.contains("chief") || normalized.contains("orchestrator") {
        return "orchestrator".to_string();
    }
    // "lead" maps to "worker" in the 2-tier system
    "worker".to_string()
}

pub(super) fn org_level_priority(level: &str) -> usize {
    match level {
        "orchestrator" | "chief" => 0,
        "worker" | "lead" | "member" => 1,
        _ => 2,
    }
}

pub(super) fn build_effective_reports_to_map(
    agents: &[RuntimeUserAgent],
) -> HashMap<String, Option<String>> {
    let by_id: HashMap<&str, &RuntimeUserAgent> = agents
        .iter()
        .map(|agent| (agent.id.as_str(), agent))
        .collect();
    let mut reports_to: HashMap<String, Option<String>> = agents
        .iter()
        .map(|agent| {
            let normalized_parent = agent.reports_to.as_deref().and_then(|parent_id| {
                if parent_id == agent.id.as_str() {
                    return None;
                }
                let parent = by_id.get(parent_id).copied()?;
                can_report_to(agent.org_level.as_str(), parent.org_level.as_str())
                    .then_some(parent_id.to_string())
            });
            (agent.id.clone(), normalized_parent)
        })
        .collect();

    let ids: Vec<String> = agents.iter().map(|agent| agent.id.clone()).collect();
    for id in &ids {
        if has_reports_to_cycle(id, &reports_to) {
            reports_to.insert(id.clone(), None);
        }
    }

    let orchestrator_ids: Vec<String> = agents
        .iter()
        .filter(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
        .map(|agent| agent.id.clone())
        .collect();

    let orchestrator_fallback = (orchestrator_ids.len() == 1).then(|| orchestrator_ids[0].clone());

    for agent in agents {
        let has_parent = reports_to
            .get(&agent.id)
            .and_then(|value| value.as_deref())
            .is_some();
        if has_parent {
            continue;
        }

        let fallback_parent = match agent.org_level.as_str() {
            "orchestrator" | "chief" => None,
            // Workers report directly to orchestrator
            _ => orchestrator_fallback.clone().filter(|id| id != &agent.id),
        };
        reports_to.insert(agent.id.clone(), fallback_parent);
    }

    reports_to
}

fn has_reports_to_cycle(start_id: &str, reports_to: &HashMap<String, Option<String>>) -> bool {
    let mut visited = HashSet::new();
    let mut cursor = Some(start_id.to_string());
    while let Some(current_id) = cursor {
        if !visited.insert(current_id.clone()) {
            return true;
        }
        cursor = reports_to
            .get(&current_id)
            .and_then(|next| next.as_ref().cloned());
    }

    false
}

pub(super) fn resolve_group_root_id(
    agent_id: &str,
    reports_to: &HashMap<String, Option<String>>,
) -> String {
    let mut root = agent_id.to_string();
    let mut visited = HashSet::new();
    let mut cursor = Some(agent_id.to_string());

    while let Some(current_id) = cursor {
        if !visited.insert(current_id.clone()) {
            break;
        }
        root = current_id.clone();
        cursor = reports_to
            .get(&current_id)
            .and_then(|next| next.as_ref().cloned());
    }

    root
}

/// Find the orchestrator (formerly lead/chief) above this agent in the hierarchy.
pub(super) fn resolve_team_lead_id(
    agent_id: &str,
    reports_to: &HashMap<String, Option<String>>,
    org_level_by_id: &HashMap<String, String>,
) -> Option<String> {
    let mut visited = HashSet::new();
    let mut cursor = Some(agent_id.to_string());
    while let Some(current_id) = cursor {
        if !visited.insert(current_id.clone()) {
            return None;
        }

        let level = org_level_by_id.get(&current_id)?;
        if level == "orchestrator" || level == "chief" {
            return Some(current_id);
        }
        cursor = reports_to
            .get(&current_id)
            .and_then(|next| next.as_ref().cloned());
    }

    None
}

pub(super) fn build_org_chart_groups(
    nodes: &[RuntimeOrgChartNodeItem],
) -> Vec<RuntimeOrgChartGroupItem> {
    let node_by_id: HashMap<&str, &RuntimeOrgChartNodeItem> = nodes
        .iter()
        .map(|node| (node.agent_id.as_str(), node))
        .collect();
    let mut grouped: HashMap<String, RuntimeOrgChartGroupItem> = HashMap::new();

    for node in nodes {
        let root_node = node_by_id.get(node.group_id.as_str()).copied();
        let group_name = root_node
            .map(|root| format!("{} Group", root.display_name))
            .unwrap_or_else(|| format!("Group {}", node.group_id));

        let group =
            grouped
                .entry(node.group_id.clone())
                .or_insert_with(|| RuntimeOrgChartGroupItem {
                    group_id: node.group_id.clone(),
                    group_name,
                    root_agent_id: node.group_id.clone(),
                    chief_agent_id: None,
                    lead_agent_ids: Vec::new(),
                    member_agent_ids: Vec::new(),
                    agent_ids: Vec::new(),
                });

        group.agent_ids.push(node.agent_id.clone());
        match node.org_level.as_str() {
            "orchestrator" | "chief" => {
                if group.chief_agent_id.is_none() {
                    group.chief_agent_id = Some(node.agent_id.clone());
                }
            }
            _ => group.member_agent_ids.push(node.agent_id.clone()),
        }
    }

    let mut groups: Vec<RuntimeOrgChartGroupItem> = grouped.into_values().collect();
    for group in &mut groups {
        group.agent_ids.sort();
        group.agent_ids.dedup();
        group.lead_agent_ids.sort();
        group.lead_agent_ids.dedup();
        group.member_agent_ids.sort();
        group.member_agent_ids.dedup();
    }
    groups.sort_by(|a, b| {
        a.group_name
            .cmp(&b.group_name)
            .then(a.group_id.cmp(&b.group_id))
    });

    groups
}

pub(super) fn sorted_agent_refs(agents: &[RuntimeUserAgent]) -> Vec<&RuntimeUserAgent> {
    let mut values: Vec<&RuntimeUserAgent> = agents.iter().collect();
    values.sort_by(|a, b| {
        a.display_name
            .cmp(&b.display_name)
            .then(a.role_name.cmp(&b.role_name))
            .then(a.id.cmp(&b.id))
    });
    values
}

pub(super) fn find_first_agent<F>(
    agents: &[RuntimeUserAgent],
    predicate: F,
) -> Option<RuntimeUserAgent>
where
    F: Fn(&RuntimeUserAgent) -> bool,
{
    sorted_agent_refs(agents)
        .into_iter()
        .find(|agent| predicate(agent))
        .cloned()
}

fn resolve_stage_executor(
    stage: &str,
    active_task: &WorkTask,
    agents: &[RuntimeUserAgent],
    reports_to: &HashMap<String, Option<String>>,
    org_level_by_id: &HashMap<String, String>,
) -> Result<RuntimeUserAgent, ApplicationError> {
    if agents.is_empty() {
        return Err(ApplicationError::Validation(
            "현재 workdir에 등록된 에이전트가 없습니다.".to_string(),
        ));
    }

    let assignee = resolve_runtime_agent(agents, active_task.assignee.as_str())?;
    let assignee_id = assignee.map(|agent| agent.id.clone());

    let is_orchestrator = |agent: &RuntimeUserAgent| -> bool {
        agent.org_level == "orchestrator" || agent.org_level == "chief"
    };
    let is_worker = |agent: &RuntimeUserAgent| -> bool {
        agent.org_level == "worker" || agent.org_level == "member" || agent.org_level == "lead"
    };

    if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        if let Some(agent) = find_first_agent(agents, |agent| {
            is_orchestrator(agent) && agent.role_name.to_lowercase().contains("integration")
        }) {
            return Ok(agent);
        }

        if let Some(agent) = find_first_agent(agents, |agent| {
            is_orchestrator(agent)
                && reports_to
                    .get(&agent.id)
                    .and_then(|value| value.as_deref())
                    .is_none()
        }) {
            return Ok(agent);
        }

        if let Some(agent) = find_first_agent(agents, is_orchestrator) {
            return Ok(agent);
        }
    }

    if stage == "WORK" {
        if let Some(agent) = assignee.cloned()
            && is_worker(&agent)
        {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |a| is_worker(a)) {
            return Ok(agent);
        }
        return Err(ApplicationError::Validation(
            "WORK 단계 실행 가능한 worker 에이전트가 없습니다. orchestrator는 WORK 자동 실행 대상이 아닙니다."
                .to_string(),
        ));
    }

    if stage == "REVIEW" {
        if let Some(assignee_id) = assignee_id.as_deref()
            && let Some(orch_id) = resolve_team_lead_id(assignee_id, reports_to, org_level_by_id)
            && let Some(agent) = find_first_agent(agents, |candidate| candidate.id == orch_id)
        {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, is_orchestrator) {
            return Ok(agent);
        }
    }

    if stage == "COMPOUND" {
        if let Some(assignee_id) = assignee_id.as_deref() {
            let group_root_id = resolve_group_root_id(assignee_id, reports_to);
            if let Some(agent) = find_first_agent(agents, |candidate| {
                candidate.id == group_root_id && is_orchestrator(candidate)
            }) {
                return Ok(agent);
            }
        }

        if let Some(agent) = find_first_agent(agents, |agent| {
            is_orchestrator(agent) && agent.role_name.to_lowercase().contains("integration")
        }) {
            return Ok(agent);
        }

        if let Some(agent) = find_first_agent(agents, is_orchestrator) {
            return Ok(agent);
        }
    }

    find_first_agent(agents, |_| true).ok_or_else(|| {
        ApplicationError::Validation(format!("stage {} 실행자를 결정하지 못했습니다.", stage))
    })
}

pub(super) fn resolve_stage_executors(
    stage: &str,
    active_task: &WorkTask,
    agents: &[RuntimeUserAgent],
    reports_to: &HashMap<String, Option<String>>,
    org_level_by_id: &HashMap<String, String>,
    required_work_roles: Option<&HashSet<String>>,
    routing_policy: WorkRoutingPolicy,
) -> Result<Vec<RuntimeUserAgent>, ApplicationError> {
    let primary = resolve_stage_executor(stage, active_task, agents, reports_to, org_level_by_id)?;
    if stage != "WORK" {
        return Ok(vec![primary]);
    }

    let assignee = resolve_runtime_agent(agents, active_task.assignee.as_str())?;
    let assignee_id = assignee
        .map(|agent| agent.id.clone())
        .unwrap_or_else(|| primary.id.clone());
    let group_root_id = resolve_group_root_id(&assignee_id, reports_to);
    let routing_policy = routing_policy.sanitized();

    // 같은 orchestrator 그룹에 속한 worker를 모두 후보로 삼는다.
    let is_worker_level = |level: &str| -> bool {
        matches!(level, "worker" | "member" | "lead")
    };
    let mut member_candidates = sorted_agent_refs(agents)
        .into_iter()
        .filter(|agent| is_worker_level(&agent.org_level))
        .filter(|agent| resolve_group_root_id(&agent.id, reports_to) == group_root_id)
        .cloned()
        .collect::<Vec<_>>();

    if member_candidates.is_empty() {
        member_candidates = sorted_agent_refs(agents)
            .into_iter()
            .filter(|agent| is_worker_level(&agent.org_level))
            .cloned()
            .collect::<Vec<_>>();
    }
    member_candidates.sort_by(|left, right| {
        let left_score = score_member_for_work_task(
            left,
            active_task,
            &routing_policy.scoring,
            &routing_policy.experience_bonus_by_agent_id,
            &routing_policy.expertise_bonus_by_agent_id,
        );
        let right_score = score_member_for_work_task(
            right,
            active_task,
            &routing_policy.scoring,
            &routing_policy.experience_bonus_by_agent_id,
            &routing_policy.expertise_bonus_by_agent_id,
        );
        right_score
            .cmp(&left_score)
            .then(left.display_name.cmp(&right.display_name))
            .then(left.id.cmp(&right.id))
    });

    let requested_mode = requested_work_execution_mode(active_task);
    let use_multi_member = match requested_mode {
        WorkExecutionMode::Single => false,
        WorkExecutionMode::Multi => true,
        WorkExecutionMode::Auto => should_use_multi_member_work_execution(
            active_task,
            required_work_roles,
            routing_policy.clone(),
        ),
    };
    if !use_multi_member {
        let selected_members = select_member_candidates(member_candidates, 1, required_work_roles);
        if let Some(member) = selected_members.into_iter().next() {
            return Ok(vec![member]);
        }
        return Ok(vec![primary]);
    }

    let mut selected = Vec::<RuntimeUserAgent>::new();

    // Phase 39: 지시 복잡도 점수 기반으로 worker_limit 동적 상향 조정
    let base_member_limit = if normalize_task_risk(active_task) == RISK_LEVEL_HIGH {
        routing_policy.multi_high_risk_member_limit
    } else {
        routing_policy.multi_low_risk_member_limit
    };
    let complexity_score = compute_task_complexity_score(active_task);
    let member_limit = if complexity_score >= 20 {
        base_member_limit.max(3)
    } else if complexity_score >= 10 {
        base_member_limit.max(2)
    } else {
        base_member_limit
    };
    selected.extend(select_member_candidates(
        member_candidates,
        member_limit,
        required_work_roles,
    ));
    if is_worker_level(&primary.org_level) {
        selected.push(primary);
    }

    let deduped = dedupe_agents(selected);
    if deduped.is_empty() {
        return Err(ApplicationError::Validation(
            "WORK 단계 실행자를 결정하지 못했습니다. worker 에이전트를 확인해 주세요."
                .to_string(),
        ));
    }

    Ok(deduped)
}

fn select_member_candidates(
    mut member_candidates: Vec<RuntimeUserAgent>,
    member_limit: usize,
    required_work_roles: Option<&HashSet<String>>,
) -> Vec<RuntimeUserAgent> {
    if member_limit == 0 || member_candidates.is_empty() {
        return Vec::new();
    }

    if let Some(required_roles) = required_work_roles {
        let mut normalized_required_roles = required_roles
            .iter()
            .map(|value| normalize_work_role_name(value))
            .filter(|value| !value.is_empty())
            .collect::<HashSet<_>>();
        normalized_required_roles.retain(|role| !role.contains("lead") && !role.contains("chief"));

        if !normalized_required_roles.is_empty() {
            let mut prioritized = Vec::<RuntimeUserAgent>::new();
            let mut fallback = Vec::<RuntimeUserAgent>::new();

            for candidate in member_candidates {
                let normalized_role = normalize_work_role_name(candidate.role_name.as_str());
                if normalized_required_roles.contains(&normalized_role) {
                    prioritized.push(candidate);
                } else {
                    fallback.push(candidate);
                }
            }

            if prioritized.is_empty() {
                // required roles와 일치하는 에이전트가 없으면 일반 fallback 사용
                fallback.truncate(member_limit);
                return fallback;
            }

            // required_work_roles가 지정된 경우:
            // 1. prioritized 전원 실행 (member_limit으로 자르지 않음 — chief가 명시한 workstream 수 존중)
            // 2. fallback(과거 작업에서 생성된 무관한 auto 에이전트 등)은 추가하지 않음
            return prioritized;
        }
    }

    member_candidates.truncate(member_limit);
    member_candidates
}

fn dedupe_agents(selected: Vec<RuntimeUserAgent>) -> Vec<RuntimeUserAgent> {
    let mut deduped = Vec::<RuntimeUserAgent>::new();
    let mut seen = HashSet::<String>::new();
    for agent in selected {
        if seen.insert(agent.id.clone()) {
            deduped.push(agent);
        }
    }
    deduped
}

fn should_use_multi_member_work_execution(
    active_task: &WorkTask,
    required_work_roles: Option<&HashSet<String>>,
    routing_policy: WorkRoutingPolicy,
) -> bool {
    if normalize_task_risk(active_task) == RISK_LEVEL_HIGH {
        return true;
    }
    if active_task.work_id.contains("-readjust-") {
        return true;
    }
    if active_task.target_files.len() >= routing_policy.multi_target_files_threshold {
        return true;
    }
    if count_target_scope_domains(&active_task.target_files)
        >= routing_policy.multi_domain_threshold
    {
        return true;
    }

    let Some(required_roles) = required_work_roles else {
        return false;
    };
    let normalized_required_roles = required_roles
        .iter()
        .map(|value| normalize_work_role_name(value))
        .filter(|value| !value.is_empty())
        .filter(|role| !role.contains("lead") && !role.contains("chief"))
        .collect::<HashSet<_>>();
    normalized_required_roles.len() >= routing_policy.multi_required_roles_threshold
}

fn requested_work_execution_mode(task: &WorkTask) -> WorkExecutionMode {
    let Some(value) = task.work_execution_mode.as_deref() else {
        return WorkExecutionMode::Auto;
    };

    match value.trim().to_lowercase().as_str() {
        "single" | "single-member" | "single_member" | "singlemember" => WorkExecutionMode::Single,
        "multi" | "multi-agent" | "multi_agent" | "multiagent" => WorkExecutionMode::Multi,
        _ => WorkExecutionMode::Auto,
    }
}

fn count_target_scope_domains(target_files: &[String]) -> usize {
    let mut domains = HashSet::<&'static str>::new();
    for value in target_files {
        let normalized = value.trim().to_lowercase();
        if normalized.is_empty() {
            continue;
        }
        if normalized.contains("web/src/")
            || normalized.ends_with(".tsx")
            || normalized.ends_with(".ts")
            || normalized.ends_with(".css")
        {
            domains.insert("frontend");
            continue;
        }
        if normalized.contains("mcp-server/src/")
            || normalized.ends_with(".rs")
            || normalized.contains("/api/")
        {
            domains.insert("backend");
            continue;
        }
        if normalized.contains("rag-engine/")
            || normalized.contains("knowledge-base/")
            || normalized.contains("rag/")
        {
            domains.insert("rag");
            continue;
        }
        domains.insert("other");
    }
    domains.len()
}

fn score_member_for_work_task(
    member: &RuntimeUserAgent,
    task: &WorkTask,
    scoring: &WorkMemberScoringPolicy,
    experience_bonus_by_agent_id: &HashMap<String, i32>,
    expertise_bonus_by_agent_id: &HashMap<String, i32>,
) -> i32 {
    let task_context = format!(
        "{} {} {}",
        task.title.to_lowercase(),
        task.dod.join(" ").to_lowercase(),
        normalize_task_risk(task)
    );
    let member_profile = format!(
        "{} {} {}",
        member.role_name.to_lowercase(),
        member.persona_summary.to_lowercase(),
        member.primary_goal.to_lowercase()
    );
    let mut score = 0i32;

    if member_profile.contains("implementation")
        || member_profile.contains("backend")
        || member_profile.contains("engineer")
    {
        score += scoring.base_implementation_profile_bonus;
    }

    if has_any_keyword(
        &task_context,
        &[
            "refactor",
            "리팩토링",
            "architecture",
            "아키텍처",
            "api",
            "server",
            "bug",
            "fix",
            "test",
            "코드",
        ],
    ) {
        if has_any_keyword(
            &member_profile,
            &[
                "implementation",
                "backend",
                "engineer",
                "server",
                "platform",
            ],
        ) {
            score += scoring.backend_match_bonus;
        } else {
            score += scoring.backend_fallback_bonus;
        }
    }

    if has_any_keyword(
        &task_context,
        &[
            "rag",
            "embedding",
            "index",
            "retrieval",
            "search",
            "bm25",
            "chroma",
            "context",
        ],
    ) {
        if has_any_keyword(
            &member_profile,
            &[
                "rag",
                "data",
                "retrieval",
                "search",
                "embedding",
                "ml",
                "analyst",
            ],
        ) {
            score += scoring.rag_match_bonus;
        } else {
            score += scoring.rag_fallback_bonus;
        }
    }

    if has_any_keyword(
        &task_context,
        &["ui", "ux", "frontend", "dashboard", "디자인", "화면"],
    ) {
        if has_any_keyword(&member_profile, &["frontend", "ui", "ux", "design", "web"]) {
            score += scoring.frontend_match_bonus;
        } else {
            score += scoring.frontend_fallback_bonus;
        }
    }

    if has_any_keyword(
        &task_context,
        &["review", "audit", "qa", "검토", "품질", "리스크"],
    ) {
        if has_any_keyword(
            &member_profile,
            &["qa", "review", "quality", "risk", "test"],
        ) {
            score += scoring.quality_match_bonus;
        } else {
            score += scoring.quality_fallback_bonus;
        }
    }

    if normalize_task_risk(task) == RISK_LEVEL_HIGH {
        score += scoring.high_risk_bonus;
    }

    // Phase 7: experience-based bonus (에피소드 3개 미만 에이전트는 0)
    score += experience_bonus_by_agent_id
        .get(&member.id)
        .copied()
        .unwrap_or(0);

    // Phase 52: expertise-based bonus (도메인 전문성 보너스, 최대 +10)
    score += expertise_bonus_by_agent_id
        .get(&member.id)
        .copied()
        .unwrap_or(0);

    score
}

fn has_any_keyword(value: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|keyword| value.contains(keyword))
}

fn normalize_work_role_name(raw: &str) -> String {
    raw.trim()
        .trim_matches(|ch: char| {
            matches!(
                ch,
                '`' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | '.' | ';' | ':'
            )
        })
        .replace('_', "-")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}

#[derive(Debug, Clone)]
pub(super) struct WorkExecutionPlan {
    pub(super) lead: Option<RuntimeUserAgent>,
    pub(super) workers: Vec<RuntimeUserAgent>,
}

pub(super) fn build_work_execution_plan(
    selected_agents: &[RuntimeUserAgent],
    task: &WorkTask,
    routing_policy: WorkRoutingPolicy,
) -> WorkExecutionPlan {
    let is_worker_level = |level: &str| -> bool {
        matches!(level, "worker" | "member" | "lead")
    };

    // In the 2-tier system there's no separate lead; pick first worker as lead if multiple
    let lead = if selected_agents.len() > 1 {
        selected_agents.iter().find(|a| is_worker_level(&a.org_level)).cloned()
    } else {
        None
    };

    let mut workers = selected_agents
        .iter()
        .filter(|agent| is_worker_level(&agent.org_level))
        .cloned()
        .collect::<Vec<_>>();
    let sanitized = routing_policy.sanitized();
    let scoring = sanitized.scoring;
    let exp_bonus = &sanitized.experience_bonus_by_agent_id;
    let exp2_bonus = &sanitized.expertise_bonus_by_agent_id;
    workers.sort_by(|left, right| {
        let left_score = score_member_for_work_task(left, task, &scoring, exp_bonus, exp2_bonus);
        let right_score = score_member_for_work_task(right, task, &scoring, exp_bonus, exp2_bonus);
        right_score
            .cmp(&left_score)
            .then(left.display_name.cmp(&right.display_name))
            .then(left.id.cmp(&right.id))
    });

    WorkExecutionPlan { lead, workers }
}

pub(super) fn summarize_work_execution_plan(plan: &WorkExecutionPlan) -> String {
    let lead_summary = plan
        .lead
        .as_ref()
        .map(|agent| format!("{}({})", agent.display_name, agent.id))
        .unwrap_or_else(|| "none".to_string());
    let worker_summary = if plan.workers.is_empty() {
        "none".to_string()
    } else {
        plan.workers
            .iter()
            .map(|agent| format!("{}({})", agent.display_name, agent.id))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("lead={} -> workers={}", lead_summary, worker_summary)
}

// ── Phase 39 → expanded: 지시 복잡도 점수 계산 (0–100) ──────────────────────

/// 작업 복잡도 점수를 계산한다.
/// 파일 수·DoD 수·제목+목표 길이·크로스 도메인·위험도를 종합해 0–100 범위의 점수를 반환한다.
/// ExecutionMode 결정에 사용: <20 Solo, 20-50 Standard, >50 Full.
pub(super) fn compute_task_complexity_score(task: &WorkTask) -> u32 {
    // file_score: 파일당 3점, 최대 30
    let file_score = (task.target_files.len() * 3).min(30) as u32;
    // dod_score: DoD 항목당 5점, 최대 30
    let dod_score = (task.dod.len() * 5).min(30) as u32;
    // word_score: 제목+목표 단어 수 / 8, 최대 15
    let word_score = {
        let title_words = task.title.split_whitespace().count();
        let goal_words = task
            .goal
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .count();
        ((title_words + goal_words) / 8).min(15) as u32
    };
    // cross_domain_score: 파일이 속한 고유 도메인 수 × 5, 최대 15
    let cross_domain_score = {
        let mut domains = std::collections::HashSet::new();
        for file in &task.target_files {
            if let Some(domain) = super::experience_store::classify_file_domain(file) {
                domains.insert(domain);
            }
        }
        (domains.len() * 5).min(15) as u32
    };
    // risk_bonus: 고위험 10점
    let risk_bonus: u32 = if normalize_task_risk(task) == RISK_LEVEL_HIGH {
        10
    } else {
        0
    };
    (file_score + dod_score + word_score + cross_domain_score + risk_bonus).min(100)
}

/// Determine execution mode for a task based on its complexity score.
pub(super) fn determine_execution_mode_for_task(task: &WorkTask) -> ExecutionMode {
    let score = compute_task_complexity_score(task);
    crate::domain::runtime::services::determine_execution_mode(score)
}

// ── Phase 52: 전문성 기반 에이전트 우선 배정 ─────────────────────────────────

/// target_files의 지배적 도메인(backend/frontend/test/infra)을 파악하고,
/// expertise-scores.json 기반으로 에이전트별 보너스 점수를 계산한다 (Phase 52).
/// 반환: agent_id → 보너스 (0~10점).
pub(super) fn compute_expertise_bonus_by_agent_id(
    target_files: &[String],
    expertise: &super::experience_store::AgentExpertiseScores,
) -> HashMap<String, i32> {
    // 지배적 도메인 계산 (target_files 분류)
    let mut domain_counts: HashMap<&str, usize> = HashMap::new();
    for file in target_files {
        if let Some(domain) = super::experience_store::classify_file_domain(file) {
            *domain_counts.entry(domain).or_insert(0) += 1;
        }
    }
    let dominant_domain = domain_counts
        .iter()
        .max_by_key(|(_, count)| *count)
        .map(|(domain, _)| *domain);

    let Some(domain) = dominant_domain else {
        return HashMap::new();
    };

    // 각 에이전트의 해당 도메인 전문성 점수 계산
    let mut result: HashMap<String, i32> = HashMap::new();
    for (agent_id, score_entry) in &expertise.scores {
        let domain_count = match domain {
            "backend" => score_entry.backend,
            "frontend" => score_entry.frontend,
            "test" => score_entry.test,
            "infra" => score_entry.infra,
            _ => 0,
        };
        if score_entry.total_episodes == 0 || domain_count == 0 {
            continue;
        }
        // 도메인 전문성 비율 (0~100%) → 0~10점
        let ratio = (domain_count * 100) / score_entry.total_episodes.max(1);
        let bonus = (ratio / 10).min(10) as i32;
        if bonus > 0 {
            result.insert(agent_id.clone(), bonus);
        }
    }
    result
}
