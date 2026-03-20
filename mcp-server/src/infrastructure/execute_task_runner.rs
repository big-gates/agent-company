// This module contains the extracted execute_next_task logic and its supporting
// helper methods. They are implemented on ProjectService via an extension-style
// approach: a free-standing function that receives `&ProjectService`.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::Utc;
use uuid::Uuid;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, project_store::ProjectStore,
    proposal_store::ProposalStore, shared_context_store::SharedContextStore, task_store::TaskStore,
};
use crate::application::ports::tool_provider_registry::ToolProviderRegistry;
use crate::application::usecases::comms::{archiver, guide, router, scanner};
use crate::application::usecases::cross_department::{
    event_bus::{ProjectEvent, ProjectEventBus},
    impact_detector,
};
use crate::application::usecases::external_intake::discord_connector::DiscordConnector;
use crate::application::usecases::external_intake::slack_connector::SlackConnector;
use crate::application::usecases::task_execution::scheduler::TaskScheduler;
use crate::application::usecases::task_execution::{
    ab_experiment, difficulty_scorer,
    executor::{ExecutionOutcome, TaskExecutor},
    prompt_builder,
    shadow_executor::{self, ShadowExecutor},
};
use crate::domain::project::entities::*;
use crate::domain::project::proposal::*;
use crate::domain::project::shared_context::*;
use crate::domain::project::task::*;
use crate::infrastructure::cost_tracker::{CostRecord, CostTracker};
use crate::infrastructure::health_checker::HealthChecker;
use crate::infrastructure::http_provider::{self, HttpProvider};
use crate::infrastructure::learning_service::LearningService;
use crate::infrastructure::provider_factory;

use std::path::PathBuf;
use tokio::sync::{Mutex, Notify, broadcast};

// ---------------------------------------------------------------------------
// Dependency context — holds references to all shared state needed by the
// execute_next_task pipeline.
// ---------------------------------------------------------------------------

pub(crate) struct ExecCtx<'a> {
    pub base_dir: &'a PathBuf,
    pub scheduler: &'a TaskScheduler,
    pub learning: &'a LearningService,
    pub cost_tracker: &'a CostTracker,
    pub ws_tx: &'a broadcast::Sender<String>,
    pub health_checker: &'a Arc<HealthChecker>,
    pub tool_registry: &'a Arc<ToolProviderRegistry>,
    pub cancel_signals: &'a Arc<Mutex<HashMap<String, Arc<Notify>>>>,
    pub event_bus: &'a ProjectEventBus,
}

// Store helpers
fn project_store(ctx: &ExecCtx<'_>) -> ProjectStore {
    ProjectStore::new(ctx.base_dir.clone())
}
fn department_store(ctx: &ExecCtx<'_>) -> DepartmentStore {
    DepartmentStore::new(ctx.base_dir.clone())
}
fn agent_store(ctx: &ExecCtx<'_>) -> AgentStore {
    AgentStore::new(ctx.base_dir.clone())
}
fn task_store_new(ctx: &ExecCtx<'_>) -> TaskStore {
    TaskStore::new(ctx.base_dir.clone())
}
fn context_store(ctx: &ExecCtx<'_>) -> SharedContextStore {
    SharedContextStore::new(ctx.base_dir.clone())
}
fn proposal_store(ctx: &ExecCtx<'_>) -> ProposalStore {
    ProposalStore::new(ctx.base_dir.clone())
}

// ---------------------------------------------------------------------------
// execute_next_task
// ---------------------------------------------------------------------------

