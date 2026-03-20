//! Builds a project direction graph with per-node health assessments and
//! future expansion predictions from persisted episodes, tasks, agents,
//! and cross-department shared contexts.
//!
//! Lives in `infrastructure` because it reads from persistence stores
//! (adapters layer). Same pattern as `learning_service.rs`.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use chrono::{Duration, Utc};

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, episode_store::EpisodeStore,
    project_store::ProjectStore, shared_context_store::SharedContextStore, task_store::TaskStore,
};
use crate::domain::project::direction_graph::*;
use crate::domain::project::entities::*;
use crate::domain::project::episode::Episode;
use crate::domain::project::task::TaskStatus;

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Build the full direction graph for a project.
pub async fn build_project_graph(
    project_id: &str,
    base_dir: &Path,
) -> Result<ProjectDirectionGraph> {
    let project_store = ProjectStore::new(base_dir.to_path_buf());
    let dept_store = DepartmentStore::new(base_dir.to_path_buf());
    let agent_store = AgentStore::new(base_dir.to_path_buf());
    let task_store = TaskStore::new(base_dir.to_path_buf());
    let episode_store = EpisodeStore::new(base_dir.to_path_buf());
    let context_store = SharedContextStore::new(base_dir.to_path_buf());

    // 1. Load project
    let project = project_store
        .get_project(project_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("project not found: {project_id}"))?;

    // 2. Load departments + agents + episodes + tasks per department
    let departments = dept_store.list_departments(project_id).await?;

    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut edges: Vec<GraphEdge> = Vec::new();
    let mut dept_assessments: Vec<NodeAssessment> = Vec::new();
    let mut dept_stats: Vec<DepartmentStats> = Vec::new();

    // Project node
    let project_node_id = format!("project-{}", project.id);

    for dept in &departments {
        let agents = agent_store.list_agents(project_id, &dept.id).await?;
        let episodes = episode_store.list_episodes(project_id, &dept.id).await?;
        let tasks = task_store.list_tasks(project_id, &dept.id).await?;

        // Compute department assessment from episodes
        let dept_assessment = compute_assessment(&episodes);
        dept_assessments.push(dept_assessment.clone());

        let dept_node_id = format!("dept-{}", dept.id);

        // Department node
        let mut dept_meta = HashMap::new();
        dept_meta.insert("category".into(), dept.category.to_string());
        dept_meta.insert("workdir".into(), dept.workdir.display().to_string());
        dept_meta.insert("agent_count".into(), agents.len().to_string());
        let active_tasks = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Running || t.status == TaskStatus::Queued)
            .count();
        dept_meta.insert("active_tasks".into(), active_tasks.to_string());

        nodes.push(GraphNode {
            id: dept_node_id.clone(),
            label: dept.name.clone(),
            node_type: GraphNodeType::Department,
            assessment: dept_assessment,
            metadata: dept_meta,
        });

        // Hierarchy edge: project → department
        edges.push(GraphEdge {
            id: format!("edge-{}-{}", project_node_id, dept_node_id),
            source: project_node_id.clone(),
            target: dept_node_id.clone(),
            edge_type: GraphEdgeType::Hierarchy,
            weight: 1.0,
            label: None,
        });

        // Agent nodes + edges
        for agent in &agents {
            let agent_episodes: Vec<&Episode> =
                episodes.iter().filter(|e| e.agent_id == agent.id).collect();
            let agent_assessment = compute_assessment_from_refs(&agent_episodes);

            let agent_node_id = format!("agent-{}", agent.id);

            let mut agent_meta = HashMap::new();
            agent_meta.insert("agent_type".into(), agent.agent_type.to_string());
            agent_meta.insert("role".into(), agent.role.name.clone());
            agent_meta.insert("is_active".into(), agent.is_active.to_string());
            if let Some(ref model) = agent.model_override {
                agent_meta.insert("model_override".into(), model.clone());
            }

            nodes.push(GraphNode {
                id: agent_node_id.clone(),
                label: agent.name.clone(),
                node_type: GraphNodeType::Agent,
                assessment: agent_assessment,
                metadata: agent_meta,
            });

            // Hierarchy edge: department → agent
            edges.push(GraphEdge {
                id: format!("edge-{}-{}", dept_node_id, agent_node_id),
                source: dept_node_id.clone(),
                target: agent_node_id.clone(),
                edge_type: GraphEdgeType::Hierarchy,
                weight: 1.0,
                label: None,
            });
        }

        dept_stats.push(DepartmentStats {
            id: dept.id.clone(),
            category: dept.category.clone(),
            agent_count: agents.len() as u32,
            max_agents: dept.settings.max_agents,
            active_tasks: active_tasks as u32,
            total_episodes: episodes.len() as u32,
            assessment: nodes
                .iter()
                .find(|n| n.id == dept_node_id)
                .map(|n| n.assessment.clone())
                .unwrap_or_default(),
        });
    }

    // 3. Cross-department context sharing edges
    let contexts = context_store.list_contexts(project_id).await?;
    let mut context_counts: HashMap<(String, String), u32> = HashMap::new();
    for ctx in &contexts {
        for consumer in &ctx.consumed_by {
            let key = (ctx.source_department_id.clone(), consumer.clone());
            *context_counts.entry(key).or_insert(0) += 1;
        }
    }
    for ((src, tgt), count) in &context_counts {
        edges.push(GraphEdge {
            id: format!("ctx-{src}-{tgt}"),
            source: format!("dept-{src}"),
            target: format!("dept-{tgt}"),
            edge_type: GraphEdgeType::ContextSharing,
            weight: *count as f64,
            label: Some(format!("{count} contexts shared")),
        });
    }

    // 4. Overall project assessment (aggregate of departments)
    let overall_assessment = aggregate_assessments(&dept_assessments);

    // Project node
    let mut project_meta = HashMap::new();
    project_meta.insert("department_count".into(), departments.len().to_string());
    nodes.insert(
        0,
        GraphNode {
            id: project_node_id,
            label: project.name.clone(),
            node_type: GraphNodeType::Project,
            assessment: overall_assessment.clone(),
            metadata: project_meta,
        },
    );

    // 5. Expansion predictions
    let existing_categories: HashSet<String> =
        departments.iter().map(|d| d.category.to_string()).collect();
    let predictions = predict_expansions(&dept_stats, &context_counts, &existing_categories);

    Ok(ProjectDirectionGraph {
        project_id: project_id.to_string(),
        project_name: project.name,
        nodes,
        edges,
        predictions,
        overall_assessment,
        computed_at: Utc::now(),
    })
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

