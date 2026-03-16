//! Learning module — extracts patterns from task episodes and updates
//! agent memory to improve future task execution.
//!
//! Key operations:
//! - `record_episode()` — save a task episode after completion
//! - `update_agent_memory()` — update an agent's memory from its episodes
//! - `extract_insights()` — detect patterns across episodes

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;
use chrono::Utc;
use uuid::Uuid;

use crate::adapters::outbound::persistence::episode_store::EpisodeStore;
use crate::domain::project::episode::*;
use crate::domain::project::task::TaskResult;

// ---------------------------------------------------------------------------
// LearningService
// ---------------------------------------------------------------------------

pub struct LearningService {
    store: EpisodeStore,
}

impl LearningService {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            store: EpisodeStore::new(base_dir),
        }
    }

    /// Record a task completion as an episode.
    pub async fn record_episode(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
        task_id: &str,
        task_title: &str,
        result: &TaskResult,
        duration_sec: u64,
        succeeded: bool,
    ) -> Result<Episode> {
        let outcome = if succeeded {
            EpisodeOutcome::Success {
                summary: result.summary.clone(),
            }
        } else {
            EpisodeOutcome::Failed {
                reason: result.summary.clone(),
            }
        };

        let episode = Episode {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            department_id: dept_id.to_string(),
            agent_id: agent_id.to_string(),
            task_id: task_id.to_string(),
            task_title: task_title.to_string(),
            outcome,
            files_changed: result.files_changed.clone(),
            duration_sec,
            created_at: Utc::now(),
            insights: vec![],
        };

        self.store.save_episode(&episode).await?;
        tracing::info!(
            episode_id = %episode.id,
            agent_id = %agent_id,
            succeeded = succeeded,
            "episode recorded"
        );

        // Update agent memory after recording
        if let Err(e) = self
            .update_agent_memory(project_id, dept_id, agent_id)
            .await
        {
            tracing::warn!(error = %e, "failed to update agent memory after episode");
        }

        // Check if we should extract insights
        let episodes = self.store.list_episodes(project_id, dept_id).await?;
        if episodes.len() % 5 == 0 {
            if let Err(e) = self.extract_insights(project_id, dept_id, &episodes).await {
                tracing::warn!(error = %e, "failed to extract insights");
            }
        }

        Ok(episode)
    }

    /// Update an agent's memory based on all its episodes.
    pub async fn update_agent_memory(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
    ) -> Result<AgentMemory> {
        let episodes = self
            .store
            .list_agent_episodes(project_id, dept_id, agent_id)
            .await?;

        let existing = self
            .store
            .get_memory(project_id, dept_id, agent_id)
            .await?
            .unwrap_or_else(|| AgentMemory {
                agent_id: agent_id.to_string(),
                project_id: project_id.to_string(),
                department_id: dept_id.to_string(),
                ..Default::default()
            });

        let total_completed = episodes.iter().filter(|ep| ep.outcome.is_success()).count() as u32;
        let total_failed = episodes.len() as u32 - total_completed;

        // Compute familiar files (most frequently changed)
        let mut file_freq: HashMap<String, u32> = HashMap::new();
        for ep in &episodes {
            for f in &ep.files_changed {
                *file_freq.entry(f.clone()).or_default() += 1;
            }
        }
        let mut file_pairs: Vec<_> = file_freq.into_iter().collect();
        file_pairs.sort_by(|a, b| b.1.cmp(&a.1));
        let familiar_files: Vec<String> = file_pairs.into_iter().take(20).map(|(f, _)| f).collect();

        // Build task summaries (last 10)
        let task_summaries: Vec<TaskSummary> = episodes
            .iter()
            .take(10)
            .map(|ep| TaskSummary {
                task_title: ep.task_title.clone(),
                outcome: if ep.outcome.is_success() {
                    "success".into()
                } else {
                    "failed".into()
                },
                files_changed: ep.files_changed.clone(),
                completed_at: ep.created_at,
            })
            .collect();

        let memory = AgentMemory {
            agent_id: agent_id.to_string(),
            project_id: project_id.to_string(),
            department_id: dept_id.to_string(),
            conventions: existing.conventions,
            familiar_files,
            task_summaries,
            preferred_approaches: existing.preferred_approaches,
            total_completed,
            total_failed,
            updated_at: Some(Utc::now()),
        };

        self.store.save_memory(&memory).await?;
        Ok(memory)
    }

    /// Extract learning insights from a batch of episodes.
    pub async fn extract_insights(
        &self,
        project_id: &str,
        dept_id: &str,
        episodes: &[Episode],
    ) -> Result<Vec<LearningInsight>> {
        let mut insights = Vec::new();

        // 1. Detect failure patterns — files that appear in failed episodes
        let mut failure_files: HashMap<String, u32> = HashMap::new();
        for ep in episodes.iter().filter(|ep| !ep.outcome.is_success()) {
            for f in &ep.files_changed {
                *failure_files.entry(f.clone()).or_default() += 1;
            }
        }
        for (file, count) in &failure_files {
            if *count >= 2 {
                insights.push(LearningInsight {
                    id: Uuid::new_v4().to_string(),
                    project_id: project_id.to_string(),
                    department_id: dept_id.to_string(),
                    insight_type: InsightType::FailurePattern,
                    description: format!(
                        "File '{}' appeared in {} failed tasks — may need special attention",
                        file, count
                    ),
                    evidence_count: *count,
                    created_at: Utc::now(),
                });
            }
        }

        // 2. Detect file hotspots — files changed very frequently
        let mut all_files: HashMap<String, u32> = HashMap::new();
        for ep in episodes {
            for f in &ep.files_changed {
                *all_files.entry(f.clone()).or_default() += 1;
            }
        }
        for (file, count) in &all_files {
            if *count >= 5 {
                insights.push(LearningInsight {
                    id: Uuid::new_v4().to_string(),
                    project_id: project_id.to_string(),
                    department_id: dept_id.to_string(),
                    insight_type: InsightType::FileHotspot,
                    description: format!(
                        "File '{}' was changed {} times — consider refactoring or splitting",
                        file, count
                    ),
                    evidence_count: *count,
                    created_at: Utc::now(),
                });
            }
        }

        // 3. Detect duration anomalies
        if episodes.len() >= 3 {
            let durations: Vec<u64> = episodes.iter().map(|ep| ep.duration_sec).collect();
            let avg = durations.iter().sum::<u64>() / durations.len() as u64;
            for ep in episodes {
                if ep.duration_sec > avg * 3 && ep.duration_sec > 300 {
                    insights.push(LearningInsight {
                        id: Uuid::new_v4().to_string(),
                        project_id: project_id.to_string(),
                        department_id: dept_id.to_string(),
                        insight_type: InsightType::DurationAnomaly,
                        description: format!(
                            "Task '{}' took {}s (avg: {}s) — unusually long",
                            ep.task_title, ep.duration_sec, avg
                        ),
                        evidence_count: 1,
                        created_at: Utc::now(),
                    });
                }
            }
        }

        // Save insights
        for insight in &insights {
            self.store.save_insight(insight).await?;
        }

        if !insights.is_empty() {
            tracing::info!(
                project_id = %project_id,
                dept_id = %dept_id,
                count = insights.len(),
                "learning insights extracted"
            );
        }

        Ok(insights)
    }

    /// Get all episodes for a department.
    pub async fn list_episodes(&self, project_id: &str, dept_id: &str) -> Result<Vec<Episode>> {
        self.store.list_episodes(project_id, dept_id).await
    }

    /// Get agent memory.
    pub async fn get_agent_memory(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
    ) -> Result<Option<AgentMemory>> {
        self.store.get_memory(project_id, dept_id, agent_id).await
    }

    /// Get learning insights for a project.
    pub async fn list_insights(&self, project_id: &str) -> Result<Vec<LearningInsight>> {
        self.store.list_insights(project_id).await
    }

    /// Get learning stats for a department.
    pub async fn get_learning_stats(
        &self,
        project_id: &str,
        dept_id: &str,
    ) -> Result<LearningStats> {
        let episodes = self.store.list_episodes(project_id, dept_id).await?;
        let total = episodes.len() as u32;
        let successes = episodes.iter().filter(|e| e.outcome.is_success()).count() as u32;
        let failures = total - successes;
        let success_rate = if total > 0 {
            (successes as f64 / total as f64) * 100.0
        } else {
            0.0
        };

        let avg_duration = if total > 0 {
            episodes.iter().map(|e| e.duration_sec).sum::<u64>() / total as u64
        } else {
            0
        };

        let insights = self.store.list_insights(project_id).await?;
        let dept_insights: Vec<_> = insights
            .into_iter()
            .filter(|i| i.department_id == dept_id)
            .collect();

        Ok(LearningStats {
            total_episodes: total,
            successes,
            failures,
            success_rate,
            avg_duration_sec: avg_duration,
            insights_count: dept_insights.len() as u32,
        })
    }
}