pub(crate) async fn execute_next_task(
    ctx: &ExecCtx<'_>,
    project_id: &str,
    dept_id: &str,
) -> Result<Option<TaskResult>> {
    // 1. Dequeue
    let task_id = match ctx.scheduler.dequeue(dept_id).await {
        Some(id) => id,
        None => return Ok(None),
    };

    let ts = task_store_new(ctx);
    let mut task = match ts.get_task(project_id, dept_id, &task_id).await? {
        Some(t) => t,
        None => {
            tracing::warn!(task_id = %task_id, "dequeued task not found in store");
            return Ok(None);
        }
    };

    // 2. Find best available agent (D-12: smart selection with profiles + load balancing)
    let agents = agent_store(ctx)
        .list_agents(project_id, dept_id)
        .await
        .unwrap_or_default();
    let profiles = ctx.learning.get_agent_profiles(project_id, dept_id).await;
    let agent_id = match ctx
        .scheduler
        .select_best_agent(&agents, &profiles, task.category.as_deref())
        .await
    {
        Some(id) => id,
        None => {
            // Re-enqueue the task since no agent is available
            ctx.scheduler
                .enqueue(dept_id, &task_id, task.priority.clone(), task.created_at)
                .await;
            tracing::warn!(dept_id = %dept_id, "no available agent, task re-enqueued");
            return Ok(None);
        }
    };
    let agent = agents
        .iter()
        .find(|a| a.id == agent_id)
        .with_context(|| format!("agent {agent_id} disappeared from list"))?;

    // 3. Load department
    let dept = department_store(ctx)
        .get_department(project_id, dept_id)
        .await?
        .with_context(|| format!("department not found: {dept_id}"))?;

    // 4. Load pending shared contexts for this project
    let pending_contexts = context_store(ctx)
        .list_contexts(project_id)
        .await
        .unwrap_or_default();

    // 5. Mark running
    task.status = TaskStatus::Running;
    task.started_at = Some(Utc::now());
    ts.save_task(&task).await?;
    ctx.scheduler.mark_running(&agent_id, &task_id).await;

    // Broadcast task:started event
    let ws_started = serde_json::json!({
        "type": "task:started",
        "projectId": project_id,
        "departmentId": dept_id,
        "taskId": task.id,
        "agentId": agent_id,
        "title": task.title,
    });
    let _ = ctx.ws_tx.send(ws_started.to_string());

    // Record timeline: TaskStarted
    let _ = crate::infrastructure::timeline_recorder::record_event(
        ctx.base_dir,
        project_id,
        dept_id,
        &task_id,
        &crate::infrastructure::timeline_recorder::TimelineEvent {
            event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskStarted,
            timestamp: Utc::now(),
            detail: format!("Agent {} started execution", agent_id),
            metadata: Some(serde_json::json!({"agent_id": agent_id})),
        },
    )
    .await;

    // 6. Load project name and autonomy level for prompts
    let project = project_store(ctx).get_project(project_id).await?;
    let project_name = project
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| project_id.to_string());
    let autonomy_level = project
        .as_ref()
        .map(|p| p.settings.autonomy_level)
        .unwrap_or(0);

    // 6b. Load agent memory for learned context
    let agent_memory = ctx
        .learning
        .get_agent_memory(project_id, dept_id, &agent_id)
        .await
        .ok()
        .flatten();

    // 6c. Load project-level insights with relevance filtering
    let all_insights = ctx
        .learning
        .list_insights(project_id)
        .await
        .unwrap_or_default();
    // Extract task keywords for relevance scoring
    let task_keywords: Vec<String> = format!("{} {}", task.title, task.description)
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .filter(|w| w.len() >= 3)
        .collect();
    // Score and sort: own-dept first, then by keyword relevance
    let mut scored: Vec<_> = all_insights
        .into_iter()
        .map(|i| {
            let is_own_dept = i.department_id == dept_id;
            let desc_lower = i.description.to_lowercase();
            let relevance: u32 = task_keywords
                .iter()
                .filter(|kw| desc_lower.contains(kw.as_str()))
                .count() as u32;
            (i, is_own_dept, relevance)
        })
        .collect();
    scored.sort_by(|a, b| {
        b.1.cmp(&a.1) // own-dept first
            .then(b.2.cmp(&a.2)) // then by relevance
    });
    let dept_insights: Vec<_> = scored.into_iter().take(5).map(|(i, _, _)| i).collect();

    // 6d. Check if this is a continuation (has interactions with response)
    let is_continuation = task
        .interactions
        .last()
        .is_some_and(|i| i.response.is_some());

    let task_prompt_override = if is_continuation {
        let last_response = task
            .interactions
            .last()
            .and_then(|i| i.response.as_deref())
            .unwrap_or("");
        Some(prompt_builder::build_continuation_prompt(
            &task,
            last_response,
        ))
    } else {
        None
    };

    // F-1: Look up domain-specific tool provider
    let tool_provider = ctx
        .tool_registry
        .get(&dept.settings.domain_config.domain_type)
        .cloned();
    if let Some(ref tp) = tool_provider {
        tracing::info!(
            domain = %dept.settings.domain_config.domain_type,
            tools = ?tp.available_tools(),
            "domain tool provider resolved for task"
        );
    }

    // 7. Execute
    let exec_start = std::time::Instant::now();
    let executor = TaskExecutor::new(project_name.clone(), ctx.base_dir.clone());

    // Resolve model override and routing rule from project settings (with dept override)
    let routing_rule = project.as_ref().and_then(|p| {
        let cat = task.category.as_deref().unwrap_or("default");
        crate::application::usecases::task_execution::routing_optimizer::resolve_routing_rule(
            &p.settings.model_routing,
            &dept.settings.model_routing,
            cat,
        )
    });
    let model_override = project.as_ref().and_then(|p| {
        prompt_builder::resolve_model_for_task(
            agent,
            task.category.as_deref(),
            &p.settings.model_routing,
        )
    });

    // Score task difficulty for smart routing
    let has_cross_dept = !task.interactions.is_empty(); // rough proxy
    let difficulty = difficulty_scorer::score(&task, has_cross_dept);
    tracing::info!(
        task_id = %task.id,
        difficulty_score = difficulty.score,
        difficulty_level = %difficulty.level,
        factors = ?difficulty.factors,
        "task difficulty scored"
    );

    // Budget check: verify project hasn't exceeded budget limits
    if let Some(ref proj) = project {
        if let Some(ref budget) = proj.settings.budget_config {
            if let Ok(status) = ctx.cost_tracker.check_budget(project_id, budget).await {
                if status.alert {
                    tracing::warn!(
                        project_id = %project_id,
                        usage_pct = status.usage_pct,
                        "Budget alert threshold reached"
                    );
                    let _ = ctx.ws_tx.send(
                        serde_json::json!({
                            "type": "budget:warning",
                            "project_id": project_id,
                            "usage_pct": status.usage_pct,
                            "monthly_total": status.monthly_total,
                        })
                        .to_string(),
                    );
                }
                if status.exceeded {
                    match budget.enforcement_mode {
                        BudgetEnforcementMode::Hard => {
                            tracing::error!(
                                project_id = %project_id,
                                "Budget exceeded (hard mode) — blocking task execution"
                            );
                            task.status = TaskStatus::Failed;
                            task.result = Some(TaskResult {
                                summary: "Budget exceeded — task blocked by hard enforcement"
                                    .into(),
                                files_changed: vec![],
                                stdout_excerpt: None,
                                duration_sec: 0,
                                trajectory: vec![],
                            });
                            let _ = ts.save_task(&task).await;
                            return Ok(None);
                        }
                        BudgetEnforcementMode::Soft => {
                            tracing::warn!(
                                project_id = %project_id,
                                "Budget exceeded (soft mode) — continuing with warning"
                            );
                        }
                    }
                }
            }
        }
    }

    // Department-level budget check
    if let Some(ref dept_budget) = dept.settings.budget_config {
        if let Ok(status) = ctx
            .cost_tracker
            .check_department_budget(project_id, dept_id, dept_budget)
            .await
        {
            if status.alert {
                tracing::warn!(
                    project_id = %project_id,
                    department_id = %dept_id,
                    usage_pct = status.usage_pct,
                    "Department budget alert threshold reached"
                );
            }
            if status.exceeded {
                match dept_budget.enforcement_mode {
                    BudgetEnforcementMode::Hard => {
                        tracing::error!(
                            project_id = %project_id,
                            department_id = %dept_id,
                            "Department budget exceeded (hard mode) — blocking task execution"
                        );
                        task.status = TaskStatus::Failed;
                        task.result = Some(TaskResult {
                            summary:
                                "Department budget exceeded — task blocked by hard enforcement"
                                    .into(),
                            files_changed: vec![],
                            stdout_excerpt: None,
                            duration_sec: 0,
                            trajectory: vec![],
                        });
                        let _ = ts.save_task(&task).await;
                        return Ok(None);
                    }
                    BudgetEnforcementMode::Soft => {
                        tracing::warn!(
                            project_id = %project_id,
                            department_id = %dept_id,
                            "Department budget exceeded (soft mode) — continuing with warning"
                        );
                    }
                }
            }
        }
    }

    // Pre-execution cost estimation check
    if let Some(ref proj) = project {
        let budget = proj
            .settings
            .budget_config
            .as_ref()
            .or(dept.settings.budget_config.as_ref());
        let est_model = model_override.as_deref().unwrap_or("default");
        if let Ok(estimate) = ctx
            .cost_tracker
            .estimate_task_cost(project_id, est_model, &task.description, budget)
            .await
        {
            if estimate.would_exceed_per_task {
                if let Some(b) = budget {
                    if matches!(b.enforcement_mode, BudgetEnforcementMode::Hard) {
                        tracing::error!(
                            task_id = %task.id,
                            estimated_cost = estimate.estimated_cost_usd,
                            "Estimated cost exceeds per-task limit (hard mode) — blocking"
                        );
                        task.status = TaskStatus::Failed;
                        task.result = Some(TaskResult {
                            summary: format!(
                                "Estimated cost ${:.4} exceeds per-task limit — blocked",
                                estimate.estimated_cost_usd
                            ),
                            files_changed: vec![],
                            stdout_excerpt: None,
                            duration_sec: 0,
                            trajectory: vec![],
                        });
                        let _ = ts.save_task(&task).await;
                        return Ok(None);
                    }
                }
            }
        }
    }

    // Routing optimizer: if enabled, use cost/quality profiles to select best model
    let model_override = if let Some(ref proj) = project {
        if proj.settings.optimizer_enabled {
            if let Some(ref rule) = routing_rule {
                if rule.cost_weight > 0.0 {
                    match ctx.cost_tracker.get_model_profiles(project_id, 7).await {
                        Ok(profiles) if !profiles.is_empty() => {
                            use crate::application::usecases::task_execution::routing_optimizer::RoutingOptimizer;
                            match RoutingOptimizer::optimize_route(
                                rule,
                                &profiles,
                                &difficulty.level.to_string(),
                            ) {
                                Some(optimized) => {
                                    tracing::info!(
                                        task_id = %task.id,
                                        model = %optimized.model_id,
                                        score = optimized.score,
                                        "Optimizer selected model: {}",
                                        optimized.reasoning
                                    );
                                    Some(optimized.model_id)
                                }
                                None => model_override,
                            }
                        }
                        _ => model_override,
                    }
                } else {
                    model_override
                }
            } else {
                model_override
            }
        } else {
            model_override
        }
    } else {
        model_override
    };

    // A/B experiment: check if there's a running experiment for this category
    let ab_model_override = if let Some(cat) = task.category.as_deref() {
        match ab_experiment::find_running_experiment(ctx.base_dir, project_id, cat).await {
            Ok(Some(exp)) => {
                let is_b = ab_experiment::assign_variant(exp.traffic_split);
                let selected = if is_b { &exp.model_b } else { &exp.model_a };
                tracing::info!(
                    task_id = %task.id,
                    experiment_id = %exp.id,
                    variant = if is_b { "B" } else { "A" },
                    model = %selected,
                    "A/B experiment: assigned variant"
                );
                Some((exp.id.clone(), selected.clone(), is_b))
            }
            _ => None,
        }
    } else {
        None
    };

    // Override model if A/B experiment selected a variant
    let model_override = if let Some((_, ref model, _)) = ab_model_override {
        Some(model.clone())
    } else {
        model_override
    };

    // Record routing decision for audit log
    {
        use crate::infrastructure::routing_audit::{RoutingDecision, RoutingReason};
        let selected_model = model_override.as_deref().unwrap_or("default").to_string();
        let reason = if let Some((ref exp_id, _, is_b)) = ab_model_override {
            RoutingReason::Experiment {
                experiment_id: exp_id.clone(),
                variant: if is_b { "B".into() } else { "A".into() },
            }
        } else if routing_rule.as_ref().map_or(false, |r| r.cost_weight > 0.0)
            && project
                .as_ref()
                .map_or(false, |p| p.settings.optimizer_enabled)
        {
            RoutingReason::Optimizer {
                score: 0.0,
                cost_weight: routing_rule.as_ref().map_or(0.0, |r| r.cost_weight),
            }
        } else if routing_rule.is_some() {
            RoutingReason::CategoryRule {
                category: task.category.as_deref().unwrap_or("default").to_string(),
            }
        } else {
            RoutingReason::Default
        };
        let decision = RoutingDecision {
            task_id: task_id.clone(),
            department_id: dept_id.to_string(),
            timestamp: Utc::now(),
            difficulty_level: difficulty.level.to_string(),
            selected_model,
            selection_reason: reason,
            candidates: vec![],
        };
        if let Err(e) = crate::infrastructure::routing_audit::record_decision(
            ctx.base_dir,
            project_id,
            &decision,
        )
        .await
        {
            tracing::warn!(error = %e, "Failed to record routing decision");
        }
    }

    // Auto-register HTTP endpoints from project settings into health checker
    if let Some(ref proj) = project {
        for (cat, rule) in &proj.settings.model_routing {
            if let Some(ref cfg) = rule.provider_config {
                if let Some(ref ep) = cfg.endpoint {
                    ctx.health_checker.register_endpoint(cat, ep).await;
                }
            }
        }
        if let Some(ref shadow_cfg) = proj.settings.shadow_mode {
            if let Some(ref pcfg) = shadow_cfg.shadow_provider_config {
                if let Some(ref ep) = pcfg.endpoint {
                    ctx.health_checker.register_endpoint("shadow", ep).await;
                }
            }
        }
    }

    // Create provider via factory (respects provider_type, health, and difficulty-based routing)
    let workdir_str = dept.workdir.to_string_lossy().to_string();
    let task_provider = provider_factory::create_provider(
        agent,
        &workdir_str,
        routing_rule.as_ref(),
        Some(ctx.health_checker),
        Some(&difficulty),
    );

    // Create cancel signal for this task
    let cancel_signal = Arc::new(Notify::new());
    ctx.cancel_signals
        .lock()
        .await
        .insert(task_id.clone(), cancel_signal.clone());

    let exec_result = executor
        .execute_task(
            &task,
            agent,
            &dept,
            &pending_contexts,
            ctx.ws_tx,
            project_id,
            dept_id,
            &agent_id,
            agent_memory.as_ref(),
            autonomy_level,
            &dept_insights,
            cancel_signal,
            task_prompt_override.as_deref(),
            model_override.clone(),
            Some(task_provider),
            tool_provider,
        )
        .await;

    // Clean up cancel signal
    ctx.cancel_signals.lock().await.remove(&task_id);

    let duration_sec = exec_start.elapsed().as_secs();

    // 8. Update task based on result
    match exec_result {
        Ok(ExecutionOutcome::QuestionDetected {
            question,
            options,
            partial_output,
            files_changed: _,
            duration_sec: _,
        }) => {
            ctx.scheduler.mark_completed(&agent_id).await;

            // Record interaction
            task.interactions.push(InteractionRecord {
                question: question.clone(),
                options: options.clone(),
                response: None,
                agent_output_before_question: partial_output,
                asked_at: Utc::now(),
                responded_at: None,
                auto_resolved: None,
            });

            // Try auto-resolve based on autonomy level
            let auto_answer = crate::infrastructure::autonomy_audit::try_auto_resolve_question(
                autonomy_level,
                &question,
                &options,
            );

            if let Some(ref answer) = auto_answer {
                // Auto-resolve: record response on the interaction
                if let Some(last) = task.interactions.last_mut() {
                    last.response = Some(answer.clone());
                    last.responded_at = Some(Utc::now());
                    last.auto_resolved = Some(true);
                }
                task.continuation_count += 1;
                task.status = TaskStatus::Queued;
                task.started_at = None;
                ts.save_task(&task).await?;

                // Record autonomy audit
                let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                    id: Uuid::new_v4().to_string(),
                    project_id: project_id.to_string(),
                    timestamp: Utc::now(),
                    decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::QuestionAutoResolved {
                        task_id: task.id.clone(),
                        department_id: dept_id.to_string(),
                        question: question.clone(),
                        auto_response: answer.clone(),
                        had_options: !options.is_empty(),
                    },
                    autonomy_level,
                    outcome: crate::infrastructure::autonomy_audit::AutonomyOutcome::Success,
                };
                if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                    ctx.base_dir,
                    project_id,
                    &audit_decision,
                )
                .await
                {
                    tracing::warn!(error = %e, "Failed to record autonomy audit for auto-resolve");
                }

                // Re-enqueue the task
                ctx.scheduler
                    .enqueue(dept_id, &task.id, task.priority.clone(), task.created_at)
                    .await;

                // Broadcast auto-resolved event
                let ws_auto = serde_json::json!({
                    "type": "task:auto_resolved",
                    "projectId": project_id,
                    "departmentId": dept_id,
                    "taskId": task.id,
                    "agentId": agent_id,
                    "question": question,
                    "autoResponse": answer,
                    "autonomyLevel": autonomy_level,
                });
                let _ = ctx.ws_tx.send(ws_auto.to_string());

                tracing::info!(
                    task_id = %task.id,
                    autonomy_level = autonomy_level,
                    "question auto-resolved"
                );

                Ok(None)
            } else {
                task.status = TaskStatus::WaitingForInput;
                ts.save_task(&task).await?;

                // Broadcast task:waiting_for_input
                let ws_waiting = serde_json::json!({
                    "type": "task:waiting_for_input",
                    "projectId": project_id,
                    "departmentId": dept_id,
                    "taskId": task.id,
                    "agentId": agent_id,
                    "question": question,
                    "options": options,
                });
                let _ = ctx.ws_tx.send(ws_waiting.to_string());

                tracing::info!(
                    task_id = %task.id,
                    "task waiting for user input"
                );

                Ok(None)
            }
        }
        Ok(ExecutionOutcome::Completed(result)) => {
            task.status = TaskStatus::Completed;
            task.completed_at = Some(Utc::now());
            task.result = Some(result.clone());
            ts.save_task(&task).await?;
            ctx.scheduler.mark_completed(&agent_id).await;

            // Record timeline: TaskCompleted
            let _ = crate::infrastructure::timeline_recorder::record_event(
                ctx.base_dir,
                project_id,
                dept_id,
                &task_id,
                &crate::infrastructure::timeline_recorder::TimelineEvent {
                    event_type:
                        crate::infrastructure::timeline_recorder::TimelineEventType::TaskCompleted,
                    timestamp: Utc::now(),
                    detail: result.summary.clone(),
                    metadata: Some(serde_json::json!({"duration_sec": duration_sec})),
                },
            )
            .await;

            // Unblock dependent tasks across the project
            if let Ok(all_depts) = department_store(ctx).list_departments(project_id).await {
                for dep in &all_depts {
                    if let Ok(dept_tasks) = ts.list_tasks(project_id, &dep.id).await {
                        for mut blocked_task in dept_tasks {
                            if blocked_task.status == TaskStatus::Blocked
                                && blocked_task.depends_on.contains(&task_id)
                            {
                                // Check if all deps are now satisfied
                                let mut completed_ids = std::collections::HashSet::new();
                                for dep_id_inner in &blocked_task.depends_on {
                                    if *dep_id_inner == task_id {
                                        completed_ids.insert(dep_id_inner.clone());
                                    } else if let Ok(Some(dt)) =
                                        ts.get_task(project_id, &dep.id, dep_id_inner).await
                                    {
                                        if dt.status == TaskStatus::Completed {
                                            completed_ids.insert(dep_id_inner.clone());
                                        }
                                    }
                                    // Also search in other departments
                                    for other_dep in &all_depts {
                                        if other_dep.id != dep.id {
                                            if let Ok(Some(dt)) = ts
                                                .get_task(project_id, &other_dep.id, dep_id_inner)
                                                .await
                                            {
                                                if dt.status == TaskStatus::Completed {
                                                    completed_ids.insert(dep_id_inner.clone());
                                                }
                                            }
                                        }
                                    }
                                }
                                if blocked_task.dependencies_satisfied(&completed_ids) {
                                    blocked_task.status = TaskStatus::Queued;
                                    blocked_task.blocked_reason = None;
                                    blocked_task.blocked_at = None;
                                    let _ = ts.save_task(&blocked_task).await;
                                    ctx.scheduler
                                        .enqueue(
                                            &dep.id,
                                            &blocked_task.id,
                                            blocked_task.priority.clone(),
                                            blocked_task.created_at,
                                        )
                                        .await;

                                    // Record timeline: TaskUnblocked
                                    let _ = crate::infrastructure::timeline_recorder::record_event(
                                        ctx.base_dir, project_id, &dep.id, &blocked_task.id,
                                        &crate::infrastructure::timeline_recorder::TimelineEvent {
                                            event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskUnblocked,
                                            timestamp: Utc::now(),
                                            detail: "Dependencies satisfied, task unblocked".to_string(),
                                            metadata: None,
                                        },
                                    ).await;

                                    let ws_unblocked = serde_json::json!({
                                        "type": "task:unblocked",
                                        "projectId": project_id,
                                        "departmentId": dep.id,
                                        "taskId": blocked_task.id,
                                    });
                                    let _ = ctx.ws_tx.send(ws_unblocked.to_string());

                                    tracing::info!(
                                        task_id = %blocked_task.id,
                                        "blocked task unblocked after dependency completed"
                                    );
                                }
                            }
                        }
                    }
                }
            }

            // 8b. Record cost
            let model_used = model_override.as_deref().unwrap_or("default");
            let tokens_in = http_provider::estimate_tokens(&task.description);
            let tokens_out =
                http_provider::estimate_tokens(result.stdout_excerpt.as_deref().unwrap_or(""));
            let cost_usd = http_provider::estimate_cost(model_used, tokens_in, tokens_out);
            let output_text = result.stdout_excerpt.as_deref().unwrap_or("");
            let quality_score = Some(
                crate::application::usecases::task_execution::quality_scorer::score_output(
                    &task.description,
                    output_text,
                    difficulty.score,
                )
                .0,
            );
            let cost_record = CostRecord {
                task_id: task_id.clone(),
                department_id: dept_id.to_string(),
                agent_id: agent_id.clone(),
                model_id: model_used.to_string(),
                tokens_in,
                tokens_out,
                cost_usd,
                latency_ms: duration_sec * 1000,
                timestamp: Utc::now(),
                difficulty_level: Some(difficulty.level.to_string()),
                quality_score,
            };
            if let Err(e) = ctx.cost_tracker.record(project_id, &cost_record).await {
                tracing::warn!(error = %e, "Failed to record cost");
            }

            // D-12: Circuit breaker — record success
            let provider_name = format!("{:?}", agent.agent_type).to_lowercase();
            ctx.health_checker.record_success(&provider_name).await;

            // Record A/B experiment observation if applicable
            if let Some((ref exp_id, ref _model, is_b)) = ab_model_override {
                let obs = ab_experiment::ExperimentObservation {
                    experiment_id: exp_id.clone(),
                    task_id: task_id.clone(),
                    model_used: model_used.to_string(),
                    is_model_b: is_b,
                    quality_score: {
                        let ab_output = result.stdout_excerpt.as_deref().unwrap_or("");
                        crate::application::usecases::task_execution::quality_scorer::score_output(
                            &task.description,
                            ab_output,
                            difficulty.score,
                        )
                        .0
                    },
                    latency_ms: (duration_sec * 1000) as f64,
                    cost_usd,
                    timestamp: Utc::now(),
                };
                if let Err(e) =
                    ab_experiment::save_observation(ctx.base_dir, project_id, &obs).await
                {
                    tracing::warn!(error = %e, "Failed to record A/B experiment observation");
                }

                // Recompute metrics and check auto-promote
                if let Ok(Some(mut exp)) =
                    ab_experiment::get_experiment(ctx.base_dir, project_id, exp_id).await
                {
                    let _ =
                        ab_experiment::recompute_metrics(ctx.base_dir, project_id, &mut exp).await;
                    if ab_experiment::auto_complete_if_significant(&mut exp) {
                        tracing::info!(
                            experiment_id = %exp.id,
                            winner = ?exp.metrics.winner,
                            "A/B experiment auto-completed"
                        );
                        // Apply winner to routing rules
                        if let Some(ref winner_model) = exp.metrics.winner {
                            let store = ProjectStore::new(ctx.base_dir.clone());
                            if let Ok(Some(mut proj)) = store.get_project(project_id).await {
                                let category = exp.category.clone();
                                if let Some(rule) = proj.settings.model_routing.get_mut(&category) {
                                    let old_preferred = rule.preferred_model.clone();
                                    rule.preferred_model = winner_model.clone();
                                    rule.fallback_model = Some(old_preferred);
                                } else {
                                    proj.settings.model_routing.insert(
                                        category.clone(),
                                        crate::domain::project::entities::ModelRoutingRule {
                                            preferred_model: winner_model.clone(),
                                            fallback_model: None,
                                            provider_type: None,
                                            provider_config: None,
                                            cost_weight: 0.0,
                                            max_cost_per_task: None,
                                        },
                                    );
                                }
                                let _ = store.save_project(&proj).await;
                                let _ = ctx.ws_tx.send(
                                    serde_json::json!({
                                        "type": "routing:experiment_winner",
                                        "project_id": project_id,
                                        "experiment_id": exp.id,
                                        "category": exp.category,
                                        "winner": winner_model,
                                    })
                                    .to_string(),
                                );
                            }
                        }
                    }
                    let _ = ab_experiment::save_experiment(ctx.base_dir, project_id, &exp).await;
                }
            }

            // 8c. Shadow mode — run same prompt against shadow model if configured
            if let Some(ref proj) = project {
                if let Some(ref shadow_cfg) = proj.settings.shadow_mode {
                    if shadow_cfg.enabled {
                        // Shadow sampling: only run shadow on a fraction of tasks
                        let should_shadow = {
                            let nanos = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .subsec_nanos();
                            (nanos % 10000) as f64 / 10000.0 < shadow_cfg.sample_rate
                        };
                        if !should_shadow {
                            tracing::debug!(
                                task_id = %task.id,
                                sample_rate = shadow_cfg.sample_rate,
                                "Shadow execution skipped (sampling)"
                            );
                        } else {
                            let shadow_provider: Arc<
                                dyn crate::application::ports::model_provider::ModelProvider,
                            > = if let Some(ref pcfg) = shadow_cfg.shadow_provider_config {
                                match HttpProvider::from_provider_config(pcfg) {
                                    Some(hp) => Arc::new(hp),
                                    None => {
                                        tracing::warn!(
                                            "Shadow provider config invalid, skipping shadow execution"
                                        );
                                        Arc::new(
                                            crate::infrastructure::cli_provider::CliProvider::new(
                                                "claude",
                                                &workdir_str,
                                            ),
                                        )
                                    }
                                }
                            } else {
                                Arc::new(crate::infrastructure::cli_provider::CliProvider::new(
                                    "claude",
                                    &workdir_str,
                                ))
                            };

                            let primary_provider: Arc<
                                dyn crate::application::ports::model_provider::ModelProvider,
                            > = Arc::new(crate::infrastructure::cli_provider::CliProvider::new(
                                prompt_builder::agent_type_to_binary(&agent.agent_type),
                                &workdir_str,
                            ));

                            let shadow_exec = ShadowExecutor::new(
                                primary_provider,
                                shadow_provider,
                                shadow_cfg.shadow_model_id.clone(),
                            );

                            let system_prompt = prompt_builder::build_system_prompt(
                                agent,
                                &dept,
                                &project_name,
                                None,
                                agent_memory.as_ref(),
                                autonomy_level,
                                &dept_insights,
                            );
                            let shadow_prompt = format!("{}", task.description);

                            tokio::spawn({
                                let base_dir = ctx.base_dir.clone();
                                let project_id = project_id.to_string();
                                let task_id = task_id.clone();
                                let model_override = model_override.clone();
                                async move {
                                    match shadow_exec
                                        .execute_with_shadow(
                                            &shadow_prompt,
                                            &system_prompt,
                                            model_override.as_deref(),
                                            &task_id,
                                        )
                                        .await
                                    {
                                        Ok((_primary, shadow_result)) => {
                                            if let Err(e) = shadow_executor::save_shadow_result(
                                                &base_dir,
                                                &project_id,
                                                &shadow_result,
                                            )
                                            .await
                                            {
                                                tracing::warn!(error = %e, "Failed to save shadow result");
                                            }
                                            tracing::info!(
                                                task_id = %task_id,
                                                quality = shadow_result.quality_score,
                                                "Shadow execution completed"
                                            );

                                            // Auto-apply recommendations if enabled
                                            let store = ProjectStore::new(base_dir.clone());
                                            if let Ok(Some(mut proj)) =
                                                store.get_project(&project_id).await
                                            {
                                                if proj.settings.auto_apply_recommendations {
                                                    if let Ok(results) =
                                                        shadow_executor::read_shadow_results(
                                                            &base_dir,
                                                            &project_id,
                                                        )
                                                        .await
                                                    {
                                                        use crate::application::usecases::task_execution::routing_recommendation as rr;
                                                        let recs = rr::generate_recommendations(
                                                            &results,
                                                            &proj.settings.model_routing,
                                                        );
                                                        let mut applied_any = false;
                                                        for rec in &recs {
                                                            if rec.status
                                                                == rr::RecommendationStatus::Pending
                                                            {
                                                                rr::apply_recommendation_to_settings(&mut proj.settings, rec);
                                                                // Save applied record for rollback
                                                                let applied_record = rr::AppliedRecommendationRecord {
                                                                recommendation_id: rec.id.clone(),
                                                                category: rec.category.clone(),
                                                                previous_model: rec.current_primary.clone(),
                                                                new_model: rec.recommended_model.clone(),
                                                                applied_at: chrono::Utc::now(),
                                                                reverted_at: None,
                                                                quality_before: rec.evidence.primary_avg_quality,
                                                            };
                                                                let _ = rr::save_applied_record(
                                                                    &base_dir,
                                                                    &project_id,
                                                                    &applied_record,
                                                                )
                                                                .await;
                                                                let _ = rr::update_recommendation_status(
                                                                &base_dir, &project_id, &rec.id, rr::RecommendationStatus::Applied,
                                                            ).await;
                                                                applied_any = true;
                                                                tracing::info!(
                                                                    rec_id = %rec.id,
                                                                    recommended_model = %rec.recommended_model,
                                                                    "Auto-applied shadow recommendation"
                                                                );
                                                            }
                                                        }
                                                        if applied_any {
                                                            let _ = store.save_project(&proj).await;
                                                        }
                                                        let _ = rr::save_recommendations(
                                                            &base_dir,
                                                            &project_id,
                                                            &recs,
                                                        )
                                                        .await;
                                                    }
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            tracing::warn!(error = %e, "Shadow execution failed");
                                        }
                                    }
                                }
                            });
                        } // end else should_shadow
                    }
                }
            }

            // 8d. Notify Slack/Discord if integrations are configured
            {
                use crate::adapters::outbound::persistence::integration_store::IntegrationStore;
                use crate::domain::project::integration::IntegrationStatus;
                let int_store = IntegrationStore::new(ctx.base_dir.clone());
                let integrations = int_store
                    .list_integrations(project_id)
                    .await
                    .unwrap_or_default();
                for integ in &integrations {
                    if integ.status != IntegrationStatus::Active {
                        continue;
                    }
                    match integ.kind.as_str() {
                        "slack" => {
                            if let Some(url) =
                                integ.config.get("webhook_url").and_then(|v| v.as_str())
                            {
                                let connector = SlackConnector::new(url);
                                let pn = project_name.clone();
                                let dn = dept.name.clone();
                                let tt = task.title.clone();
                                let tid = task_id.clone();
                                let summary = result.summary.clone();
                                tokio::spawn(async move {
                                    if let Err(e) = connector
                                        .notify_task_completed(&pn, &dn, &tt, &tid, &summary)
                                        .await
                                    {
                                        tracing::warn!(error = %e, "Slack notification failed");
                                    }
                                });
                            }
                        }
                        "discord" => {
                            if let Some(url) =
                                integ.config.get("webhook_url").and_then(|v| v.as_str())
                            {
                                let connector = DiscordConnector::new(url);
                                let pn = project_name.clone();
                                let dn = dept.name.clone();
                                let tt = task.title.clone();
                                let tid = task_id.clone();
                                let summary = result.summary.clone();
                                tokio::spawn(async move {
                                    if let Err(e) = connector
                                        .notify_task_completed(&pn, &dn, &tt, &tid, &summary)
                                        .await
                                    {
                                        tracing::warn!(error = %e, "Discord notification failed");
                                    }
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }

            // 9. Record episode for learning
            let episode_result = ctx
                .learning
                .record_episode(
                    project_id,
                    dept_id,
                    &agent_id,
                    &task_id,
                    &task.title,
                    &result,
                    duration_sec,
                    true,
                    task.category.as_deref(),
                )
                .await;

            // D-12: Auto anomaly detection after episode
            auto_detect_and_alert(ctx, project_id, dept_id).await;

            // E-1: Auto-apply learning feedback to routing if enabled
            {
                let store = ProjectStore::new(ctx.base_dir.clone());
                if let Ok(Some(mut proj)) = store.get_project(project_id).await {
                    if proj.settings.auto_apply_learning_feedback {
                        if let Ok(feedback) =
                            ctx.learning.compute_routing_feedback(project_id).await
                        {
                            if !feedback.suggestions.is_empty() && feedback.episode_count >= 10 {
                                let mut applied_any = false;
                                for suggestion in &feedback.suggestions {
                                    if suggestion.confidence >= 0.10
                                        && suggestion.evidence_tasks >= 5
                                    {
                                        // Apply suggestion to model routing
                                        let entry = proj
                                            .settings
                                            .model_routing
                                            .entry(suggestion.category.clone())
                                            .or_insert_with(|| ModelRoutingRule {
                                                preferred_model: suggestion.current_model.clone(),
                                                fallback_model: None,
                                                provider_type: None,
                                                provider_config: None,
                                                cost_weight: 0.0,
                                                max_cost_per_task: None,
                                            });
                                        let old_model = entry.preferred_model.clone();
                                        entry.preferred_model = suggestion.suggested_model.clone();
                                        entry.fallback_model = Some(old_model.clone());
                                        applied_any = true;

                                        tracing::info!(
                                            category = %suggestion.category,
                                            old_model = %old_model,
                                            new_model = %suggestion.suggested_model,
                                            confidence = suggestion.confidence,
                                            evidence = suggestion.evidence_tasks,
                                            "Auto-applied learning feedback to routing"
                                        );

                                        // Record in routing audit log
                                        {
                                            use crate::infrastructure::routing_audit::{
                                                RoutingDecision, RoutingReason,
                                            };
                                            let decision = RoutingDecision {
                                                task_id: task_id.clone(),
                                                department_id: dept_id.to_string(),
                                                timestamp: Utc::now(),
                                                difficulty_level: "n/a".to_string(),
                                                selected_model: suggestion.suggested_model.clone(),
                                                selection_reason: RoutingReason::LearningFeedback {
                                                    old_model: old_model.clone(),
                                                    confidence: suggestion.confidence,
                                                    evidence_tasks: suggestion.evidence_tasks,
                                                },
                                                candidates: vec![],
                                            };
                                            let _ = crate::infrastructure::routing_audit::record_decision(
                                                ctx.base_dir, project_id, &decision,
                                            ).await;
                                        }
                                    }
                                }
                                if applied_any {
                                    let _ = store.save_project(&proj).await;
                                    let _ = ctx.ws_tx.send(
                                        serde_json::json!({
                                            "type": "routing:learning_feedback_applied",
                                            "project_id": project_id,
                                            "suggestions_applied": feedback.suggestions.len(),
                                            "episode_count": feedback.episode_count,
                                        })
                                        .to_string(),
                                    );
                                }
                            }
                        }
                    }
                }
            }

            // 9b. Auto-review for low-risk completed tasks (autonomy level 3+)
            if let Ok(episode) = &episode_result {
                if let Ok(Some(project)) = project_store(ctx).get_project(project_id).await {
                    if project.settings.autonomy_level >= 3 {
                        let task_cat = task.category.as_deref();
                        let policy = &project.settings.auto_execution_policy;
                        let is_allowed = task_cat
                            .map(|c| policy.allowed_categories.iter().any(|ac| ac == c))
                            .unwrap_or(false);
                        if is_allowed || result.files_changed.len() <= 3 {
                            let _ = ctx
                                .learning
                                .update_episode_feedback(
                                    project_id,
                                    dept_id,
                                    &episode.id,
                                    true,
                                    None,
                                )
                                .await;
                            tracing::info!(
                                task_id = %task_id,
                                episode_id = %episode.id,
                                "auto-approved completed task (autonomy >= 3)"
                            );
                        }
                    }
                }
            }

            // 10. Detect cross-department impacts
            process_cross_department_impacts(ctx, project_id, dept_id, &dept, &result).await;

            // 10b. Process comms messages written by the agent
            process_comms_messages(ctx, project_id, dept_id, &dept).await;

            // 11. Publish task completed event
            ctx.event_bus
                .publish(
                    project_id,
                    ProjectEvent::TaskCompleted {
                        project_id: project_id.to_string(),
                        department_id: dept_id.to_string(),
                        task: task.clone(),
                    },
                )
                .await;

            // 12. Broadcast task:completed via WebSocket
            let ws_completed = serde_json::json!({
                "type": "task:completed",
                "projectId": project_id,
                "departmentId": dept_id,
                "taskId": task.id,
                "agentId": agent_id,
                "result": result,
            });
            let _ = ctx.ws_tx.send(ws_completed.to_string());

            Ok(Some(result))
        }
        Err(e) => {
            ctx.scheduler.mark_completed(&agent_id).await;

            // Record failed episode
            let fail_result = TaskResult {
                summary: e.to_string(),
                files_changed: vec![],
                stdout_excerpt: None,
                duration_sec,
                trajectory: vec![],
            };
            let _ = ctx
                .learning
                .record_episode(
                    project_id,
                    dept_id,
                    &agent_id,
                    &task_id,
                    &task.title,
                    &fail_result,
                    duration_sec,
                    false,
                    task.category.as_deref(),
                )
                .await;

            // D-12: Auto anomaly detection after failed episode
            auto_detect_and_alert(ctx, project_id, dept_id).await;

            // Notify Slack/Discord on failure
            {
                use crate::adapters::outbound::persistence::integration_store::IntegrationStore;
                use crate::domain::project::integration::IntegrationStatus;
                let int_store = IntegrationStore::new(ctx.base_dir.clone());
                let integrations = int_store
                    .list_integrations(project_id)
                    .await
                    .unwrap_or_default();
                let error_msg = e.to_string();
                for integ in &integrations {
                    if integ.status != IntegrationStatus::Active {
                        continue;
                    }
                    match integ.kind.as_str() {
                        "slack" => {
                            if let Some(url) =
                                integ.config.get("webhook_url").and_then(|v| v.as_str())
                            {
                                let connector = SlackConnector::new(url);
                                let pn = project_name.clone();
                                let dn = dept.name.clone();
                                let tt = task.title.clone();
                                let tid = task_id.clone();
                                let em = error_msg.clone();
                                tokio::spawn(async move {
                                    if let Err(e) =
                                        connector.notify_task_failed(&pn, &dn, &tt, &tid, &em).await
                                    {
                                        tracing::warn!(error = %e, "Slack failure notification failed");
                                    }
                                });
                            }
                        }
                        "discord" => {
                            if let Some(url) =
                                integ.config.get("webhook_url").and_then(|v| v.as_str())
                            {
                                let connector = DiscordConnector::new(url);
                                let pn = project_name.clone();
                                let dn = dept.name.clone();
                                let tt = task.title.clone();
                                let tid = task_id.clone();
                                let em = error_msg.clone();
                                tokio::spawn(async move {
                                    if let Err(e) =
                                        connector.notify_task_failed(&pn, &dn, &tt, &tid, &em).await
                                    {
                                        tracing::warn!(error = %e, "Discord failure notification failed");
                                    }
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }

            // Smart auto-retry if configured
            if task.can_auto_retry() {
                // Get learning-based retry strategy
                let retry_strategy = ctx
                    .learning
                    .suggest_retry_strategy(
                        project_id,
                        dept_id,
                        &agent_id,
                        &task.description,
                        &e.to_string(),
                        &fail_result.files_changed,
                    )
                    .await;
                let retry_ctx = RetryContext {
                    previous_error: e.to_string(),
                    previous_files_changed: fail_result.files_changed.clone(),
                    attempt: task.retry_count + 2, // next attempt (1-indexed)
                    max_attempts: task.max_retries + 1,
                    retry_strategy: Some(retry_strategy),
                };
                task.retry_count += 1;
                task.retry_context = Some(retry_ctx);
                task.status = TaskStatus::Queued;
                task.started_at = None;
                task.completed_at = None;
                ts.save_task(&task).await?;

                let delay = task.next_retry_delay();
                let next_retry_ms = delay.as_millis() as u64;

                // Broadcast task:retrying via WebSocket
                let ws_retrying = serde_json::json!({
                    "type": "task:retrying",
                    "projectId": project_id,
                    "departmentId": dept_id,
                    "taskId": task_id,
                    "retryCount": task.retry_count,
                    "maxRetries": task.max_retries,
                    "nextRetryMs": next_retry_ms,
                    "previousError": e.to_string(),
                });
                let _ = ctx.ws_tx.send(ws_retrying.to_string());

                tracing::info!(
                    task_id = %task_id,
                    retry_count = task.retry_count,
                    max_retries = task.max_retries,
                    next_retry_ms = next_retry_ms,
                    "task auto-retrying after failure"
                );

                // Re-enqueue after delay (async)
                let scheduler = ctx.scheduler.clone();
                let dept_id_owned = dept_id.to_string();
                let task_id_owned = task_id.clone();
                let priority = task.priority.clone();
                let created_at = task.created_at;
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    scheduler
                        .enqueue(&dept_id_owned, &task_id_owned, priority, created_at)
                        .await;
                });

                // Return Ok(None) since we're retrying, not a terminal failure
                return Ok(None);
            }

            // E-1: Escalation check before terminal failure
            if let Ok(Some(proj)) = project_store(ctx).get_project(project_id).await {
                let esc = &proj.settings.escalation_policy;
                if esc.enabled {
                    // Escalation option 1: retry with higher-tier model
                    if let Some(ref esc_model) = esc.escalation_model_tier {
                        let esc_task_id = Uuid::new_v4().to_string();
                        let esc_task = Task {
                            id: esc_task_id.clone(),
                            project_id: project_id.to_string(),
                            department_id: dept_id.to_string(),
                            proposal_id: None,
                            assigned_agent_id: agent_id.clone(),
                            title: format!("[Escalated] {}", task.title),
                            description: format!(
                                "ESCALATED TASK (original: {}, retries exhausted, error: {})\n\n{}",
                                task_id, e, task.description
                            ),
                            status: TaskStatus::Queued,
                            priority: TaskPriority::Critical,
                            result: None,
                            created_at: Utc::now(),
                            started_at: None,
                            completed_at: None,
                            retry_count: 0,
                            max_retries: 1,
                            retry_context: None,
                            interactions: vec![],
                            continuation_count: 0,
                            tags: vec!["escalated".to_string(), format!("original:{}", task_id)],
                            category: task.category.clone(),
                            depends_on: vec![],
                            blocked_reason: None,
                            blocked_at: None,
                            block_timeout_minutes: 60,
                        };
                        let _ = ts.save_task(&esc_task).await;
                        ctx.scheduler
                            .enqueue(dept_id, &esc_task_id, TaskPriority::Critical, Utc::now())
                            .await;

                        // Record routing audit
                        {
                            use crate::infrastructure::routing_audit::{
                                RoutingDecision, RoutingReason,
                            };
                            let decision = RoutingDecision {
                                task_id: esc_task_id.clone(),
                                department_id: dept_id.to_string(),
                                timestamp: Utc::now(),
                                difficulty_level: difficulty.level.to_string(),
                                selected_model: esc_model.clone(),
                                selection_reason: RoutingReason::Escalation {
                                    original_task_id: task_id.clone(),
                                    escalation_tier: esc_model.clone(),
                                },
                                candidates: vec![],
                            };
                            let _ = crate::infrastructure::routing_audit::record_decision(
                                ctx.base_dir,
                                project_id,
                                &decision,
                            )
                            .await;
                        }

                        let _ = ctx.ws_tx.send(
                            serde_json::json!({
                                "type": "task:escalated",
                                "projectId": project_id,
                                "departmentId": dept_id,
                                "originalTaskId": task_id,
                                "escalatedTaskId": esc_task_id,
                                "escalationModel": esc_model,
                            })
                            .to_string(),
                        );

                        tracing::info!(
                            original_task = %task_id,
                            escalated_task = %esc_task_id,
                            model = %esc_model,
                            "Task escalated to higher-tier model"
                        );
                    }

                    // Escalation option 2: cross-department escalation
                    if esc.cross_department_escalation {
                        if let Some(ref target_dept) = esc.target_department_id {
                            // Create a task in the target department
                            let cross_task_id = Uuid::new_v4().to_string();
                            let cross_task = Task {
                                id: cross_task_id.clone(),
                                project_id: project_id.to_string(),
                                department_id: target_dept.clone(),
                                proposal_id: None,
                                assigned_agent_id: String::new(), // Will be assigned by scheduler
                                title: format!("[Cross-Dept Escalation] {}", task.title),
                                description: format!(
                                    "Cross-department escalation from dept {} (original: {}, error: {})\n\n{}",
                                    dept_id, task_id, e, task.description
                                ),
                                status: TaskStatus::Queued,
                                priority: TaskPriority::High,
                                result: None,
                                created_at: Utc::now(),
                                started_at: None,
                                completed_at: None,
                                retry_count: 0,
                                max_retries: 2,
                                retry_context: None,
                                interactions: vec![],
                                continuation_count: 0,
                                tags: vec![
                                    "cross-dept-escalation".to_string(),
                                    format!("original:{}", task_id),
                                    format!("source-dept:{}", dept_id),
                                ],
                                category: task.category.clone(),
                                depends_on: vec![],
                                blocked_reason: None,
                                blocked_at: None,
                                block_timeout_minutes: 120,
                            };
                            let _ = ts.save_task(&cross_task).await;
                            ctx.scheduler
                                .enqueue(
                                    target_dept,
                                    &cross_task_id,
                                    TaskPriority::High,
                                    Utc::now(),
                                )
                                .await;

                            let _ = ctx.ws_tx.send(
                                serde_json::json!({
                                    "type": "task:cross_dept_escalated",
                                    "projectId": project_id,
                                    "sourceDepartmentId": dept_id,
                                    "targetDepartmentId": target_dept,
                                    "originalTaskId": task_id,
                                    "escalatedTaskId": cross_task_id,
                                })
                                .to_string(),
                            );

                            tracing::info!(
                                original_task = %task_id,
                                escalated_task = %cross_task_id,
                                target_dept = %target_dept,
                                "Task escalated to cross-department"
                            );
                        }
                    }
                }
            }

            // Terminal failure — no more retries
            task.status = TaskStatus::Failed;
            task.completed_at = Some(Utc::now());
            ts.save_task(&task).await?;

            // Record timeline: TaskFailed
            let _ = crate::infrastructure::timeline_recorder::record_event(
                ctx.base_dir,
                project_id,
                dept_id,
                &task_id,
                &crate::infrastructure::timeline_recorder::TimelineEvent {
                    event_type:
                        crate::infrastructure::timeline_recorder::TimelineEventType::TaskFailed,
                    timestamp: Utc::now(),
                    detail: e.to_string(),
                    metadata: None,
                },
            )
            .await;

            // Record cost for failed task
            let model_used = model_override.as_deref().unwrap_or("default");
            let tokens_in = http_provider::estimate_tokens(&task.description);
            let cost_usd = http_provider::estimate_cost(model_used, tokens_in, 0);
            let failed_cost_record = CostRecord {
                task_id: task_id.clone(),
                department_id: dept_id.to_string(),
                agent_id: agent_id.clone(),
                model_id: model_used.to_string(),
                tokens_in,
                tokens_out: 0,
                cost_usd,
                latency_ms: duration_sec * 1000,
                timestamp: Utc::now(),
                difficulty_level: Some(difficulty.level.to_string()),
                quality_score: Some(
                    crate::application::usecases::task_execution::quality_scorer::score_output(
                        &task.description,
                        &e.to_string(),
                        difficulty.score,
                    )
                    .0
                    .min(0.3),
                ),
            };
            if let Err(ce) = ctx
                .cost_tracker
                .record(project_id, &failed_cost_record)
                .await
            {
                tracing::warn!(error = %ce, "Failed to record cost for failed task");
            }

            // D-12: Circuit breaker — record failure
            {
                let provider_name = format!("{:?}", agent.agent_type).to_lowercase();
                ctx.health_checker.record_failure(&provider_name).await;
                if ctx.health_checker.is_circuit_open(&provider_name).await {
                    let ws_circuit = serde_json::json!({
                        "type": "provider:circuit_open",
                        "projectId": project_id,
                        "providerName": provider_name,
                    });
                    let _ = ctx.ws_tx.send(ws_circuit.to_string());
                }
            }

            tracing::error!(
                task_id = %task_id,
                error = %e,
                "task execution failed"
            );

            // Broadcast task:failed via WebSocket
            let ws_failed = serde_json::json!({
                "type": "task:failed",
                "projectId": project_id,
                "departmentId": dept_id,
                "taskId": task_id,
                "agentId": agent_id,
                "error": e.to_string(),
            });
            let _ = ctx.ws_tx.send(ws_failed.to_string());

            Err(e)
        }
    }
}

// ---------------------------------------------------------------------------
// Helper: auto anomaly detection
// ---------------------------------------------------------------------------

fn monitoring_service(
    ctx: &ExecCtx<'_>,
) -> crate::infrastructure::monitoring_service::MonitoringService {
    crate::infrastructure::monitoring_service::MonitoringService::new(
        ctx.base_dir.clone(),
        ctx.ws_tx.clone(),
        Arc::clone(ctx.health_checker),
        CostTracker::new(ctx.base_dir.clone()),
    )
}

async fn auto_detect_and_alert(ctx: &ExecCtx<'_>, project_id: &str, dept_id: &str) {
    monitoring_service(ctx)
        .auto_detect_and_alert(project_id, Some(dept_id))
        .await;
}

async fn trigger_opportunity_scan(ctx: &ExecCtx<'_>, project_id: &str, reason: &str) {
    match monitoring_service(ctx)
        .scan_opportunities_if_enabled(project_id, None)
        .await
    {
        Ok(Some(report)) => {
            if report.proposals_created > 0 || report.candidates_detected > 0 {
                tracing::info!(
                    project_id = %project_id,
                    reason = %reason,
                    candidates = report.candidates_detected,
                    created = report.proposals_created,
                    "opportunity scan completed"
                );
            }
        }
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(
                error = %error,
                project_id = %project_id,
                reason = %reason,
                "opportunity scan failed"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Helper: cross-department impact detection
// ---------------------------------------------------------------------------

async fn process_cross_department_impacts(
    ctx: &ExecCtx<'_>,
    project_id: &str,
    dept_id: &str,
    dept: &Department,
    result: &TaskResult,
) {
    let impacts = impact_detector::detect_impacts(&result.files_changed, &dept.category);
    if impacts.is_empty() {
        return;
    }

    let cs = context_store(ctx);
    let mut shared_context_saved = false;

    for impact in impacts {
        let context = SharedContext {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            source_department_id: dept_id.to_string(),
            context_type: impact.context_type,
            title: format!("{} change in {}", impact.description, dept.name),
            content: impact.description.clone(),
            relevant_files: impact.affected_files,
            created_at: Utc::now(),
            consumed_by: vec![],
        };

        if let Err(e) = cs.save_context(&context).await {
            tracing::error!(
                context_id = %context.id,
                error = %e,
                "failed to save shared context"
            );
            continue;
        }
        shared_context_saved = true;

        // Publish internal event
        ctx.event_bus
            .publish(
                project_id,
                ProjectEvent::ContextShared {
                    context: context.clone(),
                },
            )
            .await;

        // Broadcast context:shared to WebSocket
        let ws_msg = serde_json::json!({
            "type": "context:shared",
            "context": context,
        });
        let _ = ctx.ws_tx.send(ws_msg.to_string());

        // Broadcast impact:detected to WebSocket
        let ws_impact = serde_json::json!({
            "type": "impact:detected",
            "projectId": project_id,
            "sourceDepartmentId": dept_id,
            "description": &context.content,
            "affectedFiles": &context.relevant_files,
        });
        let _ = ctx.ws_tx.send(ws_impact.to_string());
    }

    if shared_context_saved {
        trigger_opportunity_scan(ctx, project_id, "shared_context_saved").await;
    }
}

// ---------------------------------------------------------------------------
// Helper: process comms messages
// ---------------------------------------------------------------------------

pub(crate) fn comms_root(base_dir: &PathBuf, project_id: &str) -> PathBuf {
    base_dir.join("projects").join(project_id).join("comms")
}

pub(crate) async fn ensure_comms_dirs(base_dir: &PathBuf, project_id: &str, dept_slugs: &[String]) {
    let root = comms_root(base_dir, project_id);
    let _ = tokio::fs::create_dir_all(root.join("board")).await;
    let _ = tokio::fs::create_dir_all(root.join("archive")).await;

    for slug in dept_slugs {
        let node = root.join("nodes").join(slug);
        for sub in &["share", "propose", "suggest", "received"] {
            let _ = tokio::fs::create_dir_all(node.join(sub)).await;
        }
    }

    // Write/refresh GUIDE.md
    let guide_content = guide::generate_guide(dept_slugs);
    let _ = tokio::fs::write(root.join("GUIDE.md"), guide_content).await;
}

async fn process_comms_messages(
    ctx: &ExecCtx<'_>,
    project_id: &str,
    dept_id: &str,
    dept: &Department,
) {
    let root = comms_root(ctx.base_dir, project_id);
    let dept_slug = router::slugify(&dept.name);
    let node_dir = root.join("nodes").join(&dept_slug);

    // 1. Scan outbox
    let messages = match scanner::scan_department_outbox(&node_dir).await {
        Ok(msgs) => msgs,
        Err(e) => {
            tracing::debug!(
                dept = %dept.name,
                error = %e,
                "no comms to process"
            );
            return;
        }
    };

    if messages.is_empty() {
        return;
    }

    tracing::info!(
        dept = %dept.name,
        count = messages.len(),
        "processing comms messages"
    );

    // 2. Create domain entities for each message
    let cs = context_store(ctx);
    let ps = proposal_store(ctx);
    let mut shared_context_saved = false;
    let mut approved_follow_up_created = false;

    for msg in &messages {
        match msg.message_type {
            scanner::CommsType::Share => {
                let context = SharedContext {
                    id: Uuid::new_v4().to_string(),
                    project_id: project_id.to_string(),
                    source_department_id: dept_id.to_string(),
                    context_type: ContextType::Custom("comms-share".into()),
                    title: msg.title.clone(),
                    content: msg.content.clone(),
                    relevant_files: vec![],
                    created_at: Utc::now(),
                    consumed_by: vec![],
                };
                if let Err(e) = cs.save_context(&context).await {
                    tracing::error!(error = %e, "failed to save comms SharedContext");
                } else {
                    shared_context_saved = true;
                }
            }
            scanner::CommsType::Propose => {
                // Resolve target dept IDs
                let all_depts = department_store(ctx)
                    .list_departments(project_id)
                    .await
                    .unwrap_or_default();
                let target_ids: Vec<String> = msg
                    .targets
                    .iter()
                    .filter_map(|name| {
                        all_depts
                            .iter()
                            .find(|d| router::slugify(&d.name) == router::slugify(name))
                            .map(|d| d.id.clone())
                    })
                    .collect();

                let impact = match msg.impact {
                    scanner::CommsImpact::Low => Impact::Low,
                    scanner::CommsImpact::Medium => Impact::Medium,
                    scanner::CommsImpact::High => Impact::High,
                };
                let category = infer_proposal_category(&msg.title, &msg.content);

                let mut proposal = Proposal {
                    id: Uuid::new_v4().to_string(),
                    project_id: project_id.to_string(),
                    source_department_id: dept_id.to_string(),
                    source_agent_id: String::new(),
                    target_department_ids: target_ids,
                    title: msg.title.clone(),
                    description: msg.content.clone(),
                    reason: format!("Auto-generated from comms by {}", dept.name),
                    estimated_impact: impact.clone(),
                    proposal_kind: ProposalKind::Task,
                    category: category.clone(),
                    origin: ProposalOrigin::TaskCompletion,
                    confidence_score: 0.7,
                    risk_score: 0.0,
                    estimated_effort: EstimatedEffort::Small,
                    source_signals: vec![OpportunitySignal {
                        signal_type: "department_comms".to_string(),
                        severity: impact.clone(),
                        summary: msg.content.clone(),
                        origin: ProposalOrigin::TaskCompletion,
                        suggested_category: category,
                        metric_value: None,
                        threshold: None,
                        related_department_id: Some(dept_id.to_string()),
                        related_task_id: None,
                        related_proposal_id: None,
                    }],
                    execution_plan_summary: Some(
                        "Translate the department message into executable follow-up work."
                            .to_string(),
                    ),
                    suggested_task_count: 1,
                    requires_user_review: matches!(impact, Impact::High | Impact::Critical),
                    cli_enriched: false,
                    fingerprint: format!(
                        "comms:{}:{}:{}",
                        project_id,
                        dept_id,
                        msg.title.to_ascii_lowercase()
                    ),
                    status: ProposalStatus::Pending,
                    user_comment: None,
                    created_at: Utc::now(),
                    reviewed_at: None,
                };
                proposal.risk_score = calculate_risk_score(&proposal);
                if let Err(e) = ps.save_proposal(&proposal).await {
                    tracing::error!(error = %e, "failed to save comms Proposal");
                } else {
                    // Broadcast proposal:created
                    let ws_msg = serde_json::json!({
                        "type": "proposal:created",
                        "proposal": proposal,
                    });
                    let _ = ctx.ws_tx.send(ws_msg.to_string());

                    // Auto-approve based on autonomy level
                    let project_opt = project_store(ctx)
                        .get_project(project_id)
                        .await
                        .ok()
                        .flatten();
                    if let Some(project_data) = project_opt {
                        let autonomy = project_data.settings.autonomy_level;
                        let auto_flag = project_data.settings.auto_approve_proposals;
                        let risk =
                            crate::domain::project::proposal::calculate_risk_score(&proposal);
                        let threshold = project_data.settings.risk_score_threshold;
                        if risk > threshold {
                            tracing::info!(
                                proposal_id = %proposal.id,
                                risk = risk,
                                threshold = threshold,
                                "proposal held for review: risk score exceeds threshold"
                            );
                        } else if auto_flag || impact.should_auto_approve(autonomy) {
                            let comment = if auto_flag {
                                "Auto-approved by auto_approve_proposals setting".to_string()
                            } else {
                                format!("Auto-approved by autonomy policy (level {})", autonomy)
                            };
                            // Use ProposalService directly for auto-approval
                            let prop_svc =
                                crate::infrastructure::proposal_service::ProposalService::new(
                                    ctx.base_dir.clone(),
                                );
                            let approve_outcome = match prop_svc
                                .approve_proposal(
                                    project_id,
                                    &proposal.id,
                                    Some(comment),
                                    ctx.scheduler,
                                    ctx.learning,
                                )
                                .await
                            {
                                Ok(tasks) => {
                                    approved_follow_up_created =
                                        approved_follow_up_created || !tasks.is_empty();
                                    tracing::info!(
                                        proposal_id = %proposal.id,
                                        tasks = tasks.len(),
                                        "proposal auto-approved"
                                    );
                                    crate::infrastructure::autonomy_audit::AutonomyOutcome::Success
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        error = %e,
                                        "failed to auto-approve proposal"
                                    );
                                    crate::infrastructure::autonomy_audit::AutonomyOutcome::Failed
                                }
                            };
                            // Record autonomy audit for auto-approval
                            let impact_str = format!("{:?}", impact).to_lowercase();
                            let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                                id: Uuid::new_v4().to_string(),
                                project_id: project_id.to_string(),
                                timestamp: Utc::now(),
                                decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalAutoApproval {
                                    proposal_id: proposal.id.clone(),
                                    risk_score: risk,
                                    impact: impact_str,
                                },
                                autonomy_level: autonomy,
                                outcome: approve_outcome,
                            };
                            if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                                ctx.base_dir,
                                project_id,
                                &audit_decision,
                            )
                            .await
                            {
                                tracing::warn!(error = %e, "Failed to record autonomy audit for auto-approval");
                            }
                        }
                    }
                }
            }
            scanner::CommsType::Suggest => {
                let context = SharedContext {
                    id: Uuid::new_v4().to_string(),
                    project_id: project_id.to_string(),
                    source_department_id: dept_id.to_string(),
                    context_type: ContextType::Custom("self-improvement".into()),
                    title: msg.title.clone(),
                    content: msg.content.clone(),
                    relevant_files: vec![],
                    created_at: Utc::now(),
                    consumed_by: vec![],
                };
                if let Err(e) = cs.save_context(&context).await {
                    tracing::error!(error = %e, "failed to save comms suggest context");
                } else {
                    shared_context_saved = true;
                }
            }
        }
    }

    // 3. Route proposals to target departments
    if let Err(e) = router::route_messages(&root, &dept_slug, &messages).await {
        tracing::error!(error = %e, "failed to route comms proposals");
    }

    // 4. Archive processed messages
    match archiver::archive_messages(&root, &dept_slug, &messages).await {
        Ok(count) => {
            if count > 0 {
                tracing::info!(dept = %dept.name, archived = count, "comms archived");
            }
        }
        Err(e) => tracing::error!(error = %e, "failed to archive comms"),
    }

    if shared_context_saved {
        trigger_opportunity_scan(ctx, project_id, "comms_shared_context").await;
    }

    if approved_follow_up_created {
        trigger_opportunity_scan(ctx, project_id, "proposal_approved").await;
    }
}
