use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;

use crate::domain::project::entities::OpportunityScanStatus;

/// File-based persistence store for project-level opportunity scan metadata.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/opportunity-scan-status.json
/// ```
#[derive(Debug, Clone)]
pub struct OpportunityScanStore {
    base_dir: PathBuf,
}

impl OpportunityScanStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn project_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir.join("projects").join(project_id)
    }

    fn status_path(&self, project_id: &str) -> PathBuf {
        self.project_dir(project_id)
            .join("opportunity-scan-status.json")
    }

    pub async fn get_status(&self, project_id: &str) -> Result<Option<OpportunityScanStatus>> {
        let path = self.status_path(project_id);
        if !path.exists() {
            return Ok(None);
        }

        let raw = fs::read_to_string(&path)
            .await
            .with_context(|| format!("failed to read file: {}", path.display()))?;
        let mut status = serde_json::from_str::<OpportunityScanStatus>(&raw)
            .with_context(|| format!("failed to parse JSON from: {}", path.display()))?;
        if status.project_id.is_empty() {
            status.project_id = project_id.to_string();
        }
        Ok(Some(status))
    }

    pub async fn save_status(&self, status: &OpportunityScanStatus) -> Result<()> {
        let dir = self.project_dir(&status.project_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| format!("failed to create project directory: {}", dir.display()))?;

        let path = self.status_path(&status.project_id);
        let json = serde_json::to_string_pretty(status)
            .with_context(|| format!("failed to serialize JSON for: {}", path.display()))?;
        fs::write(&path, format!("{json}\n"))
            .await
            .with_context(|| format!("failed to write file: {}", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[tokio::test]
    async fn save_and_get_status() {
        let tmp = tempfile::tempdir().unwrap();
        let store = OpportunityScanStore::new(tmp.path().to_path_buf());
        let status = OpportunityScanStatus {
            project_id: "project-1".to_string(),
            last_scanned_at: Some(Utc::now()),
            last_scan_candidates: 4,
            last_scan_created: 2,
        };

        store.save_status(&status).await.unwrap();

        let loaded = store.get_status("project-1").await.unwrap().unwrap();
        assert_eq!(loaded.project_id, "project-1");
        assert_eq!(loaded.last_scan_candidates, 4);
        assert_eq!(loaded.last_scan_created, 2);
        assert!(loaded.last_scanned_at.is_some());
    }

    #[tokio::test]
    async fn missing_status_returns_none() {
        let tmp = tempfile::tempdir().unwrap();
        let store = OpportunityScanStore::new(tmp.path().to_path_buf());

        assert!(store.get_status("missing").await.unwrap().is_none());
    }
}
