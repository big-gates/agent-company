use std::collections::{HashMap, HashSet};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::domain::project::{
    entities::{Department, OpportunityScanStatus},
    episode::{InsightType, LearningInsight},
    proposal::{
        EstimatedEffort, Impact, OpportunitySignal, Proposal, ProposalCategory, ProposalKind,
        ProposalOrigin, ProposalStatus, calculate_risk_score,
    },
    shared_context::{ContextType, SharedContext},
    task::{Task, TaskStatus},
};

// ---------------------------------------------------------------------------
// Snapshot models
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct DepartmentOpportunityInput {
    pub department: Department,
    pub tasks: Vec<Task>,
    pub pending_contexts: Vec<SharedContext>,
    pub learning_insights: Vec<LearningInsight>,
    pub active_agents: usize,
}

#[derive(Clone, Debug)]
pub struct OpportunityProjectSnapshot {
    pub project_id: String,
    pub departments: Vec<DepartmentOpportunityInput>,
    pub existing_proposals: Vec<Proposal>,
}

// ---------------------------------------------------------------------------
// Opportunity models
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct OpportunityCandidate {
    pub project_id: String,
    pub source_department_id: String,
    pub target_department_ids: Vec<String>,
    pub title: String,
    pub description: String,
    pub reason: String,
    pub estimated_impact: Impact,
    pub proposal_kind: ProposalKind,
    pub category: ProposalCategory,
    pub origin: ProposalOrigin,
    pub confidence_score: f64,
    pub risk_score: f64,
    pub estimated_effort: EstimatedEffort,
    pub source_signals: Vec<OpportunitySignal>,
    pub execution_plan_summary: Option<String>,
    pub suggested_task_count: u32,
    pub requires_user_review: bool,
    pub fingerprint: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct OpportunityScanReport {
    pub candidates_detected: usize,
    pub proposals_created: usize,
    pub opportunities: Vec<Proposal>,
    pub signals: Vec<OpportunitySignal>,
    pub scan_status: OpportunityScanStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CliEnrichmentResult {
    pub title: String,
    pub description: String,
    pub reason: String,
    pub proposal_kind: ProposalKind,
    pub estimated_effort: EstimatedEffort,
    #[serde(default)]
    pub execution_plan_summary: Option<String>,
    #[serde(default)]
    pub suggested_tasks: Vec<String>,
    #[serde(default)]
    pub impact_rationale: Option<String>,
    #[serde(default)]
    pub confidence_adjustment: Option<f64>,
    #[serde(default)]
    pub needs_human_attention: bool,
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

pub fn detect_opportunities(snapshot: &OpportunityProjectSnapshot) -> Vec<OpportunityCandidate> {
    let mut candidates = Vec::new();

    for dept_input in &snapshot.departments {
        candidates.extend(analyze_department(dept_input));
    }

    candidates.extend(build_cross_department_epics(snapshot, &candidates));

    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for candidate in candidates {
        if candidate.confidence_score < 0.55 {
            continue;
        }
        if seen.insert(candidate.fingerprint.clone()) {
            deduped.push(candidate);
        }
    }

    deduped
}

pub fn candidate_to_proposal(
    candidate: &OpportunityCandidate,
    source_agent_id: &str,
    cli_result: Option<&CliEnrichmentResult>,
) -> Proposal {
    let title = cli_result
        .map(|result| result.title.clone())
        .unwrap_or_else(|| candidate.title.clone());
    let description = cli_result
        .map(|result| result.description.clone())
        .unwrap_or_else(|| candidate.description.clone());
    let reason = cli_result
        .map(|result| result.reason.clone())
        .unwrap_or_else(|| candidate.reason.clone());
    let proposal_kind = cli_result
        .map(|result| result.proposal_kind.clone())
        .unwrap_or_else(|| candidate.proposal_kind.clone());
    let estimated_effort = cli_result
        .map(|result| result.estimated_effort.clone())
        .unwrap_or_else(|| candidate.estimated_effort.clone());
    let execution_plan_summary = cli_result
        .and_then(|result| result.execution_plan_summary.clone())
        .or_else(|| candidate.execution_plan_summary.clone());
    let suggested_task_count = cli_result
        .map(|result| {
            if result.suggested_tasks.is_empty() {
                candidate.suggested_task_count
            } else {
                result.suggested_tasks.len() as u32
            }
        })
        .unwrap_or(candidate.suggested_task_count);

    let confidence_score = cli_result
        .and_then(|result| result.confidence_adjustment)
        .map(|delta| (candidate.confidence_score + delta).clamp(0.0, 1.0))
        .unwrap_or(candidate.confidence_score);

    let requires_user_review = candidate.requires_user_review
        || cli_result.is_some_and(|result| result.needs_human_attention);

    let mut proposal = Proposal {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: candidate.project_id.clone(),
        source_department_id: candidate.source_department_id.clone(),
        source_agent_id: source_agent_id.to_string(),
        target_department_ids: candidate.target_department_ids.clone(),
        title,
        description,
        reason,
        estimated_impact: candidate.estimated_impact.clone(),
        proposal_kind,
        category: candidate.category.clone(),
        origin: candidate.origin.clone(),
        confidence_score,
        risk_score: candidate.risk_score,
        estimated_effort,
        source_signals: candidate.source_signals.clone(),
        execution_plan_summary,
        suggested_task_count,
        requires_user_review,
        cli_enriched: cli_result.is_some(),
        fingerprint: candidate.fingerprint.clone(),
        status: ProposalStatus::Pending,
        user_comment: None,
        created_at: Utc::now(),
        reviewed_at: None,
    };
    proposal.risk_score = calculate_risk_score(&proposal);
    proposal
}

pub fn collect_signal_feed(candidates: &[OpportunityCandidate]) -> Vec<OpportunitySignal> {
    let mut seen = HashSet::new();
    let mut signals = Vec::new();

    for signal in candidates
        .iter()
        .flat_map(|candidate| candidate.source_signals.iter())
    {
        let key = format!(
            "{}:{}:{}",
            signal.signal_type,
            signal.summary,
            signal.related_department_id.as_deref().unwrap_or_default()
        );
        if seen.insert(key) {
            signals.push(signal.clone());
        }
    }

    signals
        .sort_by(|left, right| severity_rank(&right.severity).cmp(&severity_rank(&left.severity)));
    signals
}

pub fn is_duplicate_candidate(candidate: &OpportunityCandidate, existing: &[Proposal]) -> bool {
    existing.iter().any(|proposal| {
        let is_active = matches!(
            proposal.status,
            ProposalStatus::Pending | ProposalStatus::Approved | ProposalStatus::InProgress
        );
        if !is_active {
            return false;
        }

        if !proposal.fingerprint.is_empty() && !candidate.fingerprint.is_empty() {
            proposal.fingerprint == candidate.fingerprint
        } else {
            proposal.title.eq_ignore_ascii_case(&candidate.title)
        }
    })
}

pub fn should_enrich_with_cli(candidate: &OpportunityCandidate) -> bool {
    candidate.proposal_kind == ProposalKind::Epic
        || candidate.source_signals.len() >= 2
        || (0.55..=0.85).contains(&candidate.confidence_score)
}

pub fn build_cli_enrichment_prompt(candidate: &OpportunityCandidate) -> (String, String) {
    let system_prompt = [
        "You are a development opportunity analysis assistant.",
        "You must not modify files or assume missing facts.",
        "Summarize the candidate as an actionable proposal and return JSON only.",
    ]
    .join(" ");

    let signals = candidate
        .source_signals
        .iter()
        .map(|signal| format!("- [{}] {}", signal.signal_type, signal.summary))
        .collect::<Vec<_>>()
        .join("\n");

    let prompt = format!(
        "Candidate title: {title}\n\
         Category: {category:?}\n\
         Kind: {kind:?}\n\
         Impact: {impact:?}\n\
         Confidence: {confidence:.2}\n\
         Risk: {risk:.2}\n\
         Description: {description}\n\
         Reason: {reason}\n\
         Signals:\n{signals}\n\n\
         Return JSON with keys:\n\
         title, description, reason, proposal_kind, estimated_effort, execution_plan_summary, suggested_tasks, impact_rationale, confidence_adjustment, needs_human_attention",
        title = candidate.title,
        category = candidate.category,
        kind = candidate.proposal_kind,
        impact = candidate.estimated_impact,
        confidence = candidate.confidence_score,
        risk = candidate.risk_score,
        description = candidate.description,
        reason = candidate.reason,
        signals = signals,
    );

    (system_prompt, prompt)
}

pub fn parse_cli_enrichment_response(raw: &str) -> Option<CliEnrichmentResult> {
    let json = extract_json_object(raw)?;
    serde_json::from_str(&json).ok()
}

// ---------------------------------------------------------------------------
// Rule engine
// ---------------------------------------------------------------------------

fn analyze_department(input: &DepartmentOpportunityInput) -> Vec<OpportunityCandidate> {
    let dept = &input.department;
    let tasks = &input.tasks;
    let total_tasks = tasks.len();
    let failed_tasks = tasks
        .iter()
        .filter(|task| task.status == TaskStatus::Failed)
        .count();
    let blocked_tasks = tasks
        .iter()
        .filter(|task| task.status == TaskStatus::Blocked)
        .count();
    let retry_heavy_tasks = tasks.iter().filter(|task| task.retry_count >= 2).count();

    let now = Utc::now();
    let stale_tasks = tasks
        .iter()
        .filter(|task| {
            task.status == TaskStatus::Queued && (now - task.created_at).num_hours() >= 1
        })
        .count();
    let task_like_candidates = tasks
        .iter()
        .filter(|task| {
            task.category
                .as_deref()
                .is_some_and(|category| category.eq_ignore_ascii_case("test"))
                || task.title.to_ascii_lowercase().contains("test")
        })
        .count();

    let pending_contexts = input.pending_contexts.len();
    let workload_pressure = if input.active_agents == 0 {
        total_tasks as f64
    } else {
        total_tasks as f64 / input.active_agents as f64
    };
    let actionable_insights = input
        .learning_insights
        .iter()
        .filter(|insight| !matches!(insight.insight_type, InsightType::SuccessPattern))
        .take(3)
        .cloned()
        .collect::<Vec<_>>();

    let mut candidates = Vec::new();

    if total_tasks >= 4 && failed_tasks >= 2 {
        let failure_rate = failed_tasks as f64 / total_tasks as f64;
        if failure_rate >= 0.30 {
            let signals = vec![
                make_signal(
                    "failure_rate",
                    Impact::High,
                    ProposalOrigin::RuntimeMonitoring,
                    ProposalCategory::Reliability,
                    format!(
                        "{} has a {:.0}% task failure rate ({} failed out of {}).",
                        dept.name,
                        failure_rate * 100.0,
                        failed_tasks,
                        total_tasks
                    ),
                    Some(failure_rate * 100.0),
                    Some(30.0),
                    Some(dept.id.clone()),
                ),
                make_signal(
                    "retry_pressure",
                    Impact::Medium,
                    ProposalOrigin::RuntimeMonitoring,
                    ProposalCategory::Reliability,
                    format!(
                        "{} task(s) already needed multiple retries.",
                        retry_heavy_tasks
                    ),
                    Some(retry_heavy_tasks as f64),
                    Some(1.0),
                    Some(dept.id.clone()),
                ),
            ];
            candidates.push(build_candidate(
                input,
                "Stabilize delivery flow",
                format!(
                    "{} is accumulating execution failures and repeated retries. Create a focused reliability hardening task before more work piles up.",
                    dept.name
                ),
                "Runtime monitoring detected a sustained failure rate and retry pressure.",
                Impact::High,
                ProposalCategory::Reliability,
                ProposalOrigin::RuntimeMonitoring,
                0.88,
                EstimatedEffort::Medium,
                signals,
                Some("Review the recent failed tasks, isolate the common blocker, fix the failure path, and add a guardrail test.".to_string()),
                2,
            ));
        }
    }

    if stale_tasks > 0 {
        let signals = vec![make_signal(
            "stale_queue",
            Impact::Medium,
            ProposalOrigin::RuntimeMonitoring,
            ProposalCategory::OpsOptimization,
            format!(
                "{} queued task(s) in {} have been waiting for over one hour.",
                stale_tasks, dept.name
            ),
            Some(stale_tasks as f64),
            Some(1.0),
            Some(dept.id.clone()),
        )];
        candidates.push(build_candidate(
            input,
            "Clear stale queued work",
            format!(
                "{} has queued work aging without execution. Re-prioritize or unblock those tasks before they become coordination debt.",
                dept.name
            ),
            "Queue monitoring found stale tasks that should either run or be explicitly deferred.",
            Impact::Medium,
            ProposalCategory::OpsOptimization,
            ProposalOrigin::RuntimeMonitoring,
            0.81,
            EstimatedEffort::Small,
            signals,
            Some("Inspect the waiting tasks, assign an execution owner, and close or unblock anything that should not remain queued.".to_string()),
            1,
        ));
    }

    if blocked_tasks > 0 {
        let signals = vec![make_signal(
            "blocked_tasks",
            Impact::High,
            ProposalOrigin::RuntimeMonitoring,
            ProposalCategory::CrossDeptFollowUp,
            format!(
                "{} blocked task(s) are waiting in {}.",
                blocked_tasks, dept.name
            ),
            Some(blocked_tasks as f64),
            Some(1.0),
            Some(dept.id.clone()),
        )];
        candidates.push(build_candidate(
            input,
            "Resolve blocked execution path",
            format!(
                "{} has blocked tasks that need a concrete dependency resolution plan.",
                dept.name
            ),
            "Blocked tasks are a strong signal that the current execution path needs intervention.",
            Impact::High,
            if pending_contexts > 0 {
                ProposalCategory::CrossDeptFollowUp
            } else {
                ProposalCategory::Reliability
            },
            ProposalOrigin::RuntimeMonitoring,
            0.84,
            EstimatedEffort::Medium,
            signals,
            Some("Identify the blocking dependency, create follow-up tasks for the owning department, and resume the blocked work.".to_string()),
            2,
        ));
    }

    if retry_heavy_tasks > 0 {
        let signals = vec![make_signal(
            "retry_hotspot",
            Impact::Medium,
            ProposalOrigin::TaskFailure,
            ProposalCategory::Bugfix,
            format!(
                "{} retry-heavy task(s) suggest a recurring bug or unclear execution path.",
                retry_heavy_tasks
            ),
            Some(retry_heavy_tasks as f64),
            Some(1.0),
            Some(dept.id.clone()),
        )];
        candidates.push(build_candidate(
            input,
            "Fix recurring retry hotspot",
            format!(
                "{} is revisiting the same work repeatedly. A targeted bugfix or execution-path cleanup is cheaper than more retries.",
                dept.name
            ),
            "Recent task history shows repeated retries against the same department scope.",
            Impact::Medium,
            ProposalCategory::Bugfix,
            ProposalOrigin::TaskFailure,
            0.79,
            EstimatedEffort::Small,
            signals,
            Some("Reproduce the failing path, document the root cause, implement the fix, and confirm the task can complete without retries.".to_string()),
            1,
        ));
    }

    if pending_contexts > 0 {
        let signals = input
            .pending_contexts
            .iter()
            .take(3)
            .map(|context| {
                make_signal(
                    "pending_shared_context",
                    context_to_signal_severity(&context.context_type),
                    ProposalOrigin::SharedContext,
                    ProposalCategory::CrossDeptFollowUp,
                    format!(
                        "{} has not responded to shared context '{}'.",
                        dept.name, context.title
                    ),
                    None,
                    None,
                    Some(dept.id.clone()),
                )
            })
            .collect::<Vec<_>>();

        candidates.push(build_candidate(
            input,
            "Follow up on shared context changes",
            format!(
                "{} has pending upstream changes that likely require local follow-up work.",
                dept.name
            ),
            "Cross-department context updates were received but not yet translated into executable follow-up tasks.",
            Impact::High,
            ProposalCategory::CrossDeptFollowUp,
            ProposalOrigin::SharedContext,
            0.90,
            EstimatedEffort::Medium,
            signals,
            Some("Review the shared context, identify affected files or workflows, then queue the follow-up implementation and verification steps.".to_string()),
            pending_contexts.min(3) as u32,
        ));
    }

    if failed_tasks > 0 && task_like_candidates == 0 {
        let signals = vec![make_signal(
            "missing_test_followup",
            Impact::Medium,
            ProposalOrigin::RuntimeMonitoring,
            ProposalCategory::TestGap,
            format!(
                "{} has failures but no recent test-focused tasks were recorded.",
                dept.name
            ),
            Some(failed_tasks as f64),
            Some(1.0),
            Some(dept.id.clone()),
        )];
        candidates.push(build_candidate(
            input,
            "Add regression coverage for recent failures",
            format!(
                "{} is failing work without corresponding regression coverage. Add a small test task set to stop repeat failures.",
                dept.name
            ),
            "Observed failures were not matched by any recent test-oriented task activity.",
            Impact::Medium,
            ProposalCategory::TestGap,
            ProposalOrigin::RuntimeMonitoring,
            0.72,
            EstimatedEffort::Small,
            signals,
            Some("Pick the most recent failure path, write the smallest reproducible regression test, then validate the related fix.".to_string()),
            1,
        ));
    }

    if workload_pressure >= 3.0 && input.active_agents > 0 {
        let signals = vec![make_signal(
            "workload_pressure",
            Impact::Medium,
            ProposalOrigin::RuntimeMonitoring,
            ProposalCategory::OpsOptimization,
            format!(
                "{} is carrying {:.1} tracked tasks per active agent.",
                dept.name, workload_pressure
            ),
            Some(workload_pressure),
            Some(3.0),
            Some(dept.id.clone()),
        )];
        candidates.push(build_candidate(
            input,
            "Rebalance department workload",
            format!(
                "{} is carrying more work than its active agents can clear smoothly. Rebalance or split the work before throughput drops further.",
                dept.name
            ),
            "Agent workload pressure crossed the operating threshold.",
            Impact::Medium,
            ProposalCategory::OpsOptimization,
            ProposalOrigin::RuntimeMonitoring,
            0.67,
            EstimatedEffort::Medium,
            signals,
            Some("Re-order queued tasks, pause low-value work, and split the highest-risk item into smaller executable tasks.".to_string()),
            2,
        ));
    }

    if let Some(primary_insight) = actionable_insights.first() {
        let category = learning_insight_category(&primary_insight.insight_type);
        let impact = learning_insight_impact(
            &primary_insight.insight_type,
            primary_insight.evidence_count,
        );
        let confidence_score = (0.68
            + (actionable_insights.len().saturating_sub(1) as f64 * 0.06)
            + if primary_insight.evidence_count >= 3 {
                0.06
            } else {
                0.0
            })
        .clamp(0.0, 0.92);
        let signals = actionable_insights
            .iter()
            .map(|insight| {
                make_signal(
                    learning_insight_signal_type(&insight.insight_type),
                    learning_insight_impact(&insight.insight_type, insight.evidence_count),
                    ProposalOrigin::LearningInsight,
                    learning_insight_category(&insight.insight_type),
                    insight.description.clone(),
                    Some(insight.evidence_count as f64),
                    Some(1.0),
                    Some(dept.id.clone()),
                )
            })
            .collect::<Vec<_>>();
        let insight_summary = actionable_insights
            .iter()
            .map(|insight| insight.description.clone())
            .collect::<Vec<_>>()
            .join(" ");

        candidates.push(build_candidate(
            input,
            learning_insight_title(&primary_insight.insight_type),
            format!(
                "{} has recent learning insights that point to concrete follow-up work. {}",
                dept.name, insight_summary
            ),
            "Learning insights extracted from recent episodes indicate a recurring improvement opportunity that should be translated into executable work.",
            impact,
            category,
            ProposalOrigin::LearningInsight,
            confidence_score,
            learning_insight_effort(&primary_insight.insight_type),
            signals,
            Some(learning_insight_plan(&primary_insight.insight_type).to_string()),
            actionable_insights.len().min(3) as u32,
        ));
    }

    candidates.truncate(4);
    candidates
}

fn build_cross_department_epics(
    snapshot: &OpportunityProjectSnapshot,
    candidates: &[OpportunityCandidate],
) -> Vec<OpportunityCandidate> {
    let mut grouped: HashMap<ProposalCategory, Vec<&OpportunityCandidate>> = HashMap::new();

    for candidate in candidates {
        if candidate.proposal_kind == ProposalKind::Epic {
            continue;
        }
        grouped
            .entry(candidate.category.clone())
            .or_default()
            .push(candidate);
    }

    let mut epics = Vec::new();
    for (category, grouped_candidates) in grouped {
        let mut target_departments = grouped_candidates
            .iter()
            .flat_map(|candidate| candidate.target_department_ids.iter().cloned())
            .collect::<Vec<_>>();
        target_departments.sort();
        target_departments.dedup();
        if target_departments.len() < 2 {
            continue;
        }

        let title = format!("Project-wide {} initiative", category_label(&category));
        let description = format!(
            "{} departments are showing the same {} signal. Bundle them into one coordinated improvement epic.",
            target_departments.len(),
            category_label(&category).to_ascii_lowercase()
        );
        let reason =
            "Multiple departments crossed the same improvement threshold at the same time.";

        let mut signals = grouped_candidates
            .iter()
            .flat_map(|candidate| candidate.source_signals.iter().cloned())
            .collect::<Vec<_>>();
        signals.sort_by(|left, right| {
            severity_rank(&right.severity).cmp(&severity_rank(&left.severity))
        });
        signals.truncate(6);

        let confidence_sum: f64 = grouped_candidates
            .iter()
            .map(|candidate| candidate.confidence_score)
            .sum();
        let avg_confidence = confidence_sum / grouped_candidates.len() as f64;
        let impact = grouped_candidates
            .iter()
            .map(|candidate| candidate.estimated_impact.clone())
            .max_by_key(severity_rank)
            .unwrap_or(Impact::Medium);

        let fingerprint = build_fingerprint(
            &snapshot.project_id,
            "epic",
            &category,
            &target_departments,
            &signals,
        );

        epics.push(OpportunityCandidate {
            project_id: snapshot.project_id.clone(),
            source_department_id: "system".to_string(),
            target_department_ids: target_departments.clone(),
            title,
            description,
            reason: reason.to_string(),
            estimated_impact: impact.clone(),
            proposal_kind: ProposalKind::Epic,
            category: category.clone(),
            origin: ProposalOrigin::RuntimeMonitoring,
            confidence_score: (avg_confidence - 0.05).clamp(0.0, 1.0),
            risk_score: grouped_candidates
                .iter()
                .map(|candidate| candidate.risk_score)
                .fold(0.0, f64::max)
                .max(match impact {
                    Impact::Critical => 0.95,
                    Impact::High => 0.78,
                    Impact::Medium => 0.58,
                    Impact::Low => 0.35,
                }),
            estimated_effort: EstimatedEffort::Large,
            source_signals: signals,
            execution_plan_summary: Some(
                grouped_candidates
                    .iter()
                    .map(|candidate| {
                        format!("{}: {}", candidate.source_department_id, candidate.title)
                    })
                    .collect::<Vec<_>>()
                    .join(" | "),
            ),
            suggested_task_count: grouped_candidates.len() as u32,
            requires_user_review: true,
            fingerprint,
        });
    }

    epics.sort_by(|left, right| {
        severity_rank(&right.estimated_impact).cmp(&severity_rank(&left.estimated_impact))
    });
    epics.truncate(2);
    epics
}

fn build_candidate(
    input: &DepartmentOpportunityInput,
    title_suffix: &str,
    description: String,
    reason: &str,
    estimated_impact: Impact,
    category: ProposalCategory,
    origin: ProposalOrigin,
    confidence_score: f64,
    estimated_effort: EstimatedEffort,
    source_signals: Vec<OpportunitySignal>,
    execution_plan_summary: Option<String>,
    suggested_task_count: u32,
) -> OpportunityCandidate {
    let title = format!("{}: {}", input.department.name, title_suffix);
    let fingerprint = build_fingerprint(
        &input.department.project_id,
        "task",
        &category,
        std::slice::from_ref(&input.department.id),
        &source_signals,
    );

    let mut proposal = Proposal {
        id: "candidate".to_string(),
        project_id: input.department.project_id.clone(),
        source_department_id: input.department.id.clone(),
        source_agent_id: "system".to_string(),
        target_department_ids: vec![input.department.id.clone()],
        title: title.clone(),
        description: description.clone(),
        reason: reason.to_string(),
        estimated_impact: estimated_impact.clone(),
        proposal_kind: ProposalKind::Task,
        category: category.clone(),
        origin: origin.clone(),
        confidence_score,
        risk_score: 0.0,
        estimated_effort: estimated_effort.clone(),
        source_signals: source_signals.clone(),
        execution_plan_summary: execution_plan_summary.clone(),
        suggested_task_count,
        requires_user_review: estimated_impact == Impact::High
            || estimated_impact == Impact::Critical,
        cli_enriched: false,
        fingerprint: fingerprint.clone(),
        status: ProposalStatus::Pending,
        user_comment: None,
        created_at: Utc::now(),
        reviewed_at: None,
    };
    proposal.risk_score = calculate_risk_score(&proposal);

    OpportunityCandidate {
        project_id: input.department.project_id.clone(),
        source_department_id: input.department.id.clone(),
        target_department_ids: vec![input.department.id.clone()],
        title,
        description,
        reason: reason.to_string(),
        estimated_impact,
        proposal_kind: ProposalKind::Task,
        category,
        origin,
        confidence_score,
        risk_score: proposal.risk_score,
        estimated_effort,
        source_signals,
        execution_plan_summary,
        suggested_task_count,
        requires_user_review: proposal.requires_user_review,
        fingerprint,
    }
}

fn make_signal(
    signal_type: &str,
    severity: Impact,
    origin: ProposalOrigin,
    suggested_category: ProposalCategory,
    summary: String,
    metric_value: Option<f64>,
    threshold: Option<f64>,
    related_department_id: Option<String>,
) -> OpportunitySignal {
    OpportunitySignal {
        signal_type: signal_type.to_string(),
        severity,
        summary,
        origin,
        suggested_category,
        metric_value,
        threshold,
        related_department_id,
        related_task_id: None,
        related_proposal_id: None,
    }
}

fn context_to_signal_severity(context_type: &ContextType) -> Impact {
    match context_type {
        ContextType::ApiChange | ContextType::SchemaChange | ContextType::BusinessRule => {
            Impact::High
        }
        ContextType::DependencyUpdate | ContextType::DesignChange => Impact::Medium,
        ContextType::Announcement | ContextType::Custom(_) => Impact::Low,
    }
}

fn learning_insight_signal_type(insight_type: &InsightType) -> &'static str {
    match insight_type {
        InsightType::FailurePattern => "learning_failure_pattern",
        InsightType::SuccessPattern => "learning_success_pattern",
        InsightType::FileHotspot => "learning_file_hotspot",
        InsightType::DurationAnomaly => "learning_duration_anomaly",
        InsightType::CrossDepartmentCorrelation => "learning_cross_department",
    }
}

fn learning_insight_title(insight_type: &InsightType) -> &'static str {
    match insight_type {
        InsightType::FailurePattern => "Address repeated failure pattern",
        InsightType::SuccessPattern => "Scale successful execution pattern",
        InsightType::FileHotspot => "Refactor recurring hotspot",
        InsightType::DurationAnomaly => "Reduce long-running execution path",
        InsightType::CrossDepartmentCorrelation => "Resolve cross-department bottleneck",
    }
}

fn learning_insight_plan(insight_type: &InsightType) -> &'static str {
    match insight_type {
        InsightType::FailurePattern => {
            "Review the repeated failure pattern, isolate the root cause, implement the fix, and add a regression guardrail."
        }
        InsightType::SuccessPattern => {
            "Capture the working pattern as a reusable template so the team can apply it consistently."
        }
        InsightType::FileHotspot => {
            "Inspect the hotspot file or module, reduce the change surface, and add focused safety checks around it."
        }
        InsightType::DurationAnomaly => {
            "Profile the long-running path, remove the main bottleneck, and confirm the task duration drops to an acceptable range."
        }
        InsightType::CrossDepartmentCorrelation => {
            "Convert the cross-department dependency into explicit follow-up tasks and coordinate ownership before more work blocks."
        }
    }
}

