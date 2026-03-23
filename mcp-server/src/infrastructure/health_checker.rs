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

/// Circuit breaker state for a provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CircuitState {
    /// Normal operation — requests are allowed.
    Closed,
    /// Provider is disabled — all requests are blocked until `disabled_until`.
    Open,
    /// Provider is being probed — one request is allowed to test recovery.
    HalfOpen,
}

#[derive(Debug, Clone, Serialize)]
pub struct CircuitBreakerStatus {
    pub provider_name: String,
    pub consecutive_failures: u32,
    pub is_circuit_open: bool,
    pub state: CircuitState,
    pub disabled_until: Option<DateTime<Utc>>,
    /// Number of times the circuit has re-opened after a half-open probe failure.
    pub reopen_count: u32,
}

pub struct HealthChecker {
    statuses: Arc<RwLock<HashMap<String, ProviderHealthStatus>>>,
    client: reqwest::Client,
    consecutive_failures: Arc<RwLock<HashMap<String, u32>>>,
    disabled_until: Arc<RwLock<HashMap<String, DateTime<Utc>>>>,
    /// Tracks the circuit state (Closed, Open, HalfOpen) per provider.
    circuit_states: Arc<RwLock<HashMap<String, CircuitState>>>,
    /// Tracks the number of times a circuit has re-opened (for exponential backoff).
    reopen_counts: Arc<RwLock<HashMap<String, u32>>>,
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
            circuit_states: Arc::new(RwLock::new(HashMap::new())),
            reopen_counts: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn register_endpoint(&self, name: &str, endpoint: &str) {
        let mut statuses = self.statuses.write().await;
        statuses
            .entry(name.to_string())
            .or_insert(ProviderHealthStatus {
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
    /// Returns true if fully open; false if closed or half-open (probe allowed).
    pub async fn is_circuit_open(&self, name: &str) -> bool {
        // Check if the disabled window has expired → transition to HalfOpen
        {
            let disabled = self.disabled_until.read().await;
            if let Some(&until) = disabled.get(name) {
                if Utc::now() < until {
                    return true; // Still in disabled window
                }
                // Window expired — check if we should transition to HalfOpen
                drop(disabled);
                let states = self.circuit_states.read().await;
                if states.get(name) == Some(&CircuitState::Open) {
                    drop(states);
                    // Transition to HalfOpen (probe allowed)
                    let mut states = self.circuit_states.write().await;
                    states.insert(name.to_string(), CircuitState::HalfOpen);
                    return false; // Allow one probe
                }
            }
        }
        // Check consecutive failures
        let failures = self.consecutive_failures.read().await;
        let fail_count = failures.get(name).copied().unwrap_or(0);
        if fail_count >= 3 {
            let states = self.circuit_states.read().await;
            // If HalfOpen, allow probe
            if states.get(name) == Some(&CircuitState::HalfOpen) {
                return false;
            }
            return true;
        }
        false
    }

    /// Non-blocking version of is_circuit_open.
    pub fn is_circuit_open_sync(&self, name: &str) -> bool {
        if let Ok(disabled) = self.disabled_until.try_read() {
            if let Some(&until) = disabled.get(name) {
                if Utc::now() < until {
                    return true;
                }
            }
        }
        if let Ok(failures) = self.consecutive_failures.try_read() {
            let count = failures.get(name).copied().unwrap_or(0);
            if count >= 3 {
                if let Ok(states) = self.circuit_states.try_read() {
                    if states.get(name) == Some(&CircuitState::HalfOpen) {
                        return false; // Allow probe
                    }
                }
                return true;
            }
        }
        false // Lock contended — assume closed
    }

    /// Record a successful call to a provider, resetting its failure counter.
    /// If in HalfOpen state, transitions to Closed.
    pub async fn record_success(&self, name: &str) {
        let mut failures = self.consecutive_failures.write().await;
        failures.remove(name);
        let mut disabled = self.disabled_until.write().await;
        disabled.remove(name);
        let mut states = self.circuit_states.write().await;
        let was_half_open = states.get(name) == Some(&CircuitState::HalfOpen);
        states.insert(name.to_string(), CircuitState::Closed);
        if was_half_open {
            // Reset reopen count on successful recovery
            let mut reopens = self.reopen_counts.write().await;
            reopens.remove(name);
            tracing::info!(provider = %name, "Circuit breaker recovered: HalfOpen → Closed");
        }
    }

    /// Record a failed call to a provider. After 3 consecutive failures,
    /// the circuit opens. If in HalfOpen state, re-opens with exponential backoff.
    pub async fn record_failure(&self, name: &str) {
        let mut failures = self.consecutive_failures.write().await;
        let count = failures.entry(name.to_string()).or_insert(0);
        *count += 1;

        let mut states = self.circuit_states.write().await;
        let is_half_open = states.get(name) == Some(&CircuitState::HalfOpen);

        if is_half_open {
            // HalfOpen probe failed → re-Open with exponential backoff
            states.insert(name.to_string(), CircuitState::Open);
            let mut reopens = self.reopen_counts.write().await;
            let reopen_count = reopens.entry(name.to_string()).or_insert(0);
            *reopen_count += 1;
            // Exponential backoff: 5 min * 2^(reopen_count - 1), max 60 min
            let backoff_minutes = (5i64 * (1i64 << (*reopen_count - 1).min(3))).min(60);
            let mut disabled = self.disabled_until.write().await;
            disabled.insert(
                name.to_string(),
                Utc::now() + chrono::Duration::minutes(backoff_minutes),
            );
            tracing::warn!(
                provider = %name,
                reopen_count = *reopen_count,
                backoff_minutes = backoff_minutes,
                "Circuit breaker half-open probe failed → re-Open with backoff"
            );
        } else if *count >= 3 {
            states.insert(name.to_string(), CircuitState::Open);
            let mut disabled = self.disabled_until.write().await;
            disabled.insert(name.to_string(), Utc::now() + chrono::Duration::minutes(5));
        }
    }

    /// Manually reset the circuit breaker for a provider to Closed state.
    pub async fn reset_circuit(&self, name: &str) {
        let mut failures = self.consecutive_failures.write().await;
        failures.remove(name);
        let mut disabled = self.disabled_until.write().await;
        disabled.remove(name);
        let mut states = self.circuit_states.write().await;
        states.insert(name.to_string(), CircuitState::Closed);
        let mut reopens = self.reopen_counts.write().await;
        reopens.remove(name);
        tracing::info!(provider = %name, "Circuit breaker manually reset to Closed");
    }

    /// Get circuit breaker statuses for all known providers.
    pub async fn get_circuit_statuses(&self) -> Vec<CircuitBreakerStatus> {
        let statuses = self.statuses.read().await;
        let failures = self.consecutive_failures.read().await;
        let disabled = self.disabled_until.read().await;
        let states = self.circuit_states.read().await;
        let reopens = self.reopen_counts.read().await;

        statuses
            .keys()
            .map(|name| {
                let fail_count = failures.get(name).copied().unwrap_or(0);
                let until = disabled.get(name).copied();
                let state = states.get(name).cloned().unwrap_or(CircuitState::Closed);
                let is_open = state == CircuitState::Open
                    || (fail_count >= 3 && state != CircuitState::HalfOpen);
                let reopen_count = reopens.get(name).copied().unwrap_or(0);
                CircuitBreakerStatus {
                    provider_name: name.clone(),
                    consecutive_failures: fail_count,
                    is_circuit_open: is_open,
                    state,
                    disabled_until: until,
                    reopen_count,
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
                // Auto-transition expired Open circuits to HalfOpen
                checker.auto_transition_half_open().await;
            }
        });
    }

    /// Check all Open circuits and transition to HalfOpen if their disabled window expired.
    async fn auto_transition_half_open(&self) {
        let disabled = self.disabled_until.read().await;
        let now = Utc::now();
        let expired: Vec<String> = disabled
            .iter()
            .filter(|(_, until)| now >= **until)
            .map(|(name, _)| name.clone())
            .collect();
        drop(disabled);

        if expired.is_empty() {
            return;
        }

        let mut states = self.circuit_states.write().await;
        for name in expired {
            if states.get(&name) == Some(&CircuitState::Open) {
                states.insert(name.clone(), CircuitState::HalfOpen);
                tracing::info!(provider = %name, "Circuit breaker auto-transitioned: Open → HalfOpen");
            }
        }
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
        let status = checker.check_endpoint("bad", "http://127.0.0.1:1").await;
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
        checker
            .register_endpoint("test", "http://localhost:9999")
            .await;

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
        checker
            .register_endpoint("test", "http://localhost:9999")
            .await;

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
    async fn circuit_breaker_half_open_recovery() {
        let checker = HealthChecker::new();
        checker
            .register_endpoint("test", "http://localhost:9999")
            .await;

        // Open the circuit
        for _ in 0..3 {
            checker.record_failure("test").await;
        }
        assert!(checker.is_circuit_open("test").await);

        // Simulate disabled window expiry by clearing it
        {
            let mut disabled = checker.disabled_until.write().await;
            disabled.insert(
                "test".to_string(),
                Utc::now() - chrono::Duration::seconds(1),
            );
        }

        // Circuit should transition to HalfOpen and allow probe
        assert!(!checker.is_circuit_open("test").await);
        {
            let states = checker.circuit_states.read().await;
            assert_eq!(states.get("test"), Some(&CircuitState::HalfOpen));
        }

        // Success during HalfOpen → Closed
        checker.record_success("test").await;
        {
            let states = checker.circuit_states.read().await;
            assert_eq!(states.get("test"), Some(&CircuitState::Closed));
        }
        assert!(!checker.is_circuit_open("test").await);
    }

    #[tokio::test]
    async fn circuit_breaker_half_open_failure_backoff() {
        let checker = HealthChecker::new();
        checker
            .register_endpoint("test", "http://localhost:9999")
            .await;

        // Open the circuit
        for _ in 0..3 {
            checker.record_failure("test").await;
        }

        // Transition to HalfOpen
        {
            let mut states = checker.circuit_states.write().await;
            states.insert("test".to_string(), CircuitState::HalfOpen);
        }

        // Fail during HalfOpen → re-Open with backoff
        checker.record_failure("test").await;
        {
            let states = checker.circuit_states.read().await;
            assert_eq!(states.get("test"), Some(&CircuitState::Open));
        }
        {
            let reopens = checker.reopen_counts.read().await;
            assert_eq!(reopens.get("test").copied(), Some(1));
        }
    }

    #[tokio::test]
    async fn manual_reset_circuit() {
        let checker = HealthChecker::new();
        checker
            .register_endpoint("test", "http://localhost:9999")
            .await;

        for _ in 0..3 {
            checker.record_failure("test").await;
        }
        assert!(checker.is_circuit_open("test").await);

        checker.reset_circuit("test").await;
        assert!(!checker.is_circuit_open("test").await);
        {
            let states = checker.circuit_states.read().await;
            assert_eq!(states.get("test"), Some(&CircuitState::Closed));
        }
    }

    #[tokio::test]
    async fn get_circuit_statuses_returns_all() {
        let checker = HealthChecker::new();
        checker
            .register_endpoint("provider-a", "http://a:1234")
            .await;
        checker
            .register_endpoint("provider-b", "http://b:1234")
            .await;

        checker.record_failure("provider-a").await;
        checker.record_failure("provider-a").await;
        checker.record_failure("provider-a").await;

        let statuses = checker.get_circuit_statuses().await;
        assert_eq!(statuses.len(), 2);

        let a = statuses
            .iter()
            .find(|s| s.provider_name == "provider-a")
            .unwrap();
        assert!(a.is_circuit_open);
        assert_eq!(a.consecutive_failures, 3);
        assert_eq!(a.state, CircuitState::Open);

        let b = statuses
            .iter()
            .find(|s| s.provider_name == "provider-b")
            .unwrap();
        assert!(!b.is_circuit_open);
        assert_eq!(b.consecutive_failures, 0);
        assert_eq!(b.state, CircuitState::Closed);
    }
}
