use std::{
    env, fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const DEFAULT_EVENTS_MAX_ENTRIES: usize = 1_000;
const DEFAULT_METRICS_MAX_ENTRIES: usize = 20_000;
const MIN_METRICS_ROLLING_ENTRIES: usize = 5_000;
const MIN_MODE_EXPERIMENT_APPROVAL_EVENTS: usize = 140;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub loop_interval_ms: u64,
    pub events_tail_limit: usize,
    pub events_max_entries: usize,
    pub metrics_max_entries: usize,
    pub ws_heartbeat_interval_ms: u64,
    pub ws_idle_timeout_ms: u64,
    pub web_dist_dir: Option<PathBuf>,
    pub rag_engine_root: Option<PathBuf>,
    pub rag_reindex_on_init: bool,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let host = env::var("AGENT_COMPANY_API_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("AGENT_COMPANY_API_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(4070);

        let loop_interval_ms = env::var("AGENT_COMPANY_LOOP_INTERVAL_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(1_500);

        let events_tail_limit = env::var("AGENT_COMPANY_EVENTS_TAIL_LIMIT")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(30);

        let events_max_entries = env::var("AGENT_COMPANY_EVENTS_MAX_ENTRIES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_EVENTS_MAX_ENTRIES);

        let metrics_max_entries = env::var("AGENT_COMPANY_METRICS_MAX_ENTRIES")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_METRICS_MAX_ENTRIES)
            .max(MIN_METRICS_ROLLING_ENTRIES)
            .max(MIN_MODE_EXPERIMENT_APPROVAL_EVENTS);

        let ws_heartbeat_interval_ms = env::var("AGENT_COMPANY_WS_HEARTBEAT_INTERVAL_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(15_000);

        let ws_idle_timeout_ms = env::var("AGENT_COMPANY_WS_IDLE_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(90_000);

        Self {
            host,
            port,
            loop_interval_ms,
            events_tail_limit,
            events_max_entries,
            metrics_max_entries,
            ws_heartbeat_interval_ms,
            ws_idle_timeout_ms,
            web_dist_dir: discover_web_dist_dir(),
            rag_engine_root: discover_rag_engine_root(),
            rag_reindex_on_init: env_flag("AGENT_COMPANY_RAG_REINDEX_ON_INIT", true),
        }
    }

    pub fn bind_address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

fn discover_web_dist_dir() -> Option<PathBuf> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Ok(raw) = env::var("AGENT_COMPANY_WEB_DIST_DIR") {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let parsed = PathBuf::from(trimmed);
        let resolved = if parsed.is_absolute() {
            parsed
        } else {
            cwd.join(parsed)
        };
        if resolved.join("index.html").exists() {
            return Some(resolved);
        }
        return None;
    }

    for candidate in [cwd.join("web/dist"), cwd.join("../web/dist")] {
        if candidate.join("index.html").exists() {
            return Some(candidate);
        }
    }

    None
}

fn discover_rag_engine_root() -> Option<PathBuf> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Ok(raw) = env::var("AGENT_COMPANY_RAG_ENGINE_ROOT") {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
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

    for candidate in candidates {
        if is_valid_rag_engine_root(&candidate) {
            return Some(candidate);
        }
    }

    None
}

fn is_valid_rag_engine_root(path: &Path) -> bool {
    path.join("cli.py").exists() && path.join("pyproject.toml").exists()
}

fn discover_latest_versioned_rag_engine_root(base: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(base).ok()?;
    let mut latest: Option<(std::time::SystemTime, PathBuf)> = None;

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

fn env_flag(name: &str, default: bool) -> bool {
    let Ok(raw) = env::var(name) else {
        return default;
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => default,
    }
}
