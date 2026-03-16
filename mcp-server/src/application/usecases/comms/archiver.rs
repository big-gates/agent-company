use std::path::Path;

use anyhow::{Context, Result};
use chrono::Utc;

use super::scanner::CommsMessage;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Move processed comms files to `archive/{YYYY-MM}/{dept-slug}/{type}/`.
pub(crate) async fn archive_messages(
    comms_root: &Path,
    dept_slug: &str,
    messages: &[CommsMessage],
) -> Result<u32> {
    let month = Utc::now().format("%Y-%m").to_string();
    let mut count = 0u32;

    for msg in messages {
        let type_dir = match msg.message_type {
            super::scanner::CommsType::Share => "share",
            super::scanner::CommsType::Propose => "propose",
            super::scanner::CommsType::Suggest => "suggest",
        };

        let archive_dir = comms_root
            .join("archive")
            .join(&month)
            .join(dept_slug)
            .join(type_dir);

        tokio::fs::create_dir_all(&archive_dir)
            .await
            .with_context(|| format!("failed to create archive dir: {}", archive_dir.display()))?;

        let file_name = msg
            .file_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "message.md".to_string());

        let dest = archive_dir.join(&file_name);

        // Try rename first (same filesystem), fall back to copy+delete
        if tokio::fs::rename(&msg.file_path, &dest).await.is_err() {
            tokio::fs::copy(&msg.file_path, &dest)
                .await
                .with_context(|| {
                    format!(
                        "failed to archive {} -> {}",
                        msg.file_path.display(),
                        dest.display()
                    )
                })?;
            let _ = tokio::fs::remove_file(&msg.file_path).await;
        }

        count += 1;
    }

    Ok(count)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::comms::scanner::{CommsImpact, CommsType};
    use std::path::PathBuf;

    #[tokio::test]
    async fn archive_moves_file() {
        let tmp = tempfile::tempdir().unwrap();
        let comms_root = tmp.path();

        // Create a source file
        let source_dir = comms_root.join("nodes/backend/share");
        tokio::fs::create_dir_all(&source_dir).await.unwrap();
        let source_file = source_dir.join("20260313-test.md");
        tokio::fs::write(&source_file, "content").await.unwrap();

        let msg = CommsMessage {
            file_path: source_file.clone(),
            message_type: CommsType::Share,
            targets: vec![],
            impact: CommsImpact::Low,
            title: "Test".to_string(),
            content: "content".to_string(),
            raw_content: "content".to_string(),
        };

        let count = archive_messages(comms_root, "backend", &[msg])
            .await
            .unwrap();
        assert_eq!(count, 1);
        assert!(!source_file.exists(), "source file should be moved");

        // Verify archive exists
        let month = Utc::now().format("%Y-%m").to_string();
        let archived = comms_root
            .join("archive")
            .join(&month)
            .join("backend")
            .join("share")
            .join("20260313-test.md");
        assert!(archived.exists());
    }
}
