use std::{env, path::PathBuf};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub web_dist_dir: Option<PathBuf>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let host = env::var("AGENT_COMPANY_API_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("AGENT_COMPANY_API_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(4070);

        Self {
            host,
            port,
            web_dist_dir: discover_web_dist_dir(),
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

    [cwd.join("web/dist"), cwd.join("../web/dist")]
        .into_iter()
        .find(|candidate| candidate.join("index.html").exists())
}
