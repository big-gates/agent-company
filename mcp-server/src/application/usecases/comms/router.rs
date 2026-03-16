use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::scanner::{CommsMessage, CommsType};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(crate) struct RoutedMessage {
    pub source_dept: String,
    pub target_dept: String,
    pub destination_path: PathBuf,
    pub message: CommsMessage,
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Route `propose` messages to each target department's `received/from-{source}/` directory.
/// Also routes `share` messages to target departments' `received/from-{source}/` for explicit targeting.
pub(crate) async fn route_messages(
    comms_root: &Path,
    source_dept_slug: &str,
    messages: &[CommsMessage],
) -> Result<Vec<RoutedMessage>> {
    let mut routed = Vec::new();

    for msg in messages {
        // Only route propose and share (with explicit targets)
        let should_route = match msg.message_type {
            CommsType::Propose => true,
            CommsType::Share => !msg.targets.is_empty(),
            CommsType::Suggest => false,
        };
        if !should_route {
            continue;
        }

        for target in &msg.targets {
            let target_slug = slugify(target);
            let dest_dir = comms_root
                .join("nodes")
                .join(&target_slug)
                .join("received")
                .join(format!("from-{source_dept_slug}"));

            tokio::fs::create_dir_all(&dest_dir)
                .await
                .with_context(|| {
                    format!("failed to create received dir: {}", dest_dir.display())
                })?;

            let file_name = msg
                .file_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "message.md".to_string());

            let dest_path = dest_dir.join(&file_name);
            tokio::fs::write(&dest_path, &msg.raw_content)
                .await
                .with_context(|| format!("failed to copy comms to {}", dest_path.display()))?;

            routed.push(RoutedMessage {
                source_dept: source_dept_slug.to_string(),
                target_dept: target_slug,
                destination_path: dest_path,
                message: msg.clone(),
            });
        }
    }

    Ok(routed)
}

/// Convert a department name to a filesystem-safe slug.
pub(crate) fn slugify(name: &str) -> String {
    name.trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .replace(|c: char| !c.is_alphanumeric() && c != '-', "")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::comms::scanner::{CommsImpact, CommsType};

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Frontend Team"), "frontend-team");
        assert_eq!(slugify("ML / AI"), "ml--ai");
        assert_eq!(slugify("backend"), "backend");
    }

    #[tokio::test]
    async fn route_propose_creates_received_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let comms_root = tmp.path();

        // Create target node dir
        let target_node = comms_root.join("nodes/frontend");
        tokio::fs::create_dir_all(&target_node).await.unwrap();

        let msg = CommsMessage {
            file_path: PathBuf::from("/tmp/propose/20260313-type-update.md"),
            message_type: CommsType::Propose,
            targets: vec!["frontend".to_string()],
            impact: CommsImpact::Medium,
            title: "타입 수정 요청".to_string(),
            content: "타입을 업데이트해주세요.".to_string(),
            raw_content: "---\ntype: propose\ntargets: [frontend]\n---\n\n## 타입 수정 요청\n"
                .to_string(),
        };

        let routed = route_messages(comms_root, "backend", &[msg]).await.unwrap();
        assert_eq!(routed.len(), 1);
        assert_eq!(routed[0].target_dept, "frontend");
        assert!(routed[0].destination_path.exists());

        let content = tokio::fs::read_to_string(&routed[0].destination_path)
            .await
            .unwrap();
        assert!(content.contains("타입 수정 요청"));
    }

    #[tokio::test]
    async fn suggest_not_routed() {
        let tmp = tempfile::tempdir().unwrap();
        let msg = CommsMessage {
            file_path: PathBuf::from("/tmp/suggest/test.md"),
            message_type: CommsType::Suggest,
            targets: vec![],
            impact: CommsImpact::Low,
            title: "Self improvement".to_string(),
            content: "Content".to_string(),
            raw_content: "raw".to_string(),
        };

        let routed = route_messages(tmp.path(), "backend", &[msg]).await.unwrap();
        assert!(routed.is_empty());
    }
}
