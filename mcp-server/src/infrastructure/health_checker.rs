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

#[derive(Debug, Clone, Serialize)]
pub struct CircuitBreakerStatus {
    pub provider_name: String,
    pub consecutive_failures: u32,
    pub is_circuit_open: bool,
    pub disabled_until: Option<DateTime<Utc>>,
}

pub struct HealthChecker {
    statuses: Arc<RwLock<HashMap<String, ProviderHealthStatus>>>,
    client: reqwest::Client,
    consecutive_failures: Arc<RwLock<HashMap<String, u32>>>,
    disabled_until: Arc<RwLock<HashMap<String, DateTime<Utc>>>>,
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
            consecutive_failures: Arc::new(RwLock::new(HashMap::new())),
            disabled_until: Arc::new(RwLock::new(HashMap::new())),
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

    /// Check if the circuit is open (provider is disabled) for the given provider.
    /// Returns true if the provider has >= 3 consecutive failures or is in the disabled window.
    pub async fn is_circuit_open(&self, name: &str) -> bool {
        // Check disabled_until first
        {
            let disabled = self.disabled_until.read().await;
            if let Some(&until) = disabled.get(name) {
                if Utc::now() < until {
                    return true;
                }
            }
        }
        // Check consecutive failures
        let failures = self.consecutive_failures.read().await;
        failures.get(name).copied().unwrap_or(0) >= 3
    }

    /// Non-blocking version of is_circuit_open.
    pub fn is_circuit_open_sync(&self, name: &str) -> bool {
        // Check disabled_until first
        if let Ok(disabled) = self.disabled_until.try_read() {
            if let Some(&until) = disabled.get(name) {
                if Utc::now() < until {
                    return true;
                }
            }
        }
        if let Ok(failures) = self.consecutive_failures.try_read() {
            return failures.get(name).copied().unwrap_or(0) >= 3;
        }
        false // Lock contended — assume closed
    }

    /// Record a successful call to a provider, resetting its failure counter.
    pub async fn record_success(&self, name: &str) {
        let mut failures = self.consecutive_failures.write().await;
        failures.remove(name);
        let mut disabled = self.disabled_until.write().await;
        disabled.remove(name);
    }

    /// Record a failed call to a provider. After 3 consecutive failures,
    /// the circuit opens and the provider is disabled for 5 minutes.
    pub async fn record_failure(&self, name: &str) {
        let mut failures = self.consecutive_failures.write().await;
        let count = failures.entry(name.to_string()).or_insert(0);
        *count += 1;
        if *count >= 3 {
            let mut disabled = self.disabled_until.write().await;
            disabled.insert(
                name.to_string(),
                Utc::now() + chrono::Duration::minutes(5),
            );
        }
    }

    /// Get circuit breaker statuses for all known providers.
    pub async fn get_circuit_statuses(&self) -> Vec<CircuitBreakerStatus> {
        let statuses = self.statuses.read().await;
        let failures = self.consecutive_failures.read().await;
        let disabled = self.disabled_until.read().await;

        statuses
            .keys()
            .map(|name| {
                let fail_count = failures.get(name).copied().unwrap_or(0);
                let until = disabled.get(name).copied();
                let is_open = fail_count >= 3
                    || until.map(|u| Utc::now() < u).unwrap_or(false);
                CircuitBreakerStatus {
                    provider_name: name.clone(),
                    consecutive_failures: fail_count,
                    is_circuit_open: is_open,
                    disabled_until: until,
                }
            })
            .collect()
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

    #[tokio::test]
    async fn circuit_breaker_opens_after_3_failures() {
        let checker = HealthChecker::new();
        checker.register_endpoint("test", "http://localhost:9999").await;

        assert!(!checker.is_circuit_open("test").await);

        checker.record_failure("test").await;
        assert!(!checker.is_circuit_open("test").await);

        checker.record_failure("test").await;
        assert!(!checker.is_circuit_open("test").await);

        checker.record_failure("test").await;
        assert!(checker.is_circuit_open("test").await);
    }

    #[tokio::test]
    async fn circuit_breaker_resets_on_success() {
        let checker = HealthChecker::new();
        checker.register_endpoint("test", "http://localhost:9999").await;

        // Open the circuit
        for _ in 0..3 {
            checker.record_failure("test").await;
        }
        assert!(checker.is_circuit_open("test").await);

        // Reset
        checker.record_success("test").await;
        assert!(!checker.is_circuit_open("test").await);
    }

    #[tokio::test]
    async fn get_circuit_statuses_returns_all() {
        let checker = HealthChecker::new();
        checker.register_endpoint("provider-a", "http://a:1234").await;
        checker.register_endpoint("provider-b", "http://b:1234").await;

        checker.record_failure("provider-a").await;
        checker.record_failure("provider-a").await;
        checker.record_failure("provider-a").await;

        let statuses = checker.get_circuit_statuses().await;
        assert_eq!(statuses.len(), 2);

        let a = statuses.iter().find(|s| s.provider_name == "provider-a").unwrap();
        assert!(a.is_circuit_open);
        assert_eq!(a.consecutive_failures, 3);

        let b = statuses.iter().find(|s| s.provider_name == "provider-b").unwrap();
        assert!(!b.is_circuit_open);
        assert_eq!(b.consecutive_failures, 0);
    }
}