fn learning_insight_category(insight_type: &InsightType) -> ProposalCategory {
    match insight_type {
        InsightType::FailurePattern => ProposalCategory::Reliability,
        InsightType::SuccessPattern => ProposalCategory::OpsOptimization,
        InsightType::FileHotspot => ProposalCategory::Refactor,
        InsightType::DurationAnomaly => ProposalCategory::Performance,
        InsightType::CrossDepartmentCorrelation => ProposalCategory::CrossDeptFollowUp,
    }
}

fn learning_insight_effort(insight_type: &InsightType) -> EstimatedEffort {
    match insight_type {
        InsightType::FailurePattern => EstimatedEffort::Medium,
        InsightType::SuccessPattern => EstimatedEffort::Small,
        InsightType::FileHotspot => EstimatedEffort::Medium,
        InsightType::DurationAnomaly => EstimatedEffort::Medium,
        InsightType::CrossDepartmentCorrelation => EstimatedEffort::Large,
    }
}

fn learning_insight_impact(insight_type: &InsightType, evidence_count: u32) -> Impact {
    match insight_type {
        InsightType::FailurePattern => {
            if evidence_count >= 3 {
                Impact::High
            } else {
                Impact::Medium
            }
        }
        InsightType::SuccessPattern => Impact::Low,
        InsightType::FileHotspot => Impact::Medium,
        InsightType::DurationAnomaly => Impact::Medium,
        InsightType::CrossDepartmentCorrelation => {
            if evidence_count >= 2 {
                Impact::High
            } else {
                Impact::Medium
            }
        }
    }
}

