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
use crate::domain::project::agent_profile::AgentProfile;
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
        task_category: Option<&str>,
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
            trajectory: result.trajectory.clone(),
            patch_accepted: None,
            feedback_reason: None,
            reviewer_decision: None,
            task_category: task_category.map(|s| s.to_string()),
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

        // Trigger incremental code indexing if files were changed
        if !episode.files_changed.is_empty() {
            tokio::spawn(async move {
                let result = tokio::process::Command::new("uv")
                    .args([
                        "run",
                        "--project",
                        "rag-engine",
                        "rag-engine/cli.py",
                        "ingest",
                        "--domain",
                        "code",
                    ])
                    .output()
                    .await;
                match result {
                    Ok(output) if output.status.success() => {
                        tracing::debug!("incremental code indexing completed");
                    }
                    Ok(output) => {
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        tracing::debug!(stderr = %stderr, "code indexing returned non-zero");
                    }
                    Err(e) => {
                        tracing::debug!(error = %e, "failed to run code indexing");
                    }
                }
            });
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

        let _existing = self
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

        // Extract conventions from episodes
        let conventions = Self::extract_conventions(&episodes);

        // Derive preferred approaches from successful episodes
        let preferred_approaches = Self::derive_preferred_approaches(&episodes);

        let memory = AgentMemory {
            agent_id: agent_id.to_string(),
            project_id: project_id.to_string(),
            department_id: dept_id.to_string(),
            conventions,
            familiar_files,
            task_summaries,
            preferred_approaches,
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

        // 4. Cross-department correlation analysis
        // Load all project episodes across departments for cross-dept insights
        let all_project_episodes = self
            .store
            .list_all_project_episodes(project_id)
            .await
            .unwrap_or_default();
        if all_project_episodes.len() >= 5 {
            let cross_insights = self
                .extract_cross_department_insights(project_id, &all_project_episodes)
                .await;
            insights.extend(cross_insights);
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

    /// Extract coding conventions from episode patterns.
    fn extract_conventions(episodes: &[Episode]) -> Vec<Convention> {
        let mut conventions = Vec::new();

        // Convention: frequently modified file patterns in failed tasks
        let mut failure_files: HashMap<String, u32> = HashMap::new();
        for ep in episodes.iter().filter(|e| !e.outcome.is_success()) {
            for f in &ep.files_changed {
                *failure_files.entry(f.clone()).or_default() += 1;
            }
        }
        for (file, count) in &failure_files {
            if *count >= 2 {
                conventions.push(Convention {
                    pattern: file.clone(),
                    description: format!(
                        "Frequently fails when modifying this file ({} failures)",
                        count
                    ),
                    frequency: *count,
                });
            }
        }

        // Convention: commonly modified file groups (files that change together)
        let mut cooccurrence: HashMap<(String, String), u32> = HashMap::new();
        for ep in episodes.iter().filter(|e| e.files_changed.len() >= 2) {
            let files = &ep.files_changed;
            for i in 0..files.len().min(5) {
                for j in (i + 1)..files.len().min(5) {
                    let pair = if files[i] < files[j] {
                        (files[i].clone(), files[j].clone())
                    } else {
                        (files[j].clone(), files[i].clone())
                    };
                    *cooccurrence.entry(pair).or_default() += 1;
                }
            }
        }
        for ((a, b), count) in &cooccurrence {
            if *count >= 3 {
                conventions.push(Convention {
                    pattern: format!("{} + {}", a, b),
                    description: format!(
                        "These files are often modified together ({} times)",
                        count
                    ),
                    frequency: *count,
                });
            }
        }

        // Categorical conventions: file extension patterns
        let mut ext_stats: HashMap<String, (u32, u32)> = HashMap::new(); // (success, fail)
        for ep in episodes {
            for f in &ep.files_changed {
                let ext = f.rsplit('.').next().unwrap_or("").to_lowercase();
                if ext.is_empty() {
                    continue;
                }
                let entry = ext_stats.entry(ext).or_insert((0, 0));
                if ep.outcome.is_success() {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        for (ext, (success, fail)) in &ext_stats {
            let total = success + fail;
            if total < 3 {
                continue;
            }
            let rate = (*success as f64 / total as f64) * 100.0;
            if rate <= 40.0 {
                conventions.push(Convention {
                    pattern: format!("*.{}", ext),
                    description: format!(
                        "{} files — risky, {:.0}% success rate ({}/{})",
                        ext, rate, success, total
                    ),
                    frequency: total,
                });
            } else if rate >= 80.0 {
                conventions.push(Convention {
                    pattern: format!("*.{}", ext),
                    description: format!(
                        "{} files — reliable, {:.0}% success rate ({}/{})",
                        ext, rate, success, total
                    ),
                    frequency: total,
                });
            }
        }

        // Categorical conventions: directory patterns
        let mut dir_stats: HashMap<String, (u32, u32)> = HashMap::new();
        for ep in episodes {
            for f in &ep.files_changed {
                if let Some(dir) = f.rsplit_once('/').map(|(d, _)| d.to_string()) {
                    let entry = dir_stats.entry(dir).or_insert((0, 0));
                    if ep.outcome.is_success() {
                        entry.0 += 1;
                    } else {
                        entry.1 += 1;
                    }
                }
            }
        }
        for (dir, (success, fail)) in &dir_stats {
            let total = success + fail;
            if total < 3 {
                continue;
            }
            let rate = (*success as f64 / total as f64) * 100.0;
            if rate <= 40.0 {
                conventions.push(Convention {
                    pattern: format!("{}/", dir),
                    description: format!(
                        "directory '{}' — risky, {:.0}% success rate ({}/{})",
                        dir, rate, success, total
                    ),
                    frequency: total,
                });
            } else if rate >= 80.0 {
                conventions.push(Convention {
                    pattern: format!("{}/", dir),
                    description: format!(
                        "directory '{}' — reliable, {:.0}% success rate ({}/{})",
                        dir, rate, success, total
                    ),
                    frequency: total,
                });
            }
        }

        // Keep top 10 conventions by frequency
        conventions.sort_by(|a, b| b.frequency.cmp(&a.frequency));
        conventions.truncate(10);
        conventions
    }

    /// Derive preferred approaches from successful episodes.
    fn derive_preferred_approaches(episodes: &[Episode]) -> Vec<String> {
        let mut approaches = Vec::new();
        let success_episodes: Vec<_> = episodes.iter().filter(|e| e.outcome.is_success()).collect();

        if success_episodes.is_empty() {
            return approaches;
        }

        // Check if test files are commonly included in successful tasks
        let test_file_patterns = ["test", "spec", "_test.", ".test."];
        let tasks_with_tests = success_episodes
            .iter()
            .filter(|ep| {
                ep.files_changed.iter().any(|f| {
                    let lower = f.to_ascii_lowercase();
                    test_file_patterns.iter().any(|p| lower.contains(p))
                })
            })
            .count();
        let test_ratio = tasks_with_tests as f64 / success_episodes.len() as f64;
        if test_ratio > 0.5 {
            approaches
                .push("test-first approach — most successful tasks include test files".to_string());
        }

        // Check for small-change pattern (fewer files = more successful)
        let avg_files = success_episodes
            .iter()
            .map(|e| e.files_changed.len())
            .sum::<usize>() as f64
            / success_episodes.len() as f64;
        if avg_files <= 3.0 && success_episodes.len() >= 3 {
            approaches.push(format!(
                "small focused changes — successful tasks average {:.1} files",
                avg_files
            ));
        }

        // Check for fast execution pattern
        let avg_duration = success_episodes.iter().map(|e| e.duration_sec).sum::<u64>() as f64
            / success_episodes.len() as f64;
        if avg_duration < 120.0 && success_episodes.len() >= 3 {
            approaches.push(format!(
                "quick iterations — successful tasks average {:.0}s",
                avg_duration
            ));
        }

        approaches.truncate(5);
        approaches
    }

    /// Extract cross-department insights from all departments in a project.
    async fn extract_cross_department_insights(
        &self,
        project_id: &str,
        all_episodes: &[Episode],
    ) -> Vec<LearningInsight> {
        let mut insights = Vec::new();

        // Group episodes by department and sort by time
        let mut dept_episodes: HashMap<&str, Vec<&Episode>> = HashMap::new();
        for ep in all_episodes {
            dept_episodes
                .entry(ep.department_id.as_str())
                .or_default()
                .push(ep);
        }

        // Only analyze if we have multiple departments
        if dept_episodes.len() < 2 {
            return insights;
        }

        // Detect correlation: dept A completion followed by dept B failure within 5 minutes
        let dept_ids: Vec<&str> = dept_episodes.keys().copied().collect();
        for i in 0..dept_ids.len() {
            for j in 0..dept_ids.len() {
                if i == j {
                    continue;
                }
                let dept_a = dept_ids[i];
                let dept_b = dept_ids[j];
                let a_completions: Vec<_> = dept_episodes[dept_a]
                    .iter()
                    .filter(|e| e.outcome.is_success())
                    .collect();
                let b_failures: Vec<_> = dept_episodes[dept_b]
                    .iter()
                    .filter(|e| !e.outcome.is_success())
                    .collect();

                let mut correlated = 0u32;
                for a_ep in &a_completions {
                    for b_ep in &b_failures {
                        let diff = b_ep.created_at.signed_duration_since(a_ep.created_at);
                        if diff.num_seconds() > 0 && diff.num_seconds() < 300 {
                            correlated += 1;
                        }
                    }
                }

                if correlated >= 2 {
                    insights.push(LearningInsight {
                        id: Uuid::new_v4().to_string(),
                        project_id: project_id.to_string(),
                        department_id: dept_b.to_string(),
                        insight_type: InsightType::CrossDepartmentCorrelation,
                        description: format!(
                            "Department '{}' failures correlate with department '{}' completions ({} occurrences within 5 min window)",
                            dept_b, dept_a, correlated
                        ),
                        evidence_count: correlated,
                        created_at: Utc::now(),
                    });
                }
            }
        }

        insights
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

    /// Update feedback on an episode.
    pub async fn update_episode_feedback(
        &self,
        project_id: &str,
        dept_id: &str,
        episode_id: &str,
        patch_accepted: bool,
        reason: Option<String>,
    ) -> Result<Episode> {
        let episode = self
            .store
            .update_episode_feedback(project_id, dept_id, episode_id, patch_accepted, reason)
            .await?;

        // F-4: Auto-generate insights from rejection patterns
        if !patch_accepted {
            let _ = self.generate_feedback_insights(project_id, dept_id).await;
        }

        Ok(episode)
    }

    /// Analyze rejected episodes and auto-generate FailurePattern insights
    /// when 3+ rejections share a common category.
    async fn generate_feedback_insights(&self, project_id: &str, dept_id: &str) -> Result<()> {
        let episodes = self.store.list_episodes(project_id, dept_id).await?;
        let rejected: Vec<_> = episodes
            .iter()
            .filter(|e| e.patch_accepted == Some(false))
            .collect();

        if rejected.len() < 3 {
            return Ok(());
        }

        // Group by category
        let mut by_category: std::collections::HashMap<String, Vec<&Episode>> =
            std::collections::HashMap::new();
        for ep in &rejected {
            let cat = ep
                .task_category
                .as_deref()
                .unwrap_or("uncategorized")
                .to_string();
            by_category.entry(cat).or_default().push(ep);
        }

        // For categories with 3+ rejections, generate FailurePattern insight
        for (category, eps) in &by_category {
            if eps.len() < 3 {
                continue;
            }

            // Check if we already have a recent FailurePattern insight for this category
            let existing = self
                .store
                .list_insights(project_id)
                .await
                .unwrap_or_default();
            let already_exists = existing.iter().any(|i| {
                i.insight_type == InsightType::FailurePattern
                    && i.description.contains(category.as_str())
                    && i.department_id == dept_id
            });
            if already_exists {
                continue;
            }

            // Collect rejection reasons
            let reasons: Vec<String> = eps
                .iter()
                .filter_map(|e| e.feedback_reason.as_ref().cloned())
                .collect();
            let reason_summary = if reasons.is_empty() {
                "No specific reasons provided".to_string()
            } else {
                reasons.join("; ")
            };

            let insight = LearningInsight {
                id: uuid::Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                department_id: dept_id.to_string(),
                insight_type: InsightType::FailurePattern,
                description: format!(
                    "Repeated rejections in '{}' category ({} rejected). Reasons: {}",
                    category,
                    eps.len(),
                    reason_summary
                ),
                evidence_count: eps.len() as u32,
                created_at: chrono::Utc::now(),
            };

            let _ = self.store.save_insight(&insight).await;
            tracing::info!(
                project_id = %project_id,
                dept_id = %dept_id,
                category = %category,
                rejections = eps.len(),
                "auto-generated FailurePattern insight from rejections"
            );
        }

        Ok(())
    }

    /// Suggest a retry strategy based on learning data for a failed task.
    pub async fn suggest_retry_strategy(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
        task_description: &str,
        previous_error: &str,
        files_changed: &[String],
    ) -> crate::domain::project::task::RetryStrategy {
        let mut approach_parts = Vec::new();
        let mut relevant_insights = Vec::new();
        let mut suggest_model_change = false;

        // Check agent memory for failure patterns on these files
        if let Ok(Some(memory)) = self.get_agent_memory(project_id, dept_id, agent_id).await {
            for conv in &memory.conventions {
                // Check if any changed file matches a known failure pattern
                for f in files_changed {
                    if conv.description.contains("fail")
                        && (conv.pattern == *f || f.contains(&conv.pattern))
                    {
                        approach_parts.push(format!(
                            "File '{}' has known issues: {}. Try a different approach.",
                            f, conv.description
                        ));
                    }
                }
            }
            if !memory.preferred_approaches.is_empty() {
                approach_parts.push(format!(
                    "Preferred approaches from past successes: {}",
                    memory.preferred_approaches.join("; ")
                ));
            }
        }

        // Check department insights for relevant patterns
        if let Ok(insights) = self.list_insights(project_id).await {
            let dept_insights: Vec<_> = insights
                .into_iter()
                .filter(|i| i.department_id == dept_id)
                .collect();
            for insight in &dept_insights {
                // Match insights against error or files
                let desc_lower = insight.description.to_lowercase();
                let error_lower = previous_error.to_lowercase();
                let task_lower = task_description.to_lowercase();
                if files_changed
                    .iter()
                    .any(|f| desc_lower.contains(&f.to_lowercase()))
                    || error_lower
                        .split_whitespace()
                        .any(|w| w.len() > 3 && desc_lower.contains(w))
                    || task_lower
                        .split_whitespace()
                        .any(|w| w.len() > 4 && desc_lower.contains(w))
                {
                    relevant_insights.push(insight.description.clone());
                }
            }
        }

        // Check episodes for retry count pattern — if agent has failed before, suggest model change
        if let Ok(episodes) = self
            .store
            .list_agent_episodes(project_id, dept_id, agent_id)
            .await
        {
            let recent_failures = episodes.iter().filter(|e| !e.outcome.is_success()).count();
            if recent_failures >= 2 {
                suggest_model_change = true;
                approach_parts.push(
                    "Multiple recent failures detected. Consider using a more capable model."
                        .into(),
                );
            }
        }

        if approach_parts.is_empty() {
            approach_parts.push(format!(
                "Previous error: {}. Analyze the root cause and try a different approach.",
                if previous_error.len() > 200 {
                    format!("{}...", &previous_error[..200])
                } else {
                    previous_error.to_string()
                }
            ));
        }

        crate::domain::project::task::RetryStrategy {
            approach_hint: approach_parts.join(" "),
            suggest_model_change,
            relevant_insights,
        }
    }

    /// Build an agent's performance profile from episode data.
    pub async fn build_agent_profile(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
    ) -> Result<AgentProfile> {
        let episodes = self
            .store
            .list_agent_episodes(project_id, dept_id, agent_id)
            .await?;

        let mut success_by_cat: HashMap<String, (u32, u32)> = HashMap::new(); // (success, total)
        let mut duration_by_cat: HashMap<String, (u64, u32)> = HashMap::new(); // (total_sec, count)

        for ep in &episodes {
            let cat = ep
                .task_category
                .clone()
                .unwrap_or_else(|| "uncategorized".to_string());
            let entry = success_by_cat.entry(cat.clone()).or_insert((0, 0));
            entry.1 += 1;
            if ep.outcome.is_success() {
                entry.0 += 1;
            }
            let dur = duration_by_cat.entry(cat).or_insert((0, 0));
            dur.0 += ep.duration_sec;
            dur.1 += 1;
        }

        let mut success_rate_by_category = HashMap::new();
        let mut avg_duration_by_category = HashMap::new();
        let mut total_tasks_by_category = HashMap::new();

        for (cat, (successes, total)) in &success_by_cat {
            let rate = if *total > 0 {
                *successes as f64 / *total as f64
            } else {
                0.0
            };
            success_rate_by_category.insert(cat.clone(), rate);
            total_tasks_by_category.insert(cat.clone(), *total);
        }
        for (cat, (total_dur, count)) in &duration_by_cat {
            if *count > 0 {
                avg_duration_by_category.insert(cat.clone(), total_dur / *count as u64);
            }
        }

        // Strengths: top 3 by success rate (min 2 tasks)
        let mut rate_sorted: Vec<_> = success_rate_by_category
            .iter()
            .filter(|(cat, _)| total_tasks_by_category.get(*cat).copied().unwrap_or(0) >= 2)
            .collect();
        rate_sorted.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap_or(std::cmp::Ordering::Equal));
        let strengths: Vec<String> = rate_sorted
            .iter()
            .take(3)
            .map(|(c, _)| c.to_string())
            .collect();

        // Weaknesses: bottom 3 by success rate (min 2 tasks)
        rate_sorted.reverse();
        let weaknesses: Vec<String> = rate_sorted
            .iter()
            .take(3)
            .map(|(c, _)| c.to_string())
            .collect();

        let total_success = episodes.iter().filter(|e| e.outcome.is_success()).count();
        let overall_success_rate = if episodes.is_empty() {
            0.0
        } else {
            total_success as f64 / episodes.len() as f64
        };

        let profile = AgentProfile {
            agent_id: agent_id.to_string(),
            department_id: dept_id.to_string(),
            project_id: project_id.to_string(),
            success_rate_by_category,
            avg_duration_by_category,
            total_tasks_by_category,
            strengths,
            weaknesses,
            overall_success_rate,
            updated_at: Some(Utc::now()),
        };

        // Save profile to disk
        let profile_dir = self
            .store
            .base_dir()
            .join("projects")
            .join(project_id)
            .join("departments")
            .join(dept_id)
            .join("profiles");
        tokio::fs::create_dir_all(&profile_dir).await?;
        let profile_path = profile_dir.join(format!("{agent_id}.json"));
        let json = serde_json::to_string_pretty(&profile)?;
        tokio::fs::write(&profile_path, json).await?;

        Ok(profile)
    }

    /// Get all agent profiles for a department. Returns HashMap<agent_id, AgentProfile>.
    pub async fn get_agent_profiles(
        &self,
        project_id: &str,
        dept_id: &str,
    ) -> HashMap<String, AgentProfile> {
        use crate::adapters::outbound::persistence::agent_store::AgentStore;
        let agent_store = AgentStore::new(self.store.base_dir().clone());
        let agents = agent_store
            .list_agents(project_id, dept_id)
            .await
            .unwrap_or_default();
        let mut profiles = HashMap::new();
        for agent in &agents {
            if let Ok(profile) = self
                .build_agent_profile(project_id, dept_id, &agent.id)
                .await
            {
                profiles.insert(agent.id.clone(), profile);
            }
        }
        profiles
    }

    /// Compute routing feedback from episode data across a project.
    pub async fn compute_routing_feedback(&self, project_id: &str) -> Result<RoutingFeedback> {
        let all_episodes = self
            .store
            .list_all_project_episodes(project_id)
            .await
            .unwrap_or_default();

        // Group by (model, category) — we infer model from agent_type for now
        let mut model_cat_stats: HashMap<(String, String), ModelStats> = HashMap::new();

        for ep in &all_episodes {
            let model_id = ep.agent_id.clone(); // proxy; real impl would join with agent.model
            let category = ep
                .task_category
                .clone()
                .unwrap_or_else(|| "uncategorized".to_string());
            let entry = model_cat_stats
                .entry((model_id, category))
                .or_insert_with(ModelStats::default);
            entry.total += 1;
            if ep.outcome.is_success() {
                entry.successes += 1;
            }
            entry.total_duration += ep.duration_sec;
        }

        let model_performance: Vec<ModelPerformanceEntry> = model_cat_stats
            .iter()
            .map(|((model, cat), stats)| ModelPerformanceEntry {
                model_id: model.clone(),
                category: cat.clone(),
                success_rate: if stats.total > 0 {
                    stats.successes as f64 / stats.total as f64
                } else {
                    0.0
                },
                avg_quality: if stats.total > 0 {
                    stats.successes as f64 / stats.total as f64
                } else {
                    0.0
                },
                avg_duration_sec: if stats.total > 0 {
                    stats.total_duration / stats.total as u64
                } else {
                    0
                },
                task_count: stats.total,
            })
            .collect();

        // Generate suggestions: for each category, if another model has 10%+ higher success
        let mut suggestions = Vec::new();
        let mut cat_best: HashMap<String, (String, f64, u32)> = HashMap::new();
        for entry in &model_performance {
            if entry.task_count < 5 {
                continue;
            }
            let current = cat_best.entry(entry.category.clone()).or_insert((
                entry.model_id.clone(),
                entry.success_rate,
                entry.task_count,
            ));
            if entry.success_rate > current.1 + 0.10 {
                suggestions.push(RoutingSuggestion {
                    category: entry.category.clone(),
                    current_model: current.0.clone(),
                    suggested_model: entry.model_id.clone(),
                    reason: format!(
                        "{:.0}% vs {:.0}% success rate",
                        entry.success_rate * 100.0,
                        current.1 * 100.0
                    ),
                    confidence: (entry.success_rate - current.1).min(1.0),
                    evidence_tasks: entry.task_count,
                });
            }
        }

        Ok(RoutingFeedback {
            project_id: project_id.to_string(),
            computed_at: Utc::now(),
            model_performance,
            suggestions,
            episode_count: all_episodes.len() as u32,
        })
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
// RoutingFeedback types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RoutingFeedback {
    pub project_id: String,
    pub computed_at: chrono::DateTime<chrono::Utc>,
    pub model_performance: Vec<ModelPerformanceEntry>,
    pub suggestions: Vec<RoutingSuggestion>,
    pub episode_count: u32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ModelPerformanceEntry {
    pub model_id: String,
    pub category: String,
    pub success_rate: f64,
    pub avg_quality: f64,
    pub avg_duration_sec: u64,
    pub task_count: u32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RoutingSuggestion {
    pub category: String,
    pub current_model: String,
    pub suggested_model: String,
    pub reason: String,
    pub confidence: f64,
    pub evidence_tasks: u32,
}

#[derive(Default)]
struct ModelStats {
    successes: u32,
    total: u32,
    total_duration: u64,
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
            trajectory: vec![],
        }
    }

    #[tokio::test]
    async fn record_and_list_episodes() {
        let tmp = tempfile::tempdir().unwrap();
        let svc = LearningService::new(tmp.path().to_path_buf());

        let result = make_result("Fixed the bug", vec!["src/main.rs".into()]);
        let ep = svc
            .record_episode(
                "proj-1", "dept-1", "agent-1", "task-1", "Fix bug", &result, 120, true, None,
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
            "proj-1", "dept-1", "agent-1", "task-1", "Task A", &result, 60, true, None,
        )
        .await
        .unwrap();
        svc.record_episode(
            "proj-1", "dept-1", "agent-1", "task-2", "Task B", &result, 90, false, None,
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
                None,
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
                None,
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
