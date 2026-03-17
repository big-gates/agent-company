use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize)]
pub struct ProviderHealthStatus {
    pub name: String,
    pub endpoint: String,
    pub is_healthy: bool,
    pub latency_ms: Option<u64>,
    pub available_models: Vec<String>,
    pub last_checked: DateTime<Utc>,
    pub error: Option<String>,
}

pub struct HealthChecker {
    statuses: Arc<RwLock<HashMap<String, ProviderHealthStatus>>>,
    client: reqwest::Client,
}

impl HealthChecker {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap_or_default();
        Self {
            statuses: Arc::new(RwLock::new(HashMap::new())),
            client,
        }
    }

    pub async fn register_endpoint(&self, name: &str, endpoint: &str) {
        let mut statuses = self.statuses.write().await;
        statuses.entry(name.to_string()).or_insert(ProviderHealthStatus {
            name: name.to_string(),
            endpoint: endpoint.to_string(),
            is_healthy: false,
            latency_ms: None,
            available_models: vec![],
            last_checked: Utc::now(),
            error: Some("Not yet checked".to_string()),
        });
    }

    pub async fn check_endpoint(&self, name: &str, endpoint: &str) -> ProviderHealthStatus {
        let url = format!("{}/v1/models", endpoint.trim_end_matches('/'));
        let start = Instant::now();

        let result = self.client.get(&url).send().await;
        let latency_ms = start.elapsed().as_millis() as u64;

        let status = match result {
            Ok(resp) if resp.status().is_success() => {
                let models = match resp.json::<serde_json::Value>().await {
                    Ok(val) => val
                        .get("data")
                        .and_then(|d| d.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|m| m.get("id").and_then(|id| id.as_str()))
                                .map(|s| s.to_string())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default(),
                    Err(_) => vec![],
                };
                ProviderHealthStatus {
                    name: name.to_string(),
                    endpoint: endpoint.to_string(),
                    is_healthy: true,
                    latency_ms: Some(latency_ms),
                    available_models: models,
                    last_checked: Utc::now(),
                    error: None,
                }
            }
            Ok(resp) => ProviderHealthStatus {
                name: name.to_string(),
                endpoint: endpoint.to_string(),
                is_healthy: false,
                latency_ms: Some(latency_ms),
                available_models: vec![],
                last_checked: Utc::now(),
                error: Some(format!("HTTP {}", resp.status())),
            },
            Err(e) => ProviderHealthStatus {
                name: name.to_string(),
                endpoint: endpoint.to_string(),
                is_healthy: false,
                latency_ms: None,
                available_models: vec![],
                last_checked: Utc::now(),
                error: Some(e.to_string()),
            },
        };

        let mut statuses = self.statuses.write().await;
        statuses.insert(name.to_string(), status.clone());
        status
    }

    pub async fn check_all(&self) {
        let endpoints: Vec<(String, String)> = {
            let statuses = self.statuses.read().await;
            statuses
                .values()
                .map(|s| (s.name.clone(), s.endpoint.clone()))
                .collect()
        };

        for (name, endpoint) in endpoints {
            self.check_endpoint(&name, &endpoint).await;
        }
    }

    pub async fn get_all_statuses(&self) -> Vec<ProviderHealthStatus> {
        let statuses = self.statuses.read().await;
        statuses.values().cloned().collect()
    }

    pub async fn is_healthy(&self, endpoint: &str) -> bool {
        let statuses = self.statuses.read().await;
        statuses
            .values()
            .any(|s| s.endpoint == endpoint && s.is_healthy)
    }

    /// Non-blocking health check using try_read. Returns true if lock is contended (assume healthy).
    pub fn is_healthy_sync(&self, endpoint: &str) -> bool {
        match self.statuses.try_read() {
            Ok(statuses) => statuses
                .values()
                .any(|s| s.endpoint == endpoint && s.is_healthy),
            Err(_) => true, // Lock contended — assume healthy
        }
    }

    pub fn start_background_loop(self: &Arc<Self>) {
        let checker = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                checker.check_all().await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn register_and_get_statuses() {
        let checker = HealthChecker::new();
        checker
            .register_endpoint("test", "http://localhost:9999")
            .await;
        let statuses = checker.get_all_statuses().await;
        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].name, "test");
        assert!(!statuses[0].is_healthy);
    }

    #[tokio::test]
    async fn check_unreachable_endpoint() {
        let checker = HealthChecker::new();
        let status = checker
            .check_endpoint("bad", "http://127.0.0.1:1")
            .await;
        assert!(!status.is_healthy);
        assert!(status.error.is_some());
    }

    #[tokio::test]
    async fn is_healthy_returns_false_for_unknown() {
        let checker = HealthChecker::new();
        assert!(!checker.is_healthy("http://nonexistent:1234").await);
    }
}