struct DepartmentStats {
    id: String,
    category: DepartmentCategory,
    agent_count: u32,
    max_agents: u32,
    active_tasks: u32,
    total_episodes: u32,
    assessment: NodeAssessment,
}

fn compute_assessment(episodes: &[Episode]) -> NodeAssessment {
    let refs: Vec<&Episode> = episodes.iter().collect();
    compute_assessment_from_refs(&refs)
}

fn compute_assessment_from_refs(episodes: &[&Episode]) -> NodeAssessment {
    if episodes.is_empty() {
        return NodeAssessment {
            risks: vec!["No task history yet".into()],
            ..Default::default()
        };
    }

    let total = episodes.len() as f64;
    let successes = episodes.iter().filter(|e| e.outcome.is_success()).count() as f64;
    let failures = total - successes;
    let success_rate = if total > 0.0 { successes / total } else { 0.0 };

    // Velocity: tasks per day in last 7 days
    let now = Utc::now();
    let week_ago = now - Duration::days(7);
    let prev_week_start = week_ago - Duration::days(7);
    let recent = episodes.iter().filter(|e| e.created_at >= week_ago).count() as f64;
    let previous = episodes
        .iter()
        .filter(|e| e.created_at >= prev_week_start && e.created_at < week_ago)
        .count() as f64;
    let velocity = recent / 7.0;

    // Trend
    let trend = if previous == 0.0 && recent > 0.0 {
        TrendDirection::Up
    } else if previous > 0.0 {
        let ratio = recent / previous;
        if ratio > 1.1 {
            TrendDirection::Up
        } else if ratio < 0.9 {
            TrendDirection::Down
        } else {
            TrendDirection::Stable
        }
    } else {
        TrendDirection::Stable
    };

    // Health score: success_rate 40% + velocity 30% + trend 30%
    let success_component = success_rate * 40.0;
    let velocity_component = (velocity.min(5.0) / 5.0) * 30.0; // cap at 5/day
    let trend_component = match trend {
        TrendDirection::Up => 30.0,
        TrendDirection::Stable => 20.0,
        TrendDirection::Down => 5.0,
    };
    let health_score = (success_component + velocity_component + trend_component).min(100.0);

    // Strengths
    let mut strengths = Vec::new();
    if success_rate >= 0.8 {
        strengths.push("High success rate".into());
    }
    if velocity >= 1.0 {
        strengths.push(format!("Active: {velocity:.1} tasks/day"));
    }
    if matches!(trend, TrendDirection::Up) {
        strengths.push("Increasing momentum".into());
    }

    // Risks
    let mut risks = Vec::new();
    if success_rate < 0.5 && total >= 3.0 {
        risks.push(format!("Low success rate ({:.0}%)", success_rate * 100.0));
    }
    if matches!(trend, TrendDirection::Down) {
        risks.push("Declining velocity".into());
    }
    if velocity < 0.1 && total >= 3.0 {
        risks.push("Near-zero activity in last 7 days".into());
    }
    // Check for recurring failures
    let recent_failures = episodes
        .iter()
        .rev()
        .take(3)
        .filter(|e| !e.outcome.is_success())
        .count();
    if recent_failures >= 2 {
        risks.push("Consecutive recent failures".into());
    }

    NodeAssessment {
        health_score,
        velocity,
        trend,
        strengths,
        risks,
        success_rate,
        total_completed: successes as u32,
        total_failed: failures as u32,
    }
}

