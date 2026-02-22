use std::{env, path::PathBuf};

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
    pub guideline_source_path: Option<PathBuf>,
    pub default_guideline_source_path: PathBuf,
    pub fallback_guideline_source_path: PathBuf,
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

        let guideline_source_path = env::var("AGENT_COMPANY_GUIDELINE_PATH")
            .ok()
            .map(PathBuf::from);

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
            guideline_source_path,
            default_guideline_source_path: discover_default_guideline_path(),
            fallback_guideline_source_path: discover_fallback_guideline_path(),
        }
    }

    pub fn bind_address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    pub fn guideline_candidates(&self) -> Vec<PathBuf> {
        let mut candidates = Vec::new();

        if let Some(path) = self.guideline_source_path.as_ref() {
            candidates.push(path.clone());
        }

        candidates.push(self.default_guideline_source_path.clone());
        candidates.push(self.fallback_guideline_source_path.clone());

        let mut deduped = Vec::new();
        for candidate in candidates {
            if deduped
                .iter()
                .any(|existing: &PathBuf| existing == &candidate)
            {
                continue;
            }
            deduped.push(candidate);
        }

        deduped
    }
}

fn discover_fallback_guideline_path() -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let direct_root = cwd.join("AGENTS.md");
    if direct_root.exists() {
        return direct_root;
    }

    let parent_root = cwd.join("../AGENTS.md");
    if parent_root.exists() {
        return parent_root;
    }

    PathBuf::from("../AGENTS.md")
}

fn discover_default_guideline_path() -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    for candidate in [cwd.join("AGENTS.md"), cwd.join("../AGENTS.md")] {
        if candidate.exists() {
            return candidate;
        }
    }

    cwd.join("AGENTS.md")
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
        if resolved.join("cli.py").exists() && resolved.join("pyproject.toml").exists() {
            return Some(resolved);
        }
        return None;
    }

    for candidate in [cwd.join("rag-engine"), cwd.join("../rag-engine")] {
        if candidate.join("cli.py").exists() && candidate.join("pyproject.toml").exists() {
            return Some(candidate);
        }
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
