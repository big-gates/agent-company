use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::workflow_template::WorkflowTemplate;

/// File-based persistence store for [`WorkflowTemplate`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/workflow-templates/{template-id}.json
/// ```
#[derive(Debug, Clone)]
pub struct WorkflowTemplateStore {
    base_dir: PathBuf,
}

impl WorkflowTemplateStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn templates_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("workflow-templates")
    }

    pub async fn list_templates(&self, project_id: &str) -> Result<Vec<WorkflowTemplate>> {
        let dir = self.templates_dir(project_id);
        read_json_dir::<WorkflowTemplate>(&dir).await
    }

    pub async fn get_template(
        &self,
        project_id: &str,
        template_id: &str,
    ) -> Result<Option<WorkflowTemplate>> {
        let json_path = self
            .templates_dir(project_id)
            .join(format!("{template_id}.json"));
        if !json_path.exists() {
            return Ok(None);
        }
        let template = read_json::<WorkflowTemplate>(&json_path)
            .await
            .with_context(|| format!("failed to read workflow template {template_id}"))?;
        Ok(Some(template))
    }

    pub async fn save_template(&self, template: &WorkflowTemplate) -> Result<()> {
        let dir = self.templates_dir(&template.project_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| {
                format!(
                    "failed to create workflow-templates directory: {}",
                    dir.display()
                )
            })?;
        let json_path = dir.join(format!("{}.json", template.id));
        write_json(&json_path, template)
            .await
            .with_context(|| format!("failed to save workflow template {}", template.id))?;
        Ok(())
    }

    pub async fn delete_template(&self, project_id: &str, template_id: &str) -> Result<()> {
        let json_path = self
            .templates_dir(project_id)
            .join(format!("{template_id}.json"));
        if json_path.exists() {
            fs::remove_file(&json_path).await.with_context(|| {
                format!(
                    "failed to delete workflow template file: {}",
                    json_path.display()
                )
            })?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Internal helpers (same pattern as proposal_store)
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

async fn read_json_dir<T: serde::de::DeserializeOwned>(dir: &std::path::Path) -> Result<Vec<T>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut items = Vec::new();
    let mut entries = match fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(e).with_context(|| format!("failed to read directory: {}", dir.display()));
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
    use crate::domain::project::task::TaskPriority;
    use crate::domain::project::workflow_template::TemplateStep;
    use chrono::Utc;

    fn sample_template(project_id: &str, template_id: &str) -> WorkflowTemplate {
        WorkflowTemplate {
            id: template_id.to_string(),
            project_id: project_id.to_string(),
            name: "Build-Test-Deploy".into(),
            description: "Standard CI/CD pipeline".into(),
            steps: vec![
                TemplateStep {
                    title_pattern: "Build {{service}}".into(),
                    description_pattern: "Build the {{service}} service".into(),
                    department_id: "dept-backend".into(),
                    category: Some("build".into()),
                    priority: TaskPriority::Normal,
                    depends_on_step: None,
                },
                TemplateStep {
                    title_pattern: "Test {{service}}".into(),
                    description_pattern: "Run tests for {{service}}".into(),
                    department_id: "dept-qa".into(),
                    category: Some("test".into()),
                    priority: TaskPriority::Normal,
                    depends_on_step: Some(0),
                },
            ],
            created_at: Utc::now(),
            updated_at: Utc::now(),
            variables: vec!["service".into()],
        }
    }

    #[tokio::test]
    async fn save_and_get_template() {
        let tmp = tempfile::tempdir().unwrap();
        let store = WorkflowTemplateStore::new(tmp.path().to_path_buf());
        let template = sample_template("p1", "tmpl-1");

        store.save_template(&template).await.unwrap();
        let loaded = store.get_template("p1", "tmpl-1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().name, "Build-Test-Deploy");
    }

    #[tokio::test]
    async fn list_templates_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = WorkflowTemplateStore::new(tmp.path().to_path_buf());
        let templates = store.list_templates("p1").await.unwrap();
        assert!(templates.is_empty());
    }

    #[tokio::test]
    async fn delete_template() {
        let tmp = tempfile::tempdir().unwrap();
        let store = WorkflowTemplateStore::new(tmp.path().to_path_buf());
        let template = sample_template("p1", "tmpl-1");

        store.save_template(&template).await.unwrap();
        assert!(store.get_template("p1", "tmpl-1").await.unwrap().is_some());

        store.delete_template("p1", "tmpl-1").await.unwrap();
        assert!(store.get_template("p1", "tmpl-1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_nonexistent_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = WorkflowTemplateStore::new(tmp.path().to_path_buf());
        store.delete_template("p1", "nope").await.unwrap();
    }
}