fn aggregate_assessments(assessments: &[NodeAssessment]) -> NodeAssessment {
    if assessments.is_empty() {
        return NodeAssessment::default();
    }
    let n = assessments.len() as f64;
    let avg_health = assessments.iter().map(|a| a.health_score).sum::<f64>() / n;
    let avg_velocity = assessments.iter().map(|a| a.velocity).sum::<f64>() / n;
    let total_completed: u32 = assessments.iter().map(|a| a.total_completed).sum();
    let total_failed: u32 = assessments.iter().map(|a| a.total_failed).sum();
    let total = total_completed + total_failed;
    let success_rate = if total > 0 {
        total_completed as f64 / total as f64
    } else {
        0.0
    };

    // Overall trend: majority vote
    let up_count = assessments
        .iter()
        .filter(|a| a.trend == TrendDirection::Up)
        .count();
    let down_count = assessments
        .iter()
        .filter(|a| a.trend == TrendDirection::Down)
        .count();
    let trend = if up_count > down_count {
        TrendDirection::Up
    } else if down_count > up_count {
        TrendDirection::Down
    } else {
        TrendDirection::Stable
    };

    // Aggregate strengths/risks from departments
    let mut strengths = Vec::new();
    let mut risks = Vec::new();
    for a in assessments {
        strengths.extend(a.strengths.clone());
        risks.extend(a.risks.clone());
    }
    // Deduplicate
    strengths.sort();
    strengths.dedup();
    risks.sort();
    risks.dedup();

    NodeAssessment {
        health_score: avg_health,
        velocity: avg_velocity,
        trend,
        strengths,
        risks,
        success_rate,
        total_completed,
        total_failed,
    }
}

// ---------------------------------------------------------------------------
// Expansion predictions
// ---------------------------------------------------------------------------

