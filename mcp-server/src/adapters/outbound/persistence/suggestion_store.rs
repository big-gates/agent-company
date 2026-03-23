use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::suggestion::{Suggestion, SuggestionStatus};

/// File-based persistence store for [`Suggestion`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/suggestions/{suggestion-id}.json
/// ```
#[derive(Debug, Clone)]
pub struct SuggestionStore {
    base_dir: PathBuf,
}

impl SuggestionStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn base_dir(&self) -> &PathBuf {
        &self.base_dir
    }

    fn suggestions_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("suggestions")
    }

    pub async fn list_suggestions(&self, project_id: &str) -> Result<Vec<Suggestion>> {
        let dir = self.suggestions_dir(project_id);
        read_json_dir::<Suggestion>(&dir).await
    }

    pub async fn list_pending(&self, project_id: &str) -> Result<Vec<Suggestion>> {
        let all = self.list_suggestions(project_id).await?;
        Ok(all
            .into_iter()
            .filter(|s| s.status == SuggestionStatus::Pending)
            .collect())
    }

    pub async fn get_suggestion(
        &self,
        project_id: &str,
        suggestion_id: &str,
    ) -> Result<Option<Suggestion>> {
        let json_path = self
            .suggestions_dir(project_id)
            .join(format!("{suggestion_id}.json"));
        if !json_path.exists() {
            return Ok(None);
        }
        let suggestion = read_json::<Suggestion>(&json_path)
            .await
            .with_context(|| format!("failed to read suggestion {suggestion_id}"))?;
        Ok(Some(suggestion))
    }

    pub async fn save_suggestion(&self, suggestion: &Suggestion) -> Result<()> {
        let dir = self.suggestions_dir(&suggestion.project_id);
        fs::create_dir_all(&dir).await.with_context(|| {
            format!("failed to create suggestions directory: {}", dir.display())
        })?;
        let json_path = dir.join(format!("{}.json", suggestion.id));
        write_json(&json_path, suggestion)
            .await
            .with_context(|| format!("failed to save suggestion {}", suggestion.id))?;
        Ok(())
    }

    pub async fn find_by_dedup_key(
        &self,
        project_id: &str,
        dedup_key: &str,
    ) -> Result<Option<Suggestion>> {
        let all = self.list_suggestions(project_id).await?;
        Ok(all
            .into_iter()
            .find(|s| s.dedup_key == dedup_key && s.status == SuggestionStatus::Pending))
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
    use crate::domain::project::suggestion::*;
    use chrono::Utc;

    fn sample_suggestion(project_id: &str, sid: &str, status: SuggestionStatus) -> Suggestion {
        Suggestion {
            id: sid.to_string(),
            project_id: project_id.to_string(),
            source: SuggestionSource::AnomalyDetection,
            category: "failure_rate".into(),
            title: format!("Suggestion {sid}"),
            description: "Test suggestion".into(),
            priority: SuggestionPriority::Medium,
            suggested_action: SuggestedAction::InvestigateAgent,
            action_payload: serde_json::json!({}),
            status,
            dedup_key: format!("anomaly_detection:failure_rate:{sid}"),
            department_id: None,
            agent_id: None,
            created_at: Utc::now(),
            resolved_at: None,
            executed_at: None,
            execution_result: None,
            auto_executed: false,
            confidence: None,
            dismiss_reason: None,
        }
    }

    #[tokio::test]
    async fn save_and_get_suggestion() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SuggestionStore::new(tmp.path().to_path_buf());
        let suggestion = sample_suggestion("p1", "sug-1", SuggestionStatus::Pending);

        store.save_suggestion(&suggestion).await.unwrap();
        let loaded = store.get_suggestion("p1", "sug-1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().title, "Suggestion sug-1");
    }

    #[tokio::test]
    async fn list_suggestions_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SuggestionStore::new(tmp.path().to_path_buf());
        let suggestions = store.list_suggestions("p1").await.unwrap();
        assert!(suggestions.is_empty());
    }

    #[tokio::test]
    async fn list_pending_suggestions() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SuggestionStore::new(tmp.path().to_path_buf());

        store
            .save_suggestion(&sample_suggestion("p1", "sug-1", SuggestionStatus::Pending))
            .await
            .unwrap();
        store
            .save_suggestion(&sample_suggestion(
                "p1",
                "sug-2",
                SuggestionStatus::Accepted,
            ))
            .await
            .unwrap();
        store
            .save_suggestion(&sample_suggestion("p1", "sug-3", SuggestionStatus::Pending))
            .await
            .unwrap();

        let pending = store.list_pending("p1").await.unwrap();
        assert_eq!(pending.len(), 2);
        for s in &pending {
            assert_eq!(s.status, SuggestionStatus::Pending);
        }
    }

    #[tokio::test]
    async fn find_by_dedup_key() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SuggestionStore::new(tmp.path().to_path_buf());

        store
            .save_suggestion(&sample_suggestion("p1", "sug-1", SuggestionStatus::Pending))
            .await
            .unwrap();

        let found = store
            .find_by_dedup_key("p1", "anomaly_detection:failure_rate:sug-1")
            .await
            .unwrap();
        assert!(found.is_some());

        let not_found = store
            .find_by_dedup_key("p1", "nonexistent:key")
            .await
            .unwrap();
        assert!(not_found.is_none());
    }
}
