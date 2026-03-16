use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::entities::Project;

/// File-based persistence store for [`Project`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/project.json
/// ```
#[derive(Debug, Clone)]
pub struct ProjectStore {
    base_dir: PathBuf,
}

impl ProjectStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// `{base_dir}/projects/`
    fn projects_dir(&self) -> PathBuf {
        self.base_dir.join("projects")
    }

    /// `{base_dir}/projects/{id}/`
    fn project_dir(&self, id: &str) -> PathBuf {
        self.projects_dir().join(id)
    }

    /// Create the directory structure for a project.
    pub async fn ensure_dirs(&self, project_id: &str) -> Result<()> {
        let dir = self.project_dir(project_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| format!("failed to create project directory: {}", dir.display()))?;
        Ok(())
    }

    /// List all projects by reading every `project.json` under `projects/`.
    pub async fn list_projects(&self) -> Result<Vec<Project>> {
        let dir = self.projects_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut projects = Vec::new();
        let mut entries = match fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                return Err(e).with_context(|| {
                    format!("failed to read projects directory: {}", dir.display())
                });
            }
        };

        while let Some(entry) = entries
            .next_entry()
            .await
            .with_context(|| "failed to iterate projects directory")?
        {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let json_path = path.join("project.json");
            if !json_path.exists() {
                continue;
            }
            match read_json::<Project>(&json_path).await {
                Ok(project) => projects.push(project),
                Err(e) => {
                    warn!(
                        "skipping malformed project file {}: {e:#}",
                        json_path.display()
                    );
                }
            }
        }

        Ok(projects)
    }

    /// Read a single project by id.
    pub async fn get_project(&self, project_id: &str) -> Result<Option<Project>> {
        let json_path = self.project_dir(project_id).join("project.json");
        if !json_path.exists() {
            return Ok(None);
        }
        let project = read_json::<Project>(&json_path)
            .await
            .with_context(|| format!("failed to read project {project_id}"))?;
        Ok(Some(project))
    }

    /// Write (create or overwrite) `project.json`.
    pub async fn save_project(&self, project: &Project) -> Result<()> {
        self.ensure_dirs(&project.id).await?;
        let json_path = self.project_dir(&project.id).join("project.json");
        write_json(&json_path, project)
            .await
            .with_context(|| format!("failed to save project {}", project.id))?;
        Ok(())
    }

    /// Remove the entire project directory.
    pub async fn delete_project(&self, project_id: &str) -> Result<()> {
        let dir = self.project_dir(project_id);
        if dir.exists() {
            fs::remove_dir_all(&dir).await.with_context(|| {
                format!("failed to delete project directory: {}", dir.display())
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
    use crate::domain::project::entities::ProjectSettings;
    use chrono::Utc;

    fn sample_project(id: &str) -> Project {
        Project {
            id: id.to_string(),
            name: format!("Project {id}"),
            description: Some("A test project".into()),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: ProjectSettings::default(),
        }
    }

    #[tokio::test]
    async fn save_and_get_project() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProjectStore::new(tmp.path().to_path_buf());
        let project = sample_project("p1");

        store.save_project(&project).await.unwrap();
        let loaded = store.get_project("p1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().name, "Project p1");
    }

    #[tokio::test]
    async fn list_projects_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProjectStore::new(tmp.path().to_path_buf());
        let projects = store.list_projects().await.unwrap();
        assert!(projects.is_empty());
    }

    #[tokio::test]
    async fn list_projects_multiple() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProjectStore::new(tmp.path().to_path_buf());

        store.save_project(&sample_project("p1")).await.unwrap();
        store.save_project(&sample_project("p2")).await.unwrap();

        let projects = store.list_projects().await.unwrap();
        assert_eq!(projects.len(), 2);
    }

    #[tokio::test]
    async fn get_nonexistent_project() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProjectStore::new(tmp.path().to_path_buf());
        let result = store.get_project("nope").await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn delete_project() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProjectStore::new(tmp.path().to_path_buf());
        let project = sample_project("p1");

        store.save_project(&project).await.unwrap();
        assert!(store.get_project("p1").await.unwrap().is_some());

        store.delete_project("p1").await.unwrap();
        assert!(store.get_project("p1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_nonexistent_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProjectStore::new(tmp.path().to_path_buf());
        // Should not error
        store.delete_project("nope").await.unwrap();
    }

    #[tokio::test]
    async fn save_overwrites_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProjectStore::new(tmp.path().to_path_buf());

        let mut project = sample_project("p1");
        store.save_project(&project).await.unwrap();

        project.name = "Updated Name".into();
        store.save_project(&project).await.unwrap();

        let loaded = store.get_project("p1").await.unwrap().unwrap();
        assert_eq!(loaded.name, "Updated Name");
    }
}
