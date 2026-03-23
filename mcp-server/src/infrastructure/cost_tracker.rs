use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CostRecord {
    pub task_id: String,
    pub department_id: String,
    pub agent_id: String,
    pub model_id: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub cost_usd: f64,
    pub latency_ms: u64,
    pub timestamp: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality_score: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CostSummary {
    pub total_cost_usd: f64,
    pub total_tokens_in: u64,
    pub total_tokens_out: u64,
    pub total_requests: u64,
    pub by_department: HashMap<String, DepartmentCost>,
    pub by_model: HashMap<String, ModelCost>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DepartmentCost {
    pub department_id: String,
    pub cost_usd: f64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub request_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ModelCost {
    pub model_id: String,
    pub cost_usd: f64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub request_count: u64,
    pub avg_latency_ms: f64,
    pub avg_quality: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimeSeriesPoint {
    pub date: String,
    pub model_id: String,
    pub avg_cost: f64,
    pub avg_quality: f64,
    pub avg_latency_ms: f64,
    pub task_count: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BudgetStatus {
    pub monthly_total: f64,
    pub monthly_limit: Option<f64>,
    pub usage_pct: f64,
    pub exceeded: bool,
    pub alert: bool,
    pub enforcement_mode: crate::domain::project::entities::BudgetEnforcementMode,
}

// ---------------------------------------------------------------------------
// CostTracker
// ---------------------------------------------------------------------------

pub struct CostTracker {
    base_dir: PathBuf,
}

impl CostTracker {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn cost_file_path(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("cost-logs")
            .join("costs.jsonl")
    }

    /// Append a cost record to the JSONL log file.
    pub async fn record(&self, project_id: &str, record: &CostRecord) -> Result<()> {
        let path = self.cost_file_path(project_id);
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .context("Failed to create cost-logs directory")?;
        }
        let line = serde_json::to_string(record).context("Failed to serialize CostRecord")? + "\n";
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .await
            .context("Failed to open cost log file")?;
        file.write_all(line.as_bytes())
            .await
            .context("Failed to write cost record")?;
        Ok(())
    }

    /// Read all cost records for a project.
    async fn read_records(&self, project_id: &str) -> Result<Vec<CostRecord>> {
        let path = self.cost_file_path(project_id);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let content = tokio::fs::read_to_string(&path)
            .await
            .context("Failed to read cost log file")?;
        let mut records = Vec::new();
        for line in content.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let record: CostRecord =
                serde_json::from_str(line).context("Failed to parse cost record line")?;
            records.push(record);
        }
        Ok(records)
    }

    /// Get aggregated cost summary for a project.
    pub async fn get_summary(&self, project_id: &str) -> Result<CostSummary> {
        let records = self.read_records(project_id).await?;
        let mut summary = CostSummary {
            total_cost_usd: 0.0,
            total_tokens_in: 0,
            total_tokens_out: 0,
            total_requests: 0,
            by_department: HashMap::new(),
            by_model: HashMap::new(),
        };

        for r in &records {
            summary.total_cost_usd += r.cost_usd;
            summary.total_tokens_in += r.tokens_in;
            summary.total_tokens_out += r.tokens_out;
            summary.total_requests += 1;

            let dept = summary
                .by_department
                .entry(r.department_id.clone())
                .or_insert_with(|| DepartmentCost {
                    department_id: r.department_id.clone(),
                    ..Default::default()
                });
            dept.cost_usd += r.cost_usd;
            dept.tokens_in += r.tokens_in;
            dept.tokens_out += r.tokens_out;
            dept.request_count += 1;

            let model = summary
                .by_model
                .entry(r.model_id.clone())
                .or_insert_with(|| ModelCost {
                    model_id: r.model_id.clone(),
                    ..Default::default()
                });
            model.cost_usd += r.cost_usd;
            model.tokens_in += r.tokens_in;
            model.tokens_out += r.tokens_out;
            model.request_count += 1;
            // Running average: avg = ((avg * (n-1)) + new) / n
            let n = model.request_count as f64;
            model.avg_latency_ms = model.avg_latency_ms * (n - 1.0) / n + r.latency_ms as f64 / n;
        }

        // Second pass: compute avg_quality from records that have quality_score
        let mut quality_sums: HashMap<String, (f64, u64)> = HashMap::new();
        for r in &records {
            if let Some(q) = r.quality_score {
                let entry = quality_sums.entry(r.model_id.clone()).or_insert((0.0, 0));
                entry.0 += q;
                entry.1 += 1;
            }
        }
        for (model_id, (sum, count)) in &quality_sums {
            if let Some(model) = summary.by_model.get_mut(model_id) {
                model.avg_quality = sum / *count as f64;
            }
        }

        Ok(summary)
    }

    /// Get cost breakdown by department.
    pub async fn get_by_department(&self, project_id: &str) -> Result<Vec<DepartmentCost>> {
        let summary = self.get_summary(project_id).await?;
        Ok(summary.by_department.into_values().collect())
    }

    /// Get cost breakdown by model.
    pub async fn get_by_model(&self, project_id: &str) -> Result<Vec<ModelCost>> {
        let summary = self.get_summary(project_id).await?;
        Ok(summary.by_model.into_values().collect())
    }

    /// Get total cost for the current month for a project.
    pub async fn get_monthly_total(&self, project_id: &str) -> Result<f64> {
        let records = self.read_records(project_id).await?;
        let now = chrono::Utc::now();
        let month_start = now.date_naive().with_day(1).unwrap_or(now.date_naive());
        let total = records
            .iter()
            .filter(|r| r.timestamp.date_naive() >= month_start)
            .map(|r| r.cost_usd)
            .sum();
        Ok(total)
    }

    /// Check budget status for a project.
    pub async fn check_budget(
        &self,
        project_id: &str,
        budget: &crate::domain::project::entities::BudgetConfig,
    ) -> Result<BudgetStatus> {
        let monthly_total = self.get_monthly_total(project_id).await?;
        let monthly_limit = budget.monthly_limit_usd.unwrap_or(f64::MAX);
        let usage_pct = if monthly_limit > 0.0 {
            monthly_total / monthly_limit
        } else {
            0.0
        };
        let exceeded = monthly_total >= monthly_limit;
        let alert = usage_pct >= budget.alert_threshold_pct;
        Ok(BudgetStatus {
            monthly_total,
            monthly_limit: budget.monthly_limit_usd,
            usage_pct,
            exceeded,
            alert,
            enforcement_mode: budget.enforcement_mode.clone(),
        })
    }

    /// Get model profiles aggregated from the last N days of records.
    pub async fn get_model_profiles(
        &self,
        project_id: &str,
        days: u32,
    ) -> Result<Vec<crate::application::usecases::task_execution::routing_optimizer::ModelProfile>>
    {
        use crate::application::usecases::task_execution::routing_optimizer::ModelProfile;
        let records = self.read_records(project_id).await?;
        let cutoff = chrono::Utc::now() - chrono::Duration::days(days as i64);
        let recent: Vec<_> = records
            .into_iter()
            .filter(|r| r.timestamp >= cutoff)
            .collect();

        let mut by_model: HashMap<String, (f64, f64, f64, u64)> = HashMap::new(); // cost_sum, quality_sum, latency_sum, count
        for r in &recent {
            let entry = by_model
                .entry(r.model_id.clone())
                .or_insert((0.0, 0.0, 0.0, 0));
            entry.0 += r.cost_usd;
            entry.1 += r.quality_score.unwrap_or(0.5);
            entry.2 += r.latency_ms as f64;
            entry.3 += 1;
        }

        Ok(by_model
            .into_iter()
            .map(|(model_id, (cost_sum, quality_sum, latency_sum, count))| {
                let n = count as f64;
                ModelProfile {
                    model_id,
                    avg_cost: cost_sum / n,
                    avg_quality: quality_sum / n,
                    avg_latency_ms: latency_sum / n,
                }
            })
            .collect())
    }

    /// Get daily time series of model metrics for the last N days.
    pub async fn get_time_series(
        &self,
        project_id: &str,
        days: u32,
    ) -> Result<Vec<TimeSeriesPoint>> {
        let records = self.read_records(project_id).await?;
        let cutoff = chrono::Utc::now() - chrono::Duration::days(days as i64);
        let recent: Vec<_> = records
            .into_iter()
            .filter(|r| r.timestamp >= cutoff)
            .collect();

        let mut groups: HashMap<(String, String), (f64, f64, f64, u64)> = HashMap::new();
        for r in &recent {
            let date = r.timestamp.format("%Y-%m-%d").to_string();
            let entry = groups
                .entry((date, r.model_id.clone()))
                .or_insert((0.0, 0.0, 0.0, 0));
            entry.0 += r.cost_usd;
            entry.1 += r.quality_score.unwrap_or(0.5);
            entry.2 += r.latency_ms as f64;
            entry.3 += 1;
        }

        let mut series: Vec<TimeSeriesPoint> = groups
            .into_iter()
            .map(
                |((date, model_id), (cost_sum, quality_sum, latency_sum, count))| {
                    let n = count as f64;
                    TimeSeriesPoint {
                        date,
                        model_id,
                        avg_cost: cost_sum / n,
                        avg_quality: quality_sum / n,
                        avg_latency_ms: latency_sum / n,
                        task_count: count,
                    }
                },
            )
            .collect();
        series.sort_by(|a, b| a.date.cmp(&b.date).then(a.model_id.cmp(&b.model_id)));
        Ok(series)
    }

    /// Get total cost for the current month for a specific department within a project.
    pub async fn get_monthly_total_by_department(
        &self,
        project_id: &str,
        department_id: &str,
    ) -> Result<f64> {
        let records = self.read_records(project_id).await?;
        let now = chrono::Utc::now();
        let month_start = now.date_naive().with_day(1).unwrap_or(now.date_naive());
        let total = records
            .iter()
            .filter(|r| r.timestamp.date_naive() >= month_start && r.department_id == department_id)
            .map(|r| r.cost_usd)
            .sum();
        Ok(total)
    }

    /// Check budget status for a department within a project.
    pub async fn check_department_budget(
        &self,
        project_id: &str,
        department_id: &str,
        budget: &crate::domain::project::entities::BudgetConfig,
    ) -> Result<BudgetStatus> {
        let monthly_total = self
            .get_monthly_total_by_department(project_id, department_id)
            .await?;
        let monthly_limit = budget.monthly_limit_usd.unwrap_or(f64::MAX);
        let usage_pct = if monthly_limit > 0.0 {
            monthly_total / monthly_limit
        } else {
            0.0
        };
        let exceeded = monthly_total >= monthly_limit;
        let alert = usage_pct >= budget.alert_threshold_pct;
        Ok(BudgetStatus {
            monthly_total,
            monthly_limit: budget.monthly_limit_usd,
            usage_pct,
            exceeded,
            alert,
            enforcement_mode: budget.enforcement_mode.clone(),
        })
    }
}

// ---------------------------------------------------------------------------
// Cost estimation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CostEstimate {
    pub estimated_cost_usd: f64,
    pub model_id: String,
    pub estimated_tokens_in: u64,
    pub estimated_tokens_out: u64,
    pub would_exceed_per_task: bool,
    pub would_exceed_monthly: bool,
}

impl CostTracker {
    /// Estimate cost for a task before execution.
    pub async fn estimate_task_cost(
        &self,
        project_id: &str,
        model_id: &str,
        task_description: &str,
        budget: Option<&crate::domain::project::entities::BudgetConfig>,
    ) -> Result<CostEstimate> {
        use crate::infrastructure::http_provider;

        let tokens_in = http_provider::estimate_tokens(task_description);
        // Estimate output as 2x input tokens (heuristic)
        let tokens_out = tokens_in * 2;
        let estimated_cost = http_provider::estimate_cost(model_id, tokens_in, tokens_out);

        let mut would_exceed_per_task = false;
        let mut would_exceed_monthly = false;

        if let Some(budget) = budget {
            if let Some(per_task_limit) = budget.per_task_limit_usd {
                if estimated_cost > per_task_limit {
                    would_exceed_per_task = true;
                }
            }
            if let Some(monthly_limit) = budget.monthly_limit_usd {
                let monthly_total = self.get_monthly_total(project_id).await.unwrap_or(0.0);
                if monthly_total + estimated_cost > monthly_limit {
                    would_exceed_monthly = true;
                }
            }
        }

        Ok(CostEstimate {
            estimated_cost_usd: estimated_cost,
            model_id: model_id.to_string(),
            estimated_tokens_in: tokens_in,
            estimated_tokens_out: tokens_out,
            would_exceed_per_task,
            would_exceed_monthly,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn record_and_read_roundtrip() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let tracker = CostTracker::new(dir.path().to_path_buf());
        let record = CostRecord {
            task_id: "task-1".into(),
            department_id: "dept-1".into(),
            agent_id: "agent-1".into(),
            model_id: "claude-3".into(),
            tokens_in: 100,
            tokens_out: 50,
            cost_usd: 0.01,
            latency_ms: 200,
            timestamp: Utc::now(),
            difficulty_level: None,
            quality_score: None,
        };

        tracker.record("proj-1", &record).await.ok();
        let records = tracker.read_records("proj-1").await.unwrap_or_default();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].task_id, "task-1");
    }

    #[tokio::test]
    async fn summary_aggregates_correctly() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let tracker = CostTracker::new(dir.path().to_path_buf());

        for i in 0..3 {
            let record = CostRecord {
                task_id: format!("task-{i}"),
                department_id: "dept-1".into(),
                agent_id: "agent-1".into(),
                model_id: "claude-3".into(),
                tokens_in: 100,
                tokens_out: 50,
                cost_usd: 0.01,
                latency_ms: 200,
                timestamp: Utc::now(),
                difficulty_level: None,
                quality_score: None,
            };
            tracker.record("proj-1", &record).await.ok();
        }

        let summary = tracker.get_summary("proj-1").await;
        let Ok(summary) = summary else { return };
        assert_eq!(summary.total_requests, 3);
        assert!((summary.total_cost_usd - 0.03).abs() < 0.001);
    }

    #[tokio::test]
    async fn get_model_profiles_aggregates() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let tracker = CostTracker::new(dir.path().to_path_buf());
        for i in 0..5 {
            let record = CostRecord {
                task_id: format!("task-{i}"),
                department_id: "dept-1".into(),
                agent_id: "agent-1".into(),
                model_id: "claude-3".into(),
                tokens_in: 100,
                tokens_out: 50,
                cost_usd: 0.01,
                latency_ms: 200,
                timestamp: Utc::now(),
                difficulty_level: None,
                quality_score: Some(0.8),
            };
            tracker.record("proj-1", &record).await.ok();
        }
        let profiles = tracker
            .get_model_profiles("proj-1", 7)
            .await
            .unwrap_or_default();
        assert_eq!(profiles.len(), 1);
        if let Some(p) = profiles.first() {
            assert!((p.avg_cost - 0.01).abs() < 0.001);
            assert!((p.avg_quality - 0.8).abs() < 0.01);
        }
    }

    #[tokio::test]
    async fn get_time_series_daily() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let tracker = CostTracker::new(dir.path().to_path_buf());
        let record = CostRecord {
            task_id: "task-1".into(),
            department_id: "dept-1".into(),
            agent_id: "agent-1".into(),
            model_id: "claude-3".into(),
            tokens_in: 100,
            tokens_out: 50,
            cost_usd: 0.02,
            latency_ms: 150,
            timestamp: Utc::now(),
            difficulty_level: None,
            quality_score: Some(0.9),
        };
        tracker.record("proj-1", &record).await.ok();
        let series = tracker
            .get_time_series("proj-1", 7)
            .await
            .unwrap_or_default();
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].task_count, 1);
    }

    #[tokio::test]
    async fn empty_project_returns_empty_summary() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let tracker = CostTracker::new(dir.path().to_path_buf());
        let summary = tracker.get_summary("nonexistent").await;
        let Ok(summary) = summary else { return };
        assert_eq!(summary.total_requests, 0);
    }
}
