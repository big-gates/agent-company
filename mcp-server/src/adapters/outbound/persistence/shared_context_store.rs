use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::shared_context::SharedContext;

/// File-based persistence store for [`SharedContext`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/shared-contexts/{context-id}.json
/// ```
#[derive(Debug, Clone)]
pub struct SharedContextStore {
    base_dir: PathBuf,
}

impl SharedContextStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// `{base_dir}/projects/{project_id}/shared-contexts/`
    fn contexts_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("shared-contexts")
    }

    /// List all shared contexts under a project.
    pub async fn list_contexts(&self, project_id: &str) -> Result<Vec<SharedContext>> {
        let dir = self.contexts_dir(project_id);
        read_json_dir::<SharedContext>(&dir).await
    }

    /// Read a single shared context by id.
    pub async fn get_context(
        &self,
        project_id: &str,
        context_id: &str,
    ) -> Result<Option<SharedContext>> {
        let json_path = self
            .contexts_dir(project_id)
            .join(format!("{context_id}.json"));
        if !json_path.exists() {
            return Ok(None);
        }
        let ctx = read_json::<SharedContext>(&json_path)
            .await
            .with_context(|| format!("failed to read shared context {context_id}"))?;
        Ok(Some(ctx))
    }

    /// Write (create or overwrite) `{context_id}.json`.
    pub async fn save_context(&self, ctx: &SharedContext) -> Result<()> {
        let dir = self.contexts_dir(&ctx.project_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| {
                format!(
                    "failed to create shared-contexts directory: {}",
                    dir.display()
                )
            })?;
        let json_path = dir.join(format!("{}.json", ctx.id));
        write_json(&json_path, ctx)
            .await
            .with_context(|| format!("failed to save shared context {}", ctx.id))?;
        Ok(())
    }

    /// Remove a shared context JSON file.
    pub async fn delete_context(&self, project_id: &str, context_id: &str) -> Result<()> {
        let json_path = self
            .contexts_dir(project_id)
            .join(format!("{context_id}.json"));
        if json_path.exists() {
            fs::remove_file(&json_path).await.with_context(|| {
                format!(
                    "failed to delete shared context file: {}",
                    json_path.display()
                )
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

/// Read all JSON files in a directory, skipping malformed ones.
async fn read_json_dir<T: serde::de::DeserializeOwned>(
    dir: &std::path::Path,
) -> Result<Vec<T>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut items = Vec::new();
    let mut entries = match fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(e)
                .with_context(|| format!("failed to read directory: {}", dir.display()))
        }
    };

    while let Some(entry) = entries
        .next_entry()
        .await
        .with_context(|| "failed to iterate directory")?
    {
        let path = entry.path();
        let is_json = path.extension().is_some_and(|ext| ext == "json");
        if !is_json {
            continue;
        }
        match read_json::<T>(&path).await {
            Ok(item) => items.push(item),
            Err(e) => {
                warn!("skipping malformed JSON file {}: {e:#}", path.display());
            }
        }
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use crate::domain::project::shared_context::ContextType;

    fn sample_context(project_id: &str, context_id: &str) -> SharedContext {
        SharedContext {
            id: context_id.to_string(),
            project_id: project_id.to_string(),
            source_department_id: "dept-backend".into(),
            context_type: ContextType::ApiChange,
            title: format!("Context {context_id}"),
            content: "Some shared context content".into(),
            relevant_files: vec!["src/api.rs".into()],
            created_at: Utc::now(),
            consumed_by: vec![],
        }
    }

    #[tokio::test]
    async fn save_and_get_context() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SharedContextStore::new(tmp.path().to_path_buf());
        let ctx = sample_context("p1", "ctx-1");

        store.save_context(&ctx).await.unwrap();
        let loaded = store.get_context("p1", "ctx-1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().title, "Context ctx-1");
    }

    #[tokio::test]
    async fn list_contexts_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SharedContextStore::new(tmp.path().to_path_buf());
        let contexts = store.list_contexts("p1").await.unwrap();
        assert!(contexts.is_empty());
    }

    #[tokio::test]
    async fn list_contexts_multiple() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SharedContextStore::new(tmp.path().to_path_buf());

        store
            .save_context(&sample_context("p1", "ctx-1"))
            .await
            .unwrap();
        store
            .save_context(&sample_context("p1", "ctx-2"))
            .await
            .unwrap();

        let contexts = store.list_contexts("p1").await.unwrap();
        assert_eq!(contexts.len(), 2);
    }

    #[tokio::test]
    async fn get_nonexistent_context() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SharedContextStore::new(tmp.path().to_path_buf());
        let result = store.get_context("p1", "nope").await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn delete_context() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SharedContextStore::new(tmp.path().to_path_buf());
        let ctx = sample_context("p1", "ctx-1");

        store.save_context(&ctx).await.unwrap();
        assert!(store.get_context("p1", "ctx-1").await.unwrap().is_some());

        store.delete_context("p1", "ctx-1").await.unwrap();
        assert!(store.get_context("p1", "ctx-1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_nonexistent_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SharedContextStore::new(tmp.path().to_path_buf());
        store.delete_context("p1", "nope").await.unwrap();
    }

    #[tokio::test]
    async fn save_overwrites_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SharedContextStore::new(tmp.path().to_path_buf());

        let mut ctx = sample_context("p1", "ctx-1");
        store.save_context(&ctx).await.unwrap();

        ctx.title = "Updated Context".into();
        store.save_context(&ctx).await.unwrap();

        let loaded = store.get_context("p1", "ctx-1").await.unwrap().unwrap();
        assert_eq!(loaded.title, "Updated Context");
    }
}
