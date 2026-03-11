use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::entities::Agent;

/// File-based persistence store for [`Agent`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/departments/{dept-id}/agents/{agent-id}.json
/// ```
#[derive(Debug, Clone)]
pub struct AgentStore {
    base_dir: PathBuf,
}

impl AgentStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// `{base_dir}/projects/{project_id}/departments/{dept_id}/agents/`
    fn agents_dir(&self, project_id: &str, dept_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("departments")
            .join(dept_id)
            .join("agents")
    }

    /// List all agents in a department.
    pub async fn list_agents(&self, project_id: &str, dept_id: &str) -> Result<Vec<Agent>> {
        let dir = self.agents_dir(project_id, dept_id);
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut agents = Vec::new();
        let mut entries = match fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("failed to read agents directory: {}", dir.display()))
            }
        };

        while let Some(entry) = entries
            .next_entry()
            .await
            .with_context(|| "failed to iterate agents directory")?
        {
            let path = entry.path();
            let is_json = path
                .extension()
                .is_some_and(|ext| ext == "json");
            if !is_json {
                continue;
            }
            match read_json::<Agent>(&path).await {
                Ok(agent) => agents.push(agent),
                Err(e) => {
                    warn!(
                        "skipping malformed agent file {}: {e:#}",
                        path.display()
                    );
                }
            }
        }

        Ok(agents)
    }

    /// Read a single agent by id.
    pub async fn get_agent(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
    ) -> Result<Option<Agent>> {
        let json_path = self
            .agents_dir(project_id, dept_id)
            .join(format!("{agent_id}.json"));
        if !json_path.exists() {
            return Ok(None);
        }
        let agent = read_json::<Agent>(&json_path)
            .await
            .with_context(|| format!("failed to read agent {agent_id}"))?;
        Ok(Some(agent))
    }

    /// Write (create or overwrite) `{agent_id}.json`.
    pub async fn save_agent(&self, agent: &Agent) -> Result<()> {
        let dir = self.agents_dir(&agent.project_id, &agent.department_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| format!("failed to create agents directory: {}", dir.display()))?;
        let json_path = dir.join(format!("{}.json", agent.id));
        write_json(&json_path, agent)
            .await
            .with_context(|| format!("failed to save agent {}", agent.id))?;
        Ok(())
    }

    /// Remove an agent JSON file.
    pub async fn delete_agent(
        &self,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
    ) -> Result<()> {
        let json_path = self
            .agents_dir(project_id, dept_id)
            .join(format!("{agent_id}.json"));
        if json_path.exists() {
            fs::remove_file(&json_path).await.with_context(|| {
                format!("failed to delete agent file: {}", json_path.display())
            })?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

async fn read_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Result<T> {
    let data = fs::read_to_string(path)
        .await
        .with_context(|| format!("failed to read file: {}", path.display()))?;
    let value = serde_json::from_str(&data)
        .with_context(|| format!("failed to parse JSON from: {}", path.display()))?;
    Ok(value)
}

async fn write_json<T: serde::Serialize>(path: &std::path::Path, value: &T) -> Result<()> {
    let json = serde_json::to_string_pretty(value)
        .with_context(|| format!("failed to serialize JSON for: {}", path.display()))?;
    fs::write(path, format!("{json}\n"))
        .await
        .with_context(|| format!("failed to write file: {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use crate::domain::project::entities::{AgentRole, AgentSettings, AgentType};

    fn sample_agent(project_id: &str, dept_id: &str, agent_id: &str) -> Agent {
        Agent {
            id: agent_id.to_string(),
            department_id: dept_id.to_string(),
            project_id: project_id.to_string(),
            name: format!("Agent {agent_id}"),
            agent_type: AgentType::Claude,
            role: AgentRole {
                name: "backend-dev".into(),
                description: "Backend developer".into(),
                capabilities: vec!["rust".into()],
            },
            model_override: None,
            is_active: true,
            created_at: Utc::now(),
            settings: AgentSettings::default(),
        }
    }

    #[tokio::test]
    async fn save_and_get_agent() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AgentStore::new(tmp.path().to_path_buf());
        let agent = sample_agent("p1", "d1", "a1");

        store.save_agent(&agent).await.unwrap();
        let loaded = store.get_agent("p1", "d1", "a1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().name, "Agent a1");
    }

    #[tokio::test]
    async fn list_agents_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AgentStore::new(tmp.path().to_path_buf());
        let agents = store.list_agents("p1", "d1").await.unwrap();
        assert!(agents.is_empty());
    }

    #[tokio::test]
    async fn list_agents_multiple() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AgentStore::new(tmp.path().to_path_buf());

        store
            .save_agent(&sample_agent("p1", "d1", "a1"))
            .await
            .unwrap();
        store
            .save_agent(&sample_agent("p1", "d1", "a2"))
            .await
            .unwrap();

        let agents = store.list_agents("p1", "d1").await.unwrap();
        assert_eq!(agents.len(), 2);
    }

    #[tokio::test]
    async fn get_nonexistent_agent() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AgentStore::new(tmp.path().to_path_buf());
        let result = store.get_agent("p1", "d1", "nope").await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn delete_agent() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AgentStore::new(tmp.path().to_path_buf());
        let agent = sample_agent("p1", "d1", "a1");

        store.save_agent(&agent).await.unwrap();
        assert!(store.get_agent("p1", "d1", "a1").await.unwrap().is_some());

        store.delete_agent("p1", "d1", "a1").await.unwrap();
        assert!(store.get_agent("p1", "d1", "a1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_nonexistent_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AgentStore::new(tmp.path().to_path_buf());
        store.delete_agent("p1", "d1", "nope").await.unwrap();
    }

    #[tokio::test]
    async fn save_overwrites_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = AgentStore::new(tmp.path().to_path_buf());

        let mut agent = sample_agent("p1", "d1", "a1");
        store.save_agent(&agent).await.unwrap();

        agent.name = "Updated Agent".into();
        store.save_agent(&agent).await.unwrap();

        let loaded = store.get_agent("p1", "d1", "a1").await.unwrap().unwrap();
        assert_eq!(loaded.name, "Updated Agent");
    }
}
