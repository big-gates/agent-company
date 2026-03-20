//! Persistence store for episodes and agent memory.
//!
//! Layout:
//! ```text
//! {base_dir}/projects/{project_id}/departments/{dept_id}/
//! ├── episodes/{episode_id}.json
//! └── memory/{agent_id}.json
//! ```

use std::path::PathBuf;

use anyhow::Result;
use tokio::fs;

use crate::domain::project::episode::{AgentMemory, Episode, LearningInsight};

pub struct EpisodeStore {
    base_dir: PathBuf,
}

impl EpisodeStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn base_dir(&self) -> &PathBuf {
        &self.base_dir
    }

    fn episodes_dir(&self, project_id: &str, dept_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("departments")
            .join(dept_id)
            .join("episodes")
    }

    fn memory_dir(&self, project_id: &str, dept_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("departments")
            .join(dept_id)
            .join("memory")
    }

    fn insights_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("insights")
    }

    // -- Episodes -----------------------------------------------------------

    pub async fn save_episode(&self, episode: &Episode) -> Result<()> {
        let dir = self.episodes_dir(&episode.project_id, &episode.department_id);
        fs::create_dir_all(&dir).await?;
        let path = dir.join(format!("{}.json", episode.id));
        let json = serde_json::to_string_pretty(episode)?;
        fs::write(path, json).await?;
        Ok(())
    }

    pub async fn get_episode(
        &self,
        project_id: &str,
        dept_id: &str,
        episode_id: &str,
    ) -> Result<Option<Episode>> {
        let path = self
            .episodes_dir(project_id, dept_id)
            .join(format!("{episode_id}.json"));
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path).await?;
        let episode: Episode = serde_json::from_str(&raw)?;
        Ok(Some(episode))
    }

    pub async fn list_episodes(&self, project_id: &str, dept_id: &str) -> Result<Vec<Episode>> {
        let dir = self.episodes_dir(project_id, dept_id);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut entries = fs::read_dir(&dir).await?;
        let mut episodes = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match fs::read_to_string(&path).await {
                Ok(raw) => match serde_json::from_str::<Episode>(&raw) {
                    Ok(ep) => episodes.push(ep),
                    Err(e) => {
                        tracing::warn!(path = %path.display(), error = %e, "skip malformed episode");
                    }
                },
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "skip unreadable episode");
                }
            }
        }
        // Sort by created_at descending
        episodes.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(episodes)
    }

    pub async fn list_recent_episodes(
        &self,
        project_id: &str,
        dept_id: &str,
        limit: usize,
    ) -> Result<Vec<Episode>> {
        let mut all = self.list_episodes(project_id, dept_id).await?;
        all.truncate(limit);
        Ok(all)
    }

    pub async fn list_agent_episodes(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
    ) -> Result<Vec<Episode>> {
        let all = self.list_episodes(project_id, dept_id).await?;
        Ok(all
            .into_iter()
            .filter(|ep| ep.agent_id == agent_id)
            .collect())
    }

    /// List all episodes across all departments for a project.
    pub async fn list_all_project_episodes(&self, project_id: &str) -> Result<Vec<Episode>> {
        let depts_dir = self
            .base_dir
            .join("projects")
            .join(project_id)
            .join("departments");
        if !depts_dir.exists() {
            return Ok(Vec::new());
        }
        let mut all_episodes = Vec::new();
        let mut dept_entries = fs::read_dir(&depts_dir).await?;
        while let Some(dept_entry) = dept_entries.next_entry().await? {
            if !dept_entry.file_type().await?.is_dir() {
                continue;
            }
            let dept_id = dept_entry.file_name().to_string_lossy().to_string();
            let mut episodes = self.list_episodes(project_id, &dept_id).await?;
            all_episodes.append(&mut episodes);
        }
        all_episodes.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        Ok(all_episodes)
    }

    /// Update feedback on an existing episode.
    pub async fn update_episode_feedback(
        &self,
        project_id: &str,
        dept_id: &str,
        episode_id: &str,
        patch_accepted: bool,
        reason: Option<String>,
    ) -> Result<Episode> {
        let path = self
            .episodes_dir(project_id, dept_id)
            .join(format!("{episode_id}.json"));
        if !path.exists() {
            anyhow::bail!("Episode not found: {episode_id}");
        }
        let raw = fs::read_to_string(&path).await?;
        let mut episode: Episode = serde_json::from_str(&raw)?;
        episode.patch_accepted = Some(patch_accepted);
        if let Some(r) = reason {
            episode.feedback_reason = Some(r);
        }
        let json = serde_json::to_string_pretty(&episode)?;
        fs::write(&path, json).await?;
        Ok(episode)
    }

    // -- Agent Memory -------------------------------------------------------

    pub async fn save_memory(&self, memory: &AgentMemory) -> Result<()> {
        let dir = self.memory_dir(&memory.project_id, &memory.department_id);
        fs::create_dir_all(&dir).await?;
        let path = dir.join(format!("{}.json", memory.agent_id));
        let json = serde_json::to_string_pretty(memory)?;
        fs::write(path, json).await?;
        Ok(())
    }

    pub async fn get_memory(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
    ) -> Result<Option<AgentMemory>> {
        let path = self
            .memory_dir(project_id, dept_id)
            .join(format!("{agent_id}.json"));
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path).await?;
        let memory: AgentMemory = serde_json::from_str(&raw)?;
        Ok(Some(memory))
    }

    // -- Insights -----------------------------------------------------------

    pub async fn save_insight(&self, insight: &LearningInsight) -> Result<()> {
        let dir = self.insights_dir(&insight.project_id);
        fs::create_dir_all(&dir).await?;
        let path = dir.join(format!("{}.json", insight.id));
        let json = serde_json::to_string_pretty(insight)?;
        fs::write(path, json).await?;
        Ok(())
    }

    pub async fn list_insights(&self, project_id: &str) -> Result<Vec<LearningInsight>> {
        let dir = self.insights_dir(project_id);
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut entries = fs::read_dir(&dir).await?;
        let mut insights = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match fs::read_to_string(&path).await {
                Ok(raw) => match serde_json::from_str::<LearningInsight>(&raw) {
                    Ok(i) => insights.push(i),
                    Err(e) => {
                        tracing::warn!(path = %path.display(), error = %e, "skip malformed insight");
                    }
                },
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "skip unreadable insight");
                }
            }
        }
        insights.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(insights)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::episode::*;
    use chrono::Utc;

    fn test_episode(id: &str, agent_id: &str) -> Episode {
        Episode {
            id: id.into(),
            project_id: "proj-1".into(),
            department_id: "dept-1".into(),
            agent_id: agent_id.into(),
            task_id: format!("task-{id}"),
            task_title: format!("Task {id}"),
            outcome: EpisodeOutcome::Success {
                summary: "done".into(),
            },
            files_changed: vec!["src/lib.rs".into()],
            duration_sec: 60,
            created_at: Utc::now(),
            insights: vec![],
            trajectory: vec![],
            patch_accepted: None,
            feedback_reason: None,
            reviewer_decision: None,
            task_category: None,
        }
    }

    #[tokio::test]
    async fn save_and_list_episodes() {
        let tmp = tempfile::tempdir().unwrap();
        let store = EpisodeStore::new(tmp.path().to_path_buf());

        let ep1 = test_episode("ep-1", "agent-1");
        let ep2 = test_episode("ep-2", "agent-2");

        store.save_episode(&ep1).await.unwrap();
        store.save_episode(&ep2).await.unwrap();

        let episodes = store.list_episodes("proj-1", "dept-1").await.unwrap();
        assert_eq!(episodes.len(), 2);
    }

    #[tokio::test]
    async fn get_episode() {
        let tmp = tempfile::tempdir().unwrap();
        let store = EpisodeStore::new(tmp.path().to_path_buf());

        let ep = test_episode("ep-1", "agent-1");
        store.save_episode(&ep).await.unwrap();

        let found = store.get_episode("proj-1", "dept-1", "ep-1").await.unwrap();
        assert!(found.is_some());
        assert_eq!(found.unwrap().task_title, "Task ep-1");

        let missing = store
            .get_episode("proj-1", "dept-1", "nonexistent")
            .await
            .unwrap();
        assert!(missing.is_none());
    }

    #[tokio::test]
    async fn list_agent_episodes() {
        let tmp = tempfile::tempdir().unwrap();
        let store = EpisodeStore::new(tmp.path().to_path_buf());

        store
            .save_episode(&test_episode("ep-1", "agent-a"))
            .await
            .unwrap();
        store
            .save_episode(&test_episode("ep-2", "agent-b"))
            .await
            .unwrap();
        store
            .save_episode(&test_episode("ep-3", "agent-a"))
            .await
            .unwrap();

        let agent_a_eps = store
            .list_agent_episodes("proj-1", "dept-1", "agent-a")
            .await
            .unwrap();
        assert_eq!(agent_a_eps.len(), 2);
    }

    #[tokio::test]
    async fn save_and_get_memory() {
        let tmp = tempfile::tempdir().unwrap();
        let store = EpisodeStore::new(tmp.path().to_path_buf());

        let memory = AgentMemory {
            agent_id: "agent-1".into(),
            project_id: "proj-1".into(),
            department_id: "dept-1".into(),
            total_completed: 5,
            total_failed: 1,
            familiar_files: vec!["src/main.rs".into()],
            ..Default::default()
        };

        store.save_memory(&memory).await.unwrap();

        let found = store
            .get_memory("proj-1", "dept-1", "agent-1")
            .await
            .unwrap();
        assert!(found.is_some());
        let m = found.unwrap();
        assert_eq!(m.total_completed, 5);
        assert_eq!(m.familiar_files.len(), 1);
    }

    #[tokio::test]
    async fn save_and_list_insights() {
        let tmp = tempfile::tempdir().unwrap();
        let store = EpisodeStore::new(tmp.path().to_path_buf());

        let insight = LearningInsight {
            id: "insight-1".into(),
            project_id: "proj-1".into(),
            department_id: "dept-1".into(),
            insight_type: InsightType::FailurePattern,
            description: "Tests often fail when modifying X".into(),
            evidence_count: 3,
            created_at: Utc::now(),
        };

        store.save_insight(&insight).await.unwrap();

        let insights = store.list_insights("proj-1").await.unwrap();
        assert_eq!(insights.len(), 1);
        assert_eq!(insights[0].insight_type, InsightType::FailurePattern);
    }
}
