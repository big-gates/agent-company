use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CommsType {
    Share,
    Propose,
    Suggest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CommsImpact {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone)]
pub(crate) struct CommsMessage {
    pub file_path: PathBuf,
    pub message_type: CommsType,
    pub targets: Vec<String>,
    pub impact: CommsImpact,
    pub title: String,
    pub content: String,
    pub raw_content: String,
}

/// YAML frontmatter shape.
#[derive(Debug, Deserialize)]
struct Frontmatter {
    #[serde(rename = "type")]
    msg_type: String,
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default = "default_impact")]
    impact: String,
}

fn default_impact() -> String {
    "medium".to_string()
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Scan a department's outbox directories for new `.md` files.
pub(crate) async fn scan_department_outbox(node_dir: &Path) -> Result<Vec<CommsMessage>> {
    let mut messages = Vec::new();

    for (dir_name, expected_type) in &[
        ("share", CommsType::Share),
        ("propose", CommsType::Propose),
        ("suggest", CommsType::Suggest),
    ] {
        let dir = node_dir.join(dir_name);
        if !dir.is_dir() {
            continue;
        }

        let mut entries = tokio::fs::read_dir(&dir)
            .await
            .with_context(|| format!("failed to read comms dir: {}", dir.display()))?;

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            match parse_comms_file(&path).await {
                Ok(mut msg) => {
                    // Enforce the type based on directory, not frontmatter
                    msg.message_type = expected_type.clone();
                    messages.push(msg);
                }
                Err(e) => {
                    tracing::warn!(
                        path = %path.display(),
                        error = %e,
                        "failed to parse comms file, skipping"
                    );
                }
            }
        }
    }

    Ok(messages)
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

async fn parse_comms_file(path: &Path) -> Result<CommsMessage> {
    let raw = tokio::fs::read_to_string(path)
        .await
        .with_context(|| format!("failed to read {}", path.display()))?;

    let (frontmatter, body) = split_frontmatter(&raw)
        .with_context(|| format!("invalid frontmatter in {}", path.display()))?;

    let fm: Frontmatter = serde_yaml::from_str(&frontmatter)
        .with_context(|| format!("failed to parse YAML frontmatter in {}", path.display()))?;

    let msg_type = match fm.msg_type.as_str() {
        "share" => CommsType::Share,
        "propose" => CommsType::Propose,
        "suggest" => CommsType::Suggest,
        other => anyhow::bail!("unknown comms type: {other}"),
    };

    let impact = match fm.impact.to_lowercase().as_str() {
        "low" => CommsImpact::Low,
        "medium" => CommsImpact::Medium,
        "high" => CommsImpact::High,
        _ => CommsImpact::Medium,
    };

    let title = extract_title(&body);
    let content = body.trim().to_string();

    Ok(CommsMessage {
        file_path: path.to_path_buf(),
        message_type: msg_type,
        targets: fm.targets,
        impact,
        title,
        content,
        raw_content: raw,
    })
}

/// Split `---\nYAML\n---\nbody` into (yaml, body).
fn split_frontmatter(text: &str) -> Option<(String, String)> {
    let trimmed = text.trim_start();
    if !trimmed.starts_with("---") {
        return None;
    }
    let after_first = &trimmed[3..];
    let end = after_first.find("\n---")?;
    let yaml = after_first[..end].trim().to_string();
    let body = after_first[end + 4..].to_string();
    Some((yaml, body))
}

/// Extract first `## ` heading as title, or first non-empty line.
fn extract_title(body: &str) -> String {
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            return heading.trim().to_string();
        }
    }
    // Fallback: first non-empty line
    body.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("(untitled)")
        .trim()
        .to_string()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_frontmatter_valid() {
        let text = "---\ntype: share\ntargets: [frontend]\n---\n\n## Hello\n\nBody here.";
        let (yaml, body) = split_frontmatter(text).unwrap();
        assert!(yaml.contains("type: share"));
        assert!(body.contains("## Hello"));
    }

    #[test]
    fn split_frontmatter_missing() {
        assert!(split_frontmatter("No frontmatter here").is_none());
    }

    #[test]
    fn extract_title_heading() {
        assert_eq!(extract_title("\n## My Title\n\nBody"), "My Title");
    }

    #[test]
    fn extract_title_fallback() {
        assert_eq!(extract_title("\nSome text\nMore"), "Some text");
    }

    #[tokio::test]
    async fn scan_empty_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let node = tmp.path().join("backend");
        tokio::fs::create_dir_all(node.join("share")).await.unwrap();
        let msgs = scan_department_outbox(&node).await.unwrap();
        assert!(msgs.is_empty());
    }

    #[tokio::test]
    async fn scan_picks_up_md_files() {
        let tmp = tempfile::tempdir().unwrap();
        let node = tmp.path().join("backend");
        tokio::fs::create_dir_all(node.join("share")).await.unwrap();
        tokio::fs::create_dir_all(node.join("propose"))
            .await
            .unwrap();

        let share_file = node.join("share/20260313-api-change.md");
        tokio::fs::write(
            &share_file,
            "---\ntype: share\ntargets: [frontend]\nimpact: high\n---\n\n## API 변경\n\n내용입니다.",
        )
        .await
        .unwrap();

        let propose_file = node.join("propose/20260313-type-update.md");
        tokio::fs::write(
            &propose_file,
            "---\ntype: propose\ntargets: [frontend]\nimpact: medium\n---\n\n## 타입 수정 요청\n\n타입을 업데이트해주세요.",
        )
        .await
        .unwrap();

        let msgs = scan_department_outbox(&node).await.unwrap();
        assert_eq!(msgs.len(), 2);

        let share_msg = msgs
            .iter()
            .find(|m| m.message_type == CommsType::Share)
            .unwrap();
        assert_eq!(share_msg.title, "API 변경");
        assert_eq!(share_msg.targets, vec!["frontend"]);
        assert_eq!(share_msg.impact, CommsImpact::High);

        let propose_msg = msgs
            .iter()
            .find(|m| m.message_type == CommsType::Propose)
            .unwrap();
        assert_eq!(propose_msg.title, "타입 수정 요청");
    }
}