fn predict_expansions(
    dept_stats: &[DepartmentStats],
    context_counts: &HashMap<(String, String), u32>,
    existing_categories: &HashSet<String>,
) -> Vec<ExpansionPrediction> {
    let mut predictions = Vec::new();

    if dept_stats.is_empty() {
        return predictions;
    }

    // 1. Overloaded departments → suggest adding more agents
    let avg_velocity: f64 = dept_stats
        .iter()
        .map(|d| d.assessment.velocity)
        .sum::<f64>()
        / dept_stats.len() as f64;
    for ds in dept_stats {
        if ds.assessment.velocity > avg_velocity * 1.5
            && ds.agent_count >= ds.max_agents
            && ds.total_episodes >= 5
        {
            predictions.push(ExpansionPrediction {
                direction: format!("Scale {} department", ds.category),
                confidence: (ds.assessment.velocity / (avg_velocity * 2.0)).min(0.9),
                reasoning: format!(
                    "{} is running at {:.1} tasks/day (avg {:.1}) with max agents ({}). Consider increasing capacity.",
                    ds.category, ds.assessment.velocity, avg_velocity, ds.max_agents
                ),
                impact: PredictionImpact::High,
                suggested_category: Some(ds.category.clone()),
                estimated_agents_needed: (ds.max_agents / 2).max(1),
            });
        }
    }

    // 2. High failure rate → suggest QA department
    if !existing_categories.contains("qa") {
        let total_failures: u32 = dept_stats.iter().map(|d| d.assessment.total_failed).sum();
        let total_completed: u32 = dept_stats
            .iter()
            .map(|d| d.assessment.total_completed)
            .sum();
        let total = total_failures + total_completed;
        if total >= 5 {
            let failure_rate = total_failures as f64 / total as f64;
            if failure_rate > 0.3 {
                predictions.push(ExpansionPrediction {
                    direction: "Add QA department".into(),
                    confidence: (failure_rate * 0.8).min(0.9),
                    reasoning: format!(
                        "Overall failure rate is {:.0}% ({} failures out of {} tasks). A dedicated QA team could reduce defects.",
                        failure_rate * 100.0, total_failures, total
                    ),
                    impact: PredictionImpact::High,
                    suggested_category: Some(DepartmentCategory::Qa),
                    estimated_agents_needed: 1,
                });
            }
        }
    }

    // 3. Heavy cross-department communication → suggest intermediary
    let total_context_flow: u32 = context_counts.values().sum();
    if total_context_flow > 10 {
        // Find the most active pair
        if let Some(((src, tgt), count)) = context_counts.iter().max_by_key(|(_, c)| *c) {
            if *count >= 5 {
                predictions.push(ExpansionPrediction {
                    direction: format!("Create integration team between dept-{src} and dept-{tgt}"),
                    confidence: (*count as f64 / 20.0).min(0.8),
                    reasoning: format!(
                        "{count} contexts shared between departments. An integration team could streamline coordination."
                    ),
                    impact: PredictionImpact::Medium,
                    suggested_category: None,
                    estimated_agents_needed: 1,
                });
            }
        }
    }

    // 4. Missing typical categories for a full-stack project
    let has_backend = existing_categories.contains("backend");
    let has_frontend = existing_categories.contains("frontend");
    if has_backend && has_frontend {
        // Full-stack project — suggest common missing pieces
        let suggestions: Vec<(&str, DepartmentCategory, &str)> = vec![
            (
                "devops",
                DepartmentCategory::DevOps,
                "No DevOps department for CI/CD and infrastructure management",
            ),
            (
                "qa",
                DepartmentCategory::Qa,
                "No QA department for systematic testing",
            ),
            (
                "design",
                DepartmentCategory::Design,
                "No design department for UI/UX consistency",
            ),
        ];
        for (cat_str, cat, reason) in suggestions {
            if !existing_categories.contains(cat_str) {
                // Only suggest if not already predicted
                let already_predicted = predictions
                    .iter()
                    .any(|p| p.suggested_category.as_ref() == Some(&cat));
                if !already_predicted {
                    predictions.push(ExpansionPrediction {
                        direction: format!("Add {} department", cat),
                        confidence: 0.35,
                        reasoning: reason.into(),
                        impact: PredictionImpact::Low,
                        suggested_category: Some(cat),
                        estimated_agents_needed: 1,
                    });
                }
            }
        }
    }

    // 5. Declining departments → suggest re-evaluation
    for ds in dept_stats {
        if ds.assessment.trend == TrendDirection::Down
            && ds.total_episodes >= 5
            && ds.assessment.success_rate < 0.4
        {
            predictions.push(ExpansionPrediction {
                direction: format!("Re-evaluate {} department strategy", ds.category),
                confidence: 0.6,
                reasoning: format!(
                    "{} department shows declining velocity with {:.0}% success rate. Consider restructuring or re-assigning agents.",
                    ds.category,
                    ds.assessment.success_rate * 100.0
                ),
                impact: PredictionImpact::Medium,
                suggested_category: Some(ds.category.clone()),
                estimated_agents_needed: 0,
            });
        }
    }

    // Sort by confidence descending
    predictions.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Only show predictions above threshold
    predictions.retain(|p| p.confidence >= 0.3);

    predictions
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::episode::EpisodeOutcome;
    use chrono::Utc;

    fn make_episode(success: bool, days_ago: i64) -> Episode {
        Episode {
            id: uuid::Uuid::new_v4().to_string(),
            project_id: "p1".into(),
            department_id: "d1".into(),
            agent_id: "a1".into(),
            task_id: "t1".into(),
            task_title: "Task".into(),
            outcome: if success {
                EpisodeOutcome::Success {
                    summary: "ok".into(),
                }
            } else {
                EpisodeOutcome::Failed {
                    reason: "err".into(),
                }
            },
            files_changed: vec!["src/lib.rs".into()],
            duration_sec: 60,
            created_at: Utc::now() - Duration::days(days_ago),
            insights: vec![],
            trajectory: vec![],
            patch_accepted: None,
            feedback_reason: None,
            reviewer_decision: None,
            task_category: None,
        }
    }

    #[test]
    fn assessment_empty_episodes() {
        let a = compute_assessment(&[]);
        assert_eq!(a.health_score, 0.0);
        assert_eq!(a.total_completed, 0);
        assert!(!a.risks.is_empty()); // "No task history yet"
    }

    #[test]
    fn assessment_all_successes() {
        let eps: Vec<Episode> = (0..5).map(|i| make_episode(true, i)).collect();
        let a = compute_assessment(&eps);
        assert_eq!(a.success_rate, 1.0);
        assert_eq!(a.total_completed, 5);
        assert_eq!(a.total_failed, 0);
        assert!(a.health_score > 50.0);
        assert!(a.strengths.iter().any(|s| s.contains("success rate")));
    }

    #[test]
    fn assessment_mixed_results() {
        let mut eps: Vec<Episode> = (0..3).map(|i| make_episode(true, i)).collect();
        eps.extend((3..6).map(|i| make_episode(false, i)));
        let a = compute_assessment(&eps);
        assert!((a.success_rate - 0.5).abs() < 0.01);
        assert_eq!(a.total_completed, 3);
        assert_eq!(a.total_failed, 3);
    }

    #[test]
    fn assessment_trend_up() {
        // 5 recent episodes (last 7 days) vs 1 old
        let mut eps: Vec<Episode> = (0..5).map(|i| make_episode(true, i)).collect();
        eps.push(make_episode(true, 10));
        let a = compute_assessment(&eps);
        assert_eq!(a.trend, TrendDirection::Up);
    }

    #[test]
    fn predict_qa_for_high_failures() {
        let dept_stats = vec![DepartmentStats {
            id: "d1".into(),
            category: DepartmentCategory::Backend,
            agent_count: 2,
            max_agents: 5,
            active_tasks: 1,
            total_episodes: 10,
            assessment: NodeAssessment {
                total_completed: 3,
                total_failed: 7,
                success_rate: 0.3,
                ..Default::default()
            },
        }];
        let existing: HashSet<String> = ["backend".into()].into();
        let preds = predict_expansions(&dept_stats, &HashMap::new(), &existing);
        assert!(preds.iter().any(|p| p.direction.contains("QA")));
    }

    #[test]
    fn predict_missing_categories() {
        let dept_stats = vec![
            DepartmentStats {
                id: "d1".into(),
                category: DepartmentCategory::Backend,
                agent_count: 2,
                max_agents: 5,
                active_tasks: 0,
                total_episodes: 0,
                assessment: NodeAssessment::default(),
            },
            DepartmentStats {
                id: "d2".into(),
                category: DepartmentCategory::Frontend,
                agent_count: 1,
                max_agents: 5,
                active_tasks: 0,
                total_episodes: 0,
                assessment: NodeAssessment::default(),
            },
        ];
        let existing: HashSet<String> = ["backend".into(), "frontend".into()].into();
        let preds = predict_expansions(&dept_stats, &HashMap::new(), &existing);
        assert!(preds.iter().any(|p| p.direction.contains("devops")));
    }
}