fn build_fingerprint(
    project_id: &str,
    kind: &str,
    category: &ProposalCategory,
    departments: &[String],
    signals: &[OpportunitySignal],
) -> String {
    let mut signal_types = signals
        .iter()
        .map(|signal| signal.signal_type.clone())
        .collect::<Vec<_>>();
    signal_types.sort();

    let category_label = format!("{category:?}").to_ascii_lowercase();
    format!(
        "{}:{}:{}:{}:{}",
        project_id,
        kind,
        category_label,
        departments.join(","),
        signal_types.join(",")
    )
}

fn category_label(category: &ProposalCategory) -> &'static str {
    match category {
        ProposalCategory::General => "General improvement",
        ProposalCategory::Bugfix => "Bugfix",
        ProposalCategory::TestGap => "Test coverage",
        ProposalCategory::Refactor => "Refactor",
        ProposalCategory::Docs => "Documentation",
        ProposalCategory::Dependency => "Dependency upgrade",
        ProposalCategory::Performance => "Performance",
        ProposalCategory::Reliability => "Reliability",
        ProposalCategory::CrossDeptFollowUp => "Cross-department follow-up",
        ProposalCategory::ProductImprovement => "Product improvement",
        ProposalCategory::OpsOptimization => "Operations optimization",
    }
}

