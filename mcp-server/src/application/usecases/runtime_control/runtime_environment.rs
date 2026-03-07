use std::{
    env,
    path::{Path, PathBuf},
    process::ExitStatus,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RagReindexMode {
    Sparse,
    Hybrid,
}

impl RagReindexMode {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Sparse => "sparse",
            Self::Hybrid => "hybrid",
        }
    }

    pub(super) fn requires_local_extra(self) -> bool {
        matches!(self, Self::Hybrid)
    }
}

pub(super) fn resolve_rag_reindex_mode_runtime() -> RagReindexMode {
    let raw = env::var("AGENT_COMPANY_RAG_REINDEX_MODE").unwrap_or_default();
    if raw.trim().eq_ignore_ascii_case("hybrid") {
        RagReindexMode::Hybrid
    } else {
        RagReindexMode::Sparse
    }
}

pub(super) fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        path.metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }

    #[cfg(not(unix))]
    {
        true
    }
}

pub(super) fn find_binary_in_path(binary: &str) -> Option<PathBuf> {
    let path_value = env::var_os("PATH")?;

    for dir in env::split_paths(&path_value) {
        if cfg!(windows) {
            for suffix in windows_executable_suffixes() {
                let candidate = if suffix.is_empty() {
                    dir.join(binary)
                } else {
                    dir.join(format!("{}{}", binary, suffix))
                };

                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
            continue;
        }

        let candidate = dir.join(binary);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }

    None
}

pub(super) fn is_binary_installed(binary: &str) -> bool {
    find_binary_in_path(binary).is_some()
}

pub(super) fn resolve_uv_binary_runtime() -> Option<PathBuf> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Ok(raw) = env::var("AGENT_COMPANY_UV_BIN") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = PathBuf::from(trimmed);
            let resolved = if parsed.is_absolute() {
                parsed
            } else {
                cwd.join(parsed)
            };

            if is_executable_file(&resolved) {
                return Some(resolved);
            }
        }
    }

    let mut candidates = vec![
        PathBuf::from("/usr/local/bin/uv"),
        PathBuf::from("/opt/homebrew/bin/uv"),
    ];
    if let Some(home_dir) = resolve_user_home_dir() {
        candidates.push(home_dir.join(".local/bin/uv"));
        candidates.push(home_dir.join(".cargo/bin/uv"));
    }

    for candidate in candidates {
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }

    find_binary_in_path("uv")
}

pub(super) fn discover_rag_engine_root_runtime() -> Option<PathBuf> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Ok(raw) = env::var("AGENT_COMPANY_RAG_ENGINE_ROOT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = PathBuf::from(trimmed);
            let resolved = if parsed.is_absolute() {
                parsed
            } else {
                cwd.join(parsed)
            };
            if is_valid_rag_engine_root(&resolved) {
                return Some(resolved);
            }
        }
    }

    let mut candidates = vec![cwd.join("rag-engine"), cwd.join("../rag-engine")];

    if let Ok(current_exe) = env::current_exe()
        && let Some(exe_dir) = current_exe.parent()
    {
        candidates.push(exe_dir.join("rag-engine"));
        candidates.push(exe_dir.join("../rag-engine"));
        candidates.push(exe_dir.join("../../rag-engine"));
        candidates.push(exe_dir.join("../../../rag-engine"));
    }

    if let Some(home_dir) = resolve_user_home_dir() {
        let home_rag_root = home_dir.join(".agentCompany").join("rag-engine");
        candidates.push(home_rag_root.clone());
        candidates.push(home_rag_root.join("current"));
        if let Some(versioned) = discover_latest_versioned_rag_engine_root(&home_rag_root) {
            candidates.push(versioned);
        }
    }

    candidates
        .into_iter()
        .find(|path| is_valid_rag_engine_root(path))
}

pub(super) fn should_emit_rag_progress_line(line: &str) -> bool {
    let normalized = line.trim().to_lowercase();
    if normalized.is_empty() {
        return false;
    }

    [
        "rag",
        "reindex",
        "ingest",
        "index",
        "install",
        "download",
        "resolve",
        "build",
        "huggingface",
        "sentence-transformers",
        "bge-m3",
        "chromadb",
        "설치",
        "다운로드",
        "인덱",
        "완료",
        "실패",
        "error",
        "failed",
    ]
    .iter()
    .any(|keyword| normalized.contains(keyword))
}

pub(super) fn format_exit_status_detail(status: &ExitStatus) -> String {
    if let Some(code) = status.code() {
        return format!("exitCode={code}");
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return format!("signal={}({})", signal, signal_name(signal));
        }
    }

    "terminated-without-exit-code".to_string()
}

fn resolve_user_home_dir() -> Option<PathBuf> {
    if let Some(home) = env::var_os("HOME")
        && !home.is_empty()
    {
        return Some(PathBuf::from(home));
    }

    if let Some(user_profile) = env::var_os("USERPROFILE")
        && !user_profile.is_empty()
    {
        return Some(PathBuf::from(user_profile));
    }

    if let (Some(home_drive), Some(home_path)) = (env::var_os("HOMEDRIVE"), env::var_os("HOMEPATH"))
        && !home_drive.is_empty()
        && !home_path.is_empty()
    {
        let mut path = PathBuf::from(home_drive);
        path.push(home_path);
        return Some(path);
    }

    None
}

fn is_valid_rag_engine_root(path: &Path) -> bool {
    path.join("cli.py").exists() && path.join("pyproject.toml").exists()
}

fn is_valid_learning_engine_root(path: &Path) -> bool {
    path.join("learning_engine").join("cli.py").exists()
        && path.join("pyproject.toml").exists()
}

/// learning-engine 디렉토리를 자동 탐색한다 (rag-engine과 유사한 패턴).
pub(super) fn discover_learning_engine_root() -> Option<PathBuf> {
    if let Ok(raw) = env::var("AGENT_COMPANY_LEARNING_ENGINE_ROOT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = PathBuf::from(trimmed);
            let resolved = if parsed.is_absolute() {
                parsed
            } else {
                let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                cwd.join(parsed)
            };
            if is_valid_learning_engine_root(&resolved) {
                return Some(resolved);
            }
        }
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let candidates = vec![
        cwd.join("learning-engine"),
        cwd.join("../learning-engine"),
    ];

    candidates
        .into_iter()
        .find(|path| is_valid_learning_engine_root(path))
}

fn discover_latest_versioned_rag_engine_root(base: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(base).ok()?;
    let mut latest: Option<(SystemTime, PathBuf)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() || !is_valid_rag_engine_root(&path) {
            continue;
        }

        let modified = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .unwrap_or(UNIX_EPOCH);

        match latest.as_ref() {
            None => latest = Some((modified, path)),
            Some((current_modified, current_path))
                if modified > *current_modified
                    || (modified == *current_modified && path > *current_path) =>
            {
                latest = Some((modified, path));
            }
            _ => {}
        }
    }

    latest.map(|(_, path)| path)
}

fn windows_executable_suffixes() -> Vec<String> {
    let mut values = vec![String::new()];
    if let Some(raw) = env::var_os("PATHEXT") {
        let normalized = raw.to_string_lossy();
        for token in normalized.split(';') {
            let trimmed = token.trim();
            if trimmed.is_empty() {
                continue;
            }
            values.push(trimmed.to_string());
        }
    }

    values
}

#[cfg(unix)]
fn signal_name(signal: i32) -> &'static str {
    match signal {
        2 => "SIGINT",
        9 => "SIGKILL",
        15 => "SIGTERM",
        _ => "UNKNOWN",
    }
}
