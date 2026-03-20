use std::path::PathBuf;

use anyhow::{Context, Result};
use tokio::fs;
use tracing::warn;

use crate::domain::project::proposal::{Proposal, ProposalStatus};

/// File-based persistence store for [`Proposal`] entities.
///
/// Storage layout:
/// ```text
/// {base_dir}/projects/{project-id}/proposals/{proposal-id}.json
/// ```
#[derive(Debug, Clone)]
pub struct ProposalStore {
    base_dir: PathBuf,
}

impl ProposalStore {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// `{base_dir}/projects/{project_id}/proposals/`
    fn proposals_dir(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("proposals")
    }

    /// List all proposals under a project.
    pub async fn list_proposals(&self, project_id: &str) -> Result<Vec<Proposal>> {
        let dir = self.proposals_dir(project_id);
        read_json_dir::<Proposal>(&dir).await
    }

    /// List only proposals with `status == Pending`.
    pub async fn list_pending_proposals(&self, project_id: &str) -> Result<Vec<Proposal>> {
        let all = self.list_proposals(project_id).await?;
        Ok(all
            .into_iter()
            .filter(|p| p.status == ProposalStatus::Pending)
            .collect())
    }

    /// Read a single proposal by id.
    pub async fn get_proposal(
        &self,
        project_id: &str,
        proposal_id: &str,
    ) -> Result<Option<Proposal>> {
        let json_path = self
            .proposals_dir(project_id)
            .join(format!("{proposal_id}.json"));
        if !json_path.exists() {
            return Ok(None);
        }
        let proposal = read_json::<Proposal>(&json_path)
            .await
            .with_context(|| format!("failed to read proposal {proposal_id}"))?;
        Ok(Some(proposal))
    }

    /// Write (create or overwrite) `{proposal_id}.json`.
    pub async fn save_proposal(&self, proposal: &Proposal) -> Result<()> {
        let dir = self.proposals_dir(&proposal.project_id);
        fs::create_dir_all(&dir)
            .await
            .with_context(|| format!("failed to create proposals directory: {}", dir.display()))?;
        let json_path = dir.join(format!("{}.json", proposal.id));
        write_json(&json_path, proposal)
            .await
            .with_context(|| format!("failed to save proposal {}", proposal.id))?;
        Ok(())
    }

    /// Remove a proposal JSON file.
    pub async fn delete_proposal(&self, project_id: &str, proposal_id: &str) -> Result<()> {
        let json_path = self
            .proposals_dir(project_id)
            .join(format!("{proposal_id}.json"));
        if json_path.exists() {
            fs::remove_file(&json_path).await.with_context(|| {
                format!("failed to delete proposal file: {}", json_path.display())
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
    use crate::domain::project::proposal::{
        EstimatedEffort, Impact, ProposalCategory, ProposalKind, ProposalOrigin,
    };
    use chrono::Utc;

    fn sample_proposal(project_id: &str, proposal_id: &str, status: ProposalStatus) -> Proposal {
        Proposal {
            id: proposal_id.to_string(),
            project_id: project_id.to_string(),
            source_department_id: "dept-backend".into(),
            source_agent_id: "agent-001".into(),
            target_department_ids: vec!["dept-frontend".into()],
            title: format!("Proposal {proposal_id}"),
            description: "A test proposal".into(),
            reason: "Testing".into(),
            estimated_impact: Impact::Medium,
            proposal_kind: ProposalKind::Task,
            category: ProposalCategory::General,
            origin: ProposalOrigin::Manual,
            confidence_score: 0.5,
            risk_score: 0.0,
            estimated_effort: EstimatedEffort::Small,
            source_signals: vec![],
            execution_plan_summary: None,
            suggested_task_count: 1,
            requires_user_review: false,
            cli_enriched: false,
            fingerprint: String::new(),
            status,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        }
    }

    #[tokio::test]
    async fn save_and_get_proposal() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProposalStore::new(tmp.path().to_path_buf());
        let proposal = sample_proposal("p1", "prop-1", ProposalStatus::Pending);

        store.save_proposal(&proposal).await.unwrap();
        let loaded = store.get_proposal("p1", "prop-1").await.unwrap();
        assert!(loaded.is_some());
        assert_eq!(loaded.unwrap().title, "Proposal prop-1");
    }

    #[tokio::test]
    async fn list_proposals_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProposalStore::new(tmp.path().to_path_buf());
        let proposals = store.list_proposals("p1").await.unwrap();
        assert!(proposals.is_empty());
    }

    #[tokio::test]
    async fn list_pending_proposals() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProposalStore::new(tmp.path().to_path_buf());

        store
            .save_proposal(&sample_proposal("p1", "prop-1", ProposalStatus::Pending))
            .await
            .unwrap();
        store
            .save_proposal(&sample_proposal("p1", "prop-2", ProposalStatus::Approved))
            .await
            .unwrap();
        store
            .save_proposal(&sample_proposal("p1", "prop-3", ProposalStatus::Pending))
            .await
            .unwrap();

        let pending = store.list_pending_proposals("p1").await.unwrap();
        assert_eq!(pending.len(), 2);
        for p in &pending {
            assert_eq!(p.status, ProposalStatus::Pending);
        }
    }

    #[tokio::test]
    async fn get_nonexistent_proposal() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProposalStore::new(tmp.path().to_path_buf());
        let result = store.get_proposal("p1", "nope").await.unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn delete_proposal() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProposalStore::new(tmp.path().to_path_buf());
        let proposal = sample_proposal("p1", "prop-1", ProposalStatus::Pending);

        store.save_proposal(&proposal).await.unwrap();
        assert!(store.get_proposal("p1", "prop-1").await.unwrap().is_some());

        store.delete_proposal("p1", "prop-1").await.unwrap();
        assert!(store.get_proposal("p1", "prop-1").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn delete_nonexistent_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let store = ProposalStore::new(tmp.path().to_path_buf());
        store.delete_proposal("p1", "nope").await.unwrap();
    }
}