fn severity_rank(impact: &Impact) -> usize {
    match impact {
        Impact::Critical => 4,
        Impact::High => 3,
        Impact::Medium => 2,
        Impact::Low => 1,
    }
}

fn extract_json_object(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    let start = bytes.iter().position(|byte| *byte == b'{')?;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;

    for (idx, byte) in bytes.iter().enumerate().skip(start) {
        if escape {
            escape = false;
            continue;
        }
        match byte {
            b'\\' if in_string => {
                escape = true;
            }
            b'"' => {
                in_string = !in_string;
            }
            b'{' if !in_string => {
                depth += 1;
            }
            b'}' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(trimmed[start..=idx].to_string());
                }
            }
            _ => {}
        }
    }

    None
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::entities::{DepartmentCategory, DepartmentSettings};
    use crate::domain::project::shared_context::ContextType;
    use crate::domain::project::task::{TaskPriority, TaskStatus};
    use chrono::Duration;
    use std::path::PathBuf;

    fn sample_department(id: &str, name: &str) -> Department {
        Department {
            id: id.to_string(),
            project_id: "proj-1".to_string(),
            name: name.to_string(),
            description: None,
            category: DepartmentCategory::Backend,
            workdir: PathBuf::from("/tmp"),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: DepartmentSettings::default(),
        }
    }

    fn sample_task(status: TaskStatus, created_hours_ago: i64, retry_count: u32) -> Task {
        Task {
            id: format!("task-{created_hours_ago}-{retry_count}"),
            project_id: "proj-1".to_string(),
            department_id: "dept-1".to_string(),
            proposal_id: None,
            assigned_agent_id: "agent-1".to_string(),
            title: "Investigate issue".to_string(),
            description: "Fix runtime issue".to_string(),
            status,
            priority: TaskPriority::Normal,
            result: None,
            created_at: Utc::now() - Duration::hours(created_hours_ago),
            started_at: None,
            completed_at: None,
            retry_count,
            max_retries: 3,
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

    #[test]
    fn detects_failure_rate_opportunity() {
        let snapshot = OpportunityProjectSnapshot {
            project_id: "proj-1".to_string(),
            departments: vec![DepartmentOpportunityInput {
                department: sample_department("dept-1", "Backend"),
                tasks: vec![
                    sample_task(TaskStatus::Failed, 1, 2),
                    sample_task(TaskStatus::Failed, 1, 1),
                    sample_task(TaskStatus::Completed, 1, 0),
                    sample_task(TaskStatus::Completed, 1, 0),
                ],
                pending_contexts: vec![],
                learning_insights: vec![],
                active_agents: 1,
            }],
            existing_proposals: vec![],
        };

        let candidates = detect_opportunities(&snapshot);
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.category == ProposalCategory::Reliability)
        );
    }

    #[test]
    fn builds_epic_when_multiple_departments_share_category() {
        let snapshot = OpportunityProjectSnapshot {
            project_id: "proj-1".to_string(),
            departments: vec![
                DepartmentOpportunityInput {
                    department: sample_department("dept-1", "Backend"),
                    tasks: vec![
                        sample_task(TaskStatus::Failed, 1, 2),
                        sample_task(TaskStatus::Failed, 1, 2),
                        sample_task(TaskStatus::Completed, 1, 0),
                        sample_task(TaskStatus::Completed, 1, 0),
                    ],
                    pending_contexts: vec![],
                    learning_insights: vec![],
                    active_agents: 1,
                },
                DepartmentOpportunityInput {
                    department: sample_department("dept-2", "Frontend"),
                    tasks: vec![
                        sample_task(TaskStatus::Failed, 1, 1),
                        sample_task(TaskStatus::Failed, 1, 1),
                        sample_task(TaskStatus::Completed, 1, 0),
                        sample_task(TaskStatus::Completed, 1, 0),
                    ],
                    pending_contexts: vec![],
                    learning_insights: vec![],
                    active_agents: 1,
                },
            ],
            existing_proposals: vec![],
        };

        let candidates = detect_opportunities(&snapshot);
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.proposal_kind == ProposalKind::Epic)
        );
    }

    #[test]
    fn cli_prompt_parses_json_response() {
        let parsed = parse_cli_enrichment_response(
            r#"analysis
            {"title":"Improvement","description":"Desc","reason":"Reason","proposal_kind":"task","estimated_effort":"small","execution_plan_summary":"Plan","suggested_tasks":["one"],"impact_rationale":"Because","confidence_adjustment":0.1,"needs_human_attention":false}"#,
        );

        assert!(parsed.is_some());
        let result = parsed.expect("parsed");
        assert_eq!(result.title, "Improvement");
        assert_eq!(result.proposal_kind, ProposalKind::Task);
    }

    #[test]
    fn duplicate_detection_prefers_fingerprint() {
        let existing = vec![Proposal {
            id: "p1".to_string(),
            project_id: "proj-1".to_string(),
            source_department_id: "dept-1".to_string(),
            source_agent_id: "agent-1".to_string(),
            target_department_ids: vec!["dept-1".to_string()],
            title: "Backend: Clear stale queued work".to_string(),
            description: "Desc".to_string(),
            reason: "Reason".to_string(),
            estimated_impact: Impact::Medium,
            proposal_kind: ProposalKind::Task,
            category: ProposalCategory::OpsOptimization,
            origin: ProposalOrigin::RuntimeMonitoring,
            confidence_score: 0.8,
            risk_score: 0.4,
            estimated_effort: EstimatedEffort::Small,
            source_signals: vec![],
            execution_plan_summary: None,
            suggested_task_count: 1,
            requires_user_review: false,
            cli_enriched: false,
            fingerprint: "proj-1:task:opsoptimization:dept-1:stale_queue".to_string(),
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        }];

        let candidate = OpportunityCandidate {
            project_id: "proj-1".to_string(),
            source_department_id: "dept-1".to_string(),
            target_department_ids: vec!["dept-1".to_string()],
            title: "Anything".to_string(),
            description: "Desc".to_string(),
            reason: "Reason".to_string(),
            estimated_impact: Impact::Medium,
            proposal_kind: ProposalKind::Task,
            category: ProposalCategory::OpsOptimization,
            origin: ProposalOrigin::RuntimeMonitoring,
            confidence_score: 0.7,
            risk_score: 0.4,
            estimated_effort: EstimatedEffort::Small,
            source_signals: vec![],
            execution_plan_summary: None,
            suggested_task_count: 1,
            requires_user_review: false,
            fingerprint: "proj-1:task:opsoptimization:dept-1:stale_queue".to_string(),
        };

        assert!(is_duplicate_candidate(&candidate, &existing));
    }

    #[test]
    fn shared_context_creates_follow_up_candidate() {
        let snapshot = OpportunityProjectSnapshot {
            project_id: "proj-1".to_string(),
            departments: vec![DepartmentOpportunityInput {
                department: sample_department("dept-1", "Backend"),
                tasks: vec![],
                pending_contexts: vec![SharedContext {
                    id: "ctx-1".to_string(),
                    project_id: "proj-1".to_string(),
                    source_department_id: "dept-2".to_string(),
                    context_type: ContextType::ApiChange,
                    title: "API v2 fields".to_string(),
                    content: "Frontend contracts changed".to_string(),
                    relevant_files: vec![],
                    created_at: Utc::now(),
                    consumed_by: vec![],
                }],
                learning_insights: vec![],
                active_agents: 1,
            }],
            existing_proposals: vec![],
        };

        let candidates = detect_opportunities(&snapshot);
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.origin == ProposalOrigin::SharedContext)
        );
    }

    #[test]
    fn learning_insight_creates_candidate() {
        let snapshot = OpportunityProjectSnapshot {
            project_id: "proj-1".to_string(),
            departments: vec![DepartmentOpportunityInput {
                department: sample_department("dept-1", "Backend"),
                tasks: vec![],
                pending_contexts: vec![],
                learning_insights: vec![LearningInsight {
                    id: "insight-1".to_string(),
                    project_id: "proj-1".to_string(),
                    department_id: "dept-1".to_string(),
                    insight_type: InsightType::FailurePattern,
                    description: "Backend keeps failing in the same API validation path."
                        .to_string(),
                    evidence_count: 3,
                    created_at: Utc::now(),
                }],
                active_agents: 1,
            }],
            existing_proposals: vec![],
        };

        let candidates = detect_opportunities(&snapshot);
        assert!(
            candidates
                .iter()
                .any(|candidate| candidate.origin == ProposalOrigin::LearningInsight)
        );
    }
}