// ---------------------------------------------------------------------------
// LearningStats
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, serde::Serialize)]
pub struct LearningStats {
    pub total_episodes: u32,
    pub successes: u32,
    pub failures: u32,
    pub success_rate: f64,
    pub avg_duration_sec: u64,
    pub insights_count: u32,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::task::TaskResult;

    fn make_result(summary: &str, files: Vec<String>) -> TaskResult {
        TaskResult {
            summary: summary.to_string(),
            files_changed: files,
            stdout_excerpt: None,
            duration_sec: 60,
        }
    }

    #[tokio::test]
    async fn record_and_list_episodes() {
        let tmp = tempfile::tempdir().unwrap();
        let svc = LearningService::new(tmp.path().to_path_buf());

        let result = make_result("Fixed the bug", vec!["src/main.rs".into()]);
        let ep = svc
            .record_episode(
                "proj-1", "dept-1", "agent-1", "task-1", "Fix bug", &result, 120, true,
            )
            .await
            .unwrap();

        assert!(ep.outcome.is_success());

        let episodes = svc.list_episodes("proj-1", "dept-1").await.unwrap();
        assert_eq!(episodes.len(), 1);
    }

    #[tokio::test]
    async fn agent_memory_updated_after_episode() {
        let tmp = tempfile::tempdir().unwrap();
        let svc = LearningService::new(tmp.path().to_path_buf());

        let result = make_result("done", vec!["src/lib.rs".into()]);
        svc.record_episode(
            "proj-1", "dept-1", "agent-1", "task-1", "Task A", &result, 60, true,
        )
        .await
        .unwrap();
        svc.record_episode(
            "proj-1", "dept-1", "agent-1", "task-2", "Task B", &result, 90, false,
        )
        .await
        .unwrap();

        let mem = svc
            .get_agent_memory("proj-1", "dept-1", "agent-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mem.total_completed, 1);
        assert_eq!(mem.total_failed, 1);
        assert!(mem.familiar_files.contains(&"src/lib.rs".to_string()));
    }

    #[tokio::test]
    async fn learning_stats() {
        let tmp = tempfile::tempdir().unwrap();
        let svc = LearningService::new(tmp.path().to_path_buf());

        let result = make_result("ok", vec![]);
        for i in 0..3 {
            svc.record_episode(
                "proj-1",
                "dept-1",
                "agent-1",
                &format!("task-{i}"),
                &format!("Task {i}"),
                &result,
                100,
                i < 2,
            )
            .await
            .unwrap();
        }

        let stats = svc.get_learning_stats("proj-1", "dept-1").await.unwrap();
        assert_eq!(stats.total_episodes, 3);
        assert_eq!(stats.successes, 2);
        assert_eq!(stats.failures, 1);
        assert!(stats.success_rate > 60.0);
    }

    #[tokio::test]
    async fn extract_insights_failure_pattern() {
        let tmp = tempfile::tempdir().unwrap();
        let svc = LearningService::new(tmp.path().to_path_buf());

        let result = make_result("fail", vec!["src/buggy.rs".into()]);
        // Record 5 failures so insight extraction triggers
        for i in 0..5 {
            svc.record_episode(
                "proj-1",
                "dept-1",
                "agent-1",
                &format!("task-{i}"),
                &format!("Failing task {i}"),
                &result,
                60,
                false,
            )
            .await
            .unwrap();
        }

        let insights = svc.list_insights("proj-1").await.unwrap();
        assert!(!insights.is_empty());
        // Should have a failure pattern for src/buggy.rs
        let failure_patterns: Vec<_> = insights
            .iter()
            .filter(|i| i.insight_type == InsightType::FailurePattern)
            .collect();
        assert!(!failure_patterns.is_empty());
    }
}
