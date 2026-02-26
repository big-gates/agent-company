use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use serde_yaml::Value;
use tokio::{
    fs::{self, OpenOptions},
    time::sleep,
};

use crate::application::errors::ApplicationError;

const DEFAULT_STATS_COMMENT_MARKER: &str =
    "\n# ──────────────────────────────────────────────────────\n# 통계 요약";
const DEFAULT_STATS_KEY_MARKER: &str = "\nstats:\n";
const MANIFEST_LOCK_RETRY_MAX: usize = 200;
const MANIFEST_LOCK_RETRY_DELAY_MS: u64 = 25;

pub(super) struct ManifestEntrySpec<'a> {
    pub entry_id: &'a str,
    pub domain: &'a str,
    pub subdomain: Option<&'a str>,
    pub relative_path: &'a str,
    pub tags: &'a [String],
    pub insert_before_marker: Option<&'a str>,
}

struct ManifestWriteLock {
    lock_path: PathBuf,
}

impl ManifestWriteLock {
    async fn acquire(manifest_path: &Path) -> Result<Self, ApplicationError> {
        let lock_path = PathBuf::from(format!("{}.lock", manifest_path.to_string_lossy()));
        for _attempt in 0..MANIFEST_LOCK_RETRY_MAX {
            match OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&lock_path)
                .await
            {
                Ok(_) => {
                    return Ok(Self { lock_path });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    sleep(Duration::from_millis(MANIFEST_LOCK_RETRY_DELAY_MS)).await;
                }
                Err(error) => {
                    return Err(ApplicationError::Io(format!(
                        "index-manifest lock 획득 실패: {}",
                        error
                    )));
                }
            }
        }

        Err(ApplicationError::Runtime(
            "index-manifest lock 획득 타임아웃".to_string(),
        ))
    }
}

impl Drop for ManifestWriteLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.lock_path);
    }
}

fn normalize_kb_path(relative_path: &str) -> String {
    let normalized = relative_path
        .trim()
        .trim_start_matches('/')
        .replace('\\', "/");
    if normalized.starts_with("knowledge-base/") {
        normalized
    } else {
        format!("knowledge-base/{}", normalized)
    }
}

fn parse_manifest_yaml(raw: &str) -> Result<Value, ApplicationError> {
    serde_yaml::from_str(raw).map_err(ApplicationError::from)
}

fn manifest_contains_path(manifest: &Value, target_path: &str) -> bool {
    let Some(root) = manifest.as_mapping() else {
        return false;
    };
    let key = Value::String("index_entries".to_string());
    let Some(entries) = root.get(&key).and_then(Value::as_sequence) else {
        return false;
    };
    let path_key = Value::String("path".to_string());

    entries.iter().any(|entry| {
        entry
            .as_mapping()
            .and_then(|mapping| mapping.get(&path_key))
            .and_then(Value::as_str)
            .is_some_and(|value| value == target_path)
    })
}

fn ensure_index_entries_exists(manifest: &Value) -> Result<(), ApplicationError> {
    let Some(root) = manifest.as_mapping() else {
        return Err(ApplicationError::Validation(
            "index-manifest.yaml 루트 구조가 mapping이 아닙니다.".to_string(),
        ));
    };
    let key = Value::String("index_entries".to_string());
    if root.get(&key).and_then(Value::as_sequence).is_none() {
        return Err(ApplicationError::Validation(
            "index-manifest.yaml에 index_entries 시퀀스가 없습니다.".to_string(),
        ));
    }
    Ok(())
}

fn render_manifest_entry(spec: &ManifestEntrySpec<'_>, path_value: &str) -> String {
    let mut tags = spec
        .tags
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .collect::<Vec<_>>();
    tags.sort();
    tags.dedup();
    let tags_line = tags
        .iter()
        .map(|tag| format!("\"{}\"", tag.replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(", ");

    let mut lines = vec![
        format!("  - id: \"{}\"", spec.entry_id.replace('"', "\\\"")),
        format!("    domain: \"{}\"", spec.domain.replace('"', "\\\"")),
    ];
    if let Some(subdomain) = spec.subdomain {
        lines.push(format!(
            "    subdomain: \"{}\"",
            subdomain.replace('"', "\\\"")
        ));
    }
    lines.push(format!("    path: \"{}\"", path_value.replace('"', "\\\"")));
    lines.push(format!("    tags: [{}]", tags_line));
    lines.join("\n")
}

fn insert_entry(raw: &str, entry: &str, marker: Option<&str>) -> String {
    let primary_marker = marker.unwrap_or(DEFAULT_STATS_COMMENT_MARKER);
    let next = if let Some(index) = raw.find(primary_marker) {
        let head = raw[..index].trim_end_matches('\n');
        let tail = &raw[index..];
        format!("{head}\n\n{entry}\n{tail}")
    } else if let Some(index) = raw.find(DEFAULT_STATS_KEY_MARKER) {
        let head = raw[..index].trim_end_matches('\n');
        let tail = &raw[index..];
        format!("{head}\n\n{entry}\n{tail}")
    } else {
        let head = raw.trim_end_matches('\n');
        format!("{head}\n\n{entry}\n")
    };
    next
}

pub(super) async fn ensure_index_manifest_entry(
    manifest_path: &Path,
    spec: ManifestEntrySpec<'_>,
) -> Result<bool, ApplicationError> {
    if !manifest_path.exists() {
        return Ok(false);
    }

    let _lock = ManifestWriteLock::acquire(manifest_path).await?;
    let raw = fs::read_to_string(manifest_path).await?;
    let manifest = parse_manifest_yaml(&raw)?;
    ensure_index_entries_exists(&manifest)?;

    let path_value = normalize_kb_path(spec.relative_path);
    if manifest_contains_path(&manifest, &path_value) {
        return Ok(false);
    }

    let entry = render_manifest_entry(&spec, &path_value);
    let next = insert_entry(&raw, &entry, spec.insert_before_marker);
    fs::write(manifest_path, next).await?;
    Ok(true)
}
