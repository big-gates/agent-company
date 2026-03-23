use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tracing::{info, warn};

use crate::adapters::outbound::persistence::{
    department_store::DepartmentStore, episode_store::EpisodeStore, project_store::ProjectStore,
    task_store::TaskStore,
};
use crate::domain::project::episode::InsightType;
use crate::infrastructure::anomaly_detector;
use crate::infrastructure::suggestion_impact::SuggestionImpactTracker;
use crate::infrastructure::suggestion_service::SuggestionService;

pub struct BackgroundAnalyzer {
    base_dir: PathBuf,
    suggestion_svc: SuggestionService,
    impact_tracker: SuggestionImpactTracker,
}

impl BackgroundAnalyzer {
    pub fn new(base_dir: PathBuf, suggestion_svc: SuggestionService) -> Self {
        let impact_tracker = SuggestionImpactTracker::new(base_dir.clone());
        Self {
            base_dir,
            suggestion_svc,
            impact_tracker,
        }
    }

    pub fn start_background_loop(self: &Arc<Self>) {
        let analyzer = Arc::clone(self);
        tokio::spawn(async move {
            // Initial delay to let the system start up
            tokio::time::sleep(Duration::from_secs(30)).await;
            loop {
                if let Err(e) = analyzer.run_analysis_cycle().await {
                    warn!(error = %e, "background analysis cycle failed");
                }
                tokio::time::sleep(Duration::from_secs(1800)).await; // 30 minutes
            }
        });
    }

    async fn run_analysis_cycle(&self) -> anyhow::Result<()> {
        let project_store = ProjectStore::new(self.base_dir.clone());
        let projects = project_store.list_projects().await?;

        if projects.is_empty() {
            return Ok(());
        }

        info!(
            project_count = projects.len(),
            "starting background analysis cycle"
        );

        for project in &projects {
            if let Err(e) = self.analyze_project(&project.id).await {
                warn!(
                    project_id = %project.id,
                    error = %e,
                    "failed to analyze project"
                );
            }
        }

        Ok(())
    }

    async fn analyze_project(&self, project_id: &str) -> anyhow::Result<()> {
        let project_store = ProjectStore::new(self.base_dir.clone());
        let dept_store = DepartmentStore::new(self.base_dir.clone());
        let episode_store = EpisodeStore::new(self.base_dir.clone());
        let task_store = TaskStore::new(self.base_dir.clone());

        let autonomy_level = project_store
            .get_project(project_id)
            .await
            .ok()
            .flatten()
            .map(|p| p.settings.autonomy_level)
            .unwrap_or(0);

        let departments = dept_store.list_departments(project_id).await?;

        // 1. Anomaly detection from episodes
        let mut all_episodes = Vec::new();
        for dept in &departments {
            let episodes = episode_store
                .list_episodes(project_id, &dept.id)
                .await
                .unwrap_or_default();
            all_episodes.extend(episodes);
        }

        if !all_episodes.is_empty() {
            let alerts = anomaly_detector::detect_anomalies(
                &self.base_dir,
                project_id,
                &departments,
                &all_episodes,
                None,
                0.0,
            )
            .await;

            if !alerts.is_empty() {
                let count = self
                    .suggestion_svc
                    .generate_from_anomalies(project_id, &alerts)
                    .await?;
                if count > 0 {
                    info!(project_id, count, "generated suggestions from anomalies");
                }
            }
        }

        // 2. Learning insights — filter for failure patterns
        let insights = episode_store
            .list_insights(project_id)
            .await
            .unwrap_or_default();
        let failure_insights: Vec<_> = insights
            .into_iter()
            .filter(|i| {
                matches!(
                    i.insight_type,
                    InsightType::FailurePattern | InsightType::DurationAnomaly
                )
            })
            .collect();

        if !failure_insights.is_empty() {
            let count = self
                .suggestion_svc
                .generate_from_insights(project_id, &failure_insights)
                .await?;
            if count > 0 {
                info!(project_id, count, "generated suggestions from insights");
            }
        }

        // 3. Stale tasks detection
        let mut all_tasks = Vec::new();
        for dept in &departments {
            let tasks = task_store
                .list_tasks(project_id, &dept.id)
                .await
                .unwrap_or_default();
            all_tasks.extend(tasks);
        }

        if !all_tasks.is_empty() {
            let count = self
                .suggestion_svc
                .generate_from_stale_tasks(project_id, &all_tasks)
                .await?;
            if count > 0 {
                info!(project_id, count, "generated suggestions from stale tasks");
            }
        }

        // 4. Auto-execute eligible suggestions based on autonomy level
        if autonomy_level >= 2 {
            match self
                .suggestion_svc
                .auto_execute_eligible(project_id, autonomy_level)
                .await
            {
                Ok(count) if count > 0 => {
                    info!(project_id, count, "auto-executed suggestions");
                }
                Err(e) => {
                    warn!(project_id, error = %e, "auto-execute suggestions failed");
                }
                _ => {}
            }
        }

        // 5. Expire old suggestions
        self.suggestion_svc
            .expire_old_suggestions(project_id)
            .await?;

        // 6. Measure impact of previously executed suggestions
        match self
            .impact_tracker
            .check_executed_suggestions(project_id)
            .await
        {
            Ok(count) if count > 0 => {
                info!(project_id, count, "measured suggestion impacts");
            }
            Err(e) => {
                warn!(project_id, error = %e, "impact measurement failed");
            }
            _ => {}
        }

        Ok(())
    }
}
