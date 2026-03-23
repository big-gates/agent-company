use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;

use crate::domain::project::integration::Integration;

/// File-based persistence for [`Integration`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project_id}/integrations/{id}.json
/// ```
#[derive(Debug, Clone)]
pub struct IntegrationStore {
    base_dir: PathBuf,
}

impl IntegrationStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn integrations_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("integrations")
    }

    fn integration_path(&self, project_id: &str, integration_id: &str) -> PathBuf {
        self.integrations_dir(project_id)
            .join(format!("{integration_id}.json"))
    }

    /// List all integrations for a project.
    pub async fn list_integrations(&self, project_id: &str) -> Result<Vec<Integration>> {
        let dir = self.integrations_dir(project_id);
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut integrations = Vec::new();
        let mut entries = fs::read_dir(&dir)
            .await
            .with_context(|| format!("failed to read integrations dir: {}", dir.display()))?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                match fs::read_to_string(&path).await {
                    Ok(content) => match serde_json::from_str::<Integration>(&content) {
                        Ok(integration) => integrations.push(integration),
                        Err(e) => {
                            tracing::warn!(path = %path.display(), error = %e, "failed to parse integration");
                        }
                    },
                    Err(e) => {
                        tracing::warn!(path = %path.display(), error = %e, "failed to read integration file");
                    }
                }
            }
        }

        integrations.sort_by(|a, b| a.installed_at.cmp(&b.installed_at));
        Ok(integrations)
    }

    /// Get a single integration by ID.
    pub async fn get_integration(
        &self,
        project_id: &str,
        integration_id: &str,
    ) -> Result<Option<Integration>> {
        let path = self.integration_path(project_id, integration_id);
        if !path.exists() {
            return Ok(None);
        }
        let content = fs::read_to_string(&path)
            .await
            .with_context(|| format!("failed to read integration: {}", path.display()))?;
        let integration = serde_json::from_str(&content)
            .with_context(|| format!("failed to parse integration: {}", path.display()))?;
        Ok(Some(integration))
    }

    /// Save (create or update) an integration.
    pub async fn save_integration(&self, integration: &Integration) -> Result<()> {
        let dir = self.integrations_dir(&integration.project_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| format!("failed to create integrations dir: {}", dir.display()))?;

        let path = self.integration_path(&integration.project_id, &integration.id);
        let json =
            serde_json::to_string_pretty(integration).context("failed to serialize integration")?;
        fs::write(&path, json)
            .await
            .with_context(|| format!("failed to write integration: {}", path.display()))?;
        Ok(())
    }

    /// Delete an integration.
    pub async fn delete_integration(&self, project_id: &str, integration_id: &str) -> Result<bool> {
        let path = self.integration_path(project_id, integration_id);
        if path.exists() {
            fs::remove_file(&path)
                .await
                .with_context(|| format!("failed to delete integration: {}", path.display()))?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::integration::*;
    use chrono::Utc;

    fn test_integration(project_id: &str) -> Integration {
        Integration {
            id: "int-gh-1".into(),
            project_id: project_id.into(),
            kind: IntegrationKind::Github,
            display_name: "GitHub".into(),
            status: IntegrationStatus::Active,
            config: serde_json::json!({"repo": "org/repo", "token": "test"}),
            error_message: None,
            installed_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn save_and_list() {
        let dir = tempfile::tempdir().unwrap();
        let store = IntegrationStore::new(dir.path().to_path_buf());

        let integration = test_integration("proj-1");
        store.save_integration(&integration).await.unwrap();

        let list = store.list_integrations("proj-1").await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, IntegrationKind::Github);
    }

    #[tokio::test]
    async fn get_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let store = IntegrationStore::new(dir.path().to_path_buf());

        let integration = test_integration("proj-1");
        store.save_integration(&integration).await.unwrap();

        let got = store.get_integration("proj-1", "int-gh-1").await.unwrap();
        assert!(got.is_some());

        let deleted = store
            .delete_integration("proj-1", "int-gh-1")
            .await
            .unwrap();
        assert!(deleted);

        let got = store.get_integration("proj-1", "int-gh-1").await.unwrap();
        assert!(got.is_none());
    }

    #[tokio::test]
    async fn list_empty_project() {
        let dir = tempfile::tempdir().unwrap();
        let store = IntegrationStore::new(dir.path().to_path_buf());
        let list = store.list_integrations("nonexistent").await.unwrap();
        assert!(list.is_empty());
    }
}
