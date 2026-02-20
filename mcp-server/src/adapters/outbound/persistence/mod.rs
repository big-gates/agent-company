use std::path::{Path, PathBuf};

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
};

use crate::{
    application::{
        errors::ApplicationError,
        ports::outbound::{InitWorkspaceResult, RuntimePaths, RuntimeRepository},
    },
    domain::runtime::{
        entities::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
        services::STAGES,
    },
};

const RUNTIME_VERSION: &str = "1.0.0";
const COMPANY_GITIGNORE_CONTENT: &str = "# Runtime artifacts\n*\n!.gitignore\n";

#[derive(Debug, Clone)]
pub struct LocalRuntimeRepositoryConfig {
    pub guideline_candidates: Vec<PathBuf>,
    pub guideline_excerpt_len: usize,
}

impl Default for LocalRuntimeRepositoryConfig {
    fn default() -> Self {
        Self {
            guideline_candidates: vec![],
            guideline_excerpt_len: 2_500,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LocalRuntimeRepository {
    config: LocalRuntimeRepositoryConfig,
}

impl LocalRuntimeRepository {
    pub fn new(config: LocalRuntimeRepositoryConfig) -> Self {
        Self { config }
    }

    async fn resolve_guideline_source_path(&self) -> Result<PathBuf, ApplicationError> {
        for candidate in &self.config.guideline_candidates {
            if candidate.exists() {
                return Ok(candidate.clone());
            }
        }

        Err(ApplicationError::NotFound(
            "AGENTS 가이드 원본 파일을 찾지 못했습니다. AGENT_COMPANY_GUIDELINE_PATH를 지정해 주세요."
                .to_string(),
        ))
    }

    async fn read_json_optional(&self, path: &Path) -> Result<Option<Value>, ApplicationError> {
        if !path.exists() {
            return Ok(None);
        }

        let raw = fs::read_to_string(path).await?;
        let value = serde_json::from_str::<Value>(&raw)?;
        Ok(Some(value))
    }

    async fn write_json_pretty<T: serde::Serialize + ?Sized>(
        &self,
        path: &Path,
        data: &T,
    ) -> Result<(), ApplicationError> {
        let encoded = serde_json::to_string_pretty(data)?;
        fs::write(path, format!("{encoded}\n")).await?;
        Ok(())
    }
}

#[async_trait]
impl RuntimeRepository for LocalRuntimeRepository {
    async fn init_workspace(&self, workdir: PathBuf) -> Result<InitWorkspaceResult, ApplicationError> {
        let paths = self.resolve_paths(workdir.clone());

        fs::create_dir_all(&paths.company_dir).await?;
        fs::create_dir_all(paths.company_dir.join("logs")).await?;
        fs::create_dir_all(paths.company_dir.join("state")).await?;
        fs::create_dir_all(paths.company_dir.join("tasks")).await?;

        let company_gitignore_path = paths.company_dir.join(".gitignore");
        if !company_gitignore_path.exists() {
            fs::write(&company_gitignore_path, COMPANY_GITIGNORE_CONTENT).await?;
        }

        let guideline_source_path = self.resolve_guideline_source_path().await?;
        let guideline_content = fs::read_to_string(&guideline_source_path).await?;
        fs::write(&paths.guideline_path, &guideline_content).await?;

        let config = json!({
            "sourceGuidelinePath": guideline_source_path,
            "createdAt": Utc::now().to_rfc3339(),
            "workdir": paths.workdir,
            "runtimeVersion": RUNTIME_VERSION,
            "stages": STAGES,
        });

        self.write_json_pretty(&paths.config_path, &config).await?;

        if !paths.tasks_path.exists() {
            self.write_json_pretty(&paths.tasks_path, &Vec::<WorkTask>::new())
                .await?;
        }

        if !paths.events_path.exists() {
            fs::write(&paths.events_path, "").await?;
        }

        if !paths.runtime_state_path.exists() {
            let state = RuntimeStateFile {
                status: "ready".to_string(),
                updated_at: Utc::now().to_rfc3339(),
                active_workdir: paths.workdir.to_string_lossy().to_string(),
                started_at: None,
                guideline_path: None,
                processed_events: None,
                pid: None,
                llm_enabled: None,
                llm_model: None,
                role_prompt_version: None,
                stopped_at: None,
                reason: None,
            };

            self.write_json_pretty(&paths.runtime_state_path, &state).await?;
        }

        if !paths.live_state_path.exists() {
            let state = LiveStateFile {
                active_task: None,
                last_event: None,
                recent_events: vec![],
            };

            self.write_json_pretty(&paths.live_state_path, &state).await?;
        }

        let guideline_excerpt: String = guideline_content
            .chars()
            .take(self.config.guideline_excerpt_len)
            .collect();

        Ok(InitWorkspaceResult {
            paths,
            guideline_excerpt,
        })
    }

    async fn workspace_exists(&self, workdir: &Path) -> bool {
        self.resolve_paths(workdir.to_path_buf()).company_dir.exists()
    }

    async fn read_tasks(&self, paths: &RuntimePaths) -> Result<Vec<WorkTask>, ApplicationError> {
        if !paths.tasks_path.exists() {
            return Ok(vec![]);
        }

        let raw = fs::read_to_string(&paths.tasks_path).await?;
        let parsed = serde_json::from_str::<Vec<WorkTask>>(&raw).unwrap_or_default();
        Ok(parsed)
    }

    async fn write_tasks(&self, paths: &RuntimePaths, tasks: &[WorkTask]) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.tasks_path, tasks).await
    }

    async fn append_event(&self, paths: &RuntimePaths, event: &RuntimeEvent) -> Result<(), ApplicationError> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&paths.events_path)
            .await?;
        let line = serde_json::to_string(event)?;
        file.write_all(line.as_bytes()).await?;
        file.write_all(b"\n").await?;
        Ok(())
    }

    async fn write_runtime_state(
        &self,
        paths: &RuntimePaths,
        state: &RuntimeStateFile,
    ) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.runtime_state_path, state).await
    }

    async fn write_live_state(
        &self,
        paths: &RuntimePaths,
        state: &LiveStateFile,
    ) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.live_state_path, state).await
    }

    async fn read_runtime_state_value(
        &self,
        paths: &RuntimePaths,
    ) -> Result<Option<Value>, ApplicationError> {
        self.read_json_optional(&paths.runtime_state_path).await
    }

    async fn read_live_state_value(&self, paths: &RuntimePaths) -> Result<Option<Value>, ApplicationError> {
        self.read_json_optional(&paths.live_state_path).await
    }

    async fn read_events_tail(
        &self,
        paths: &RuntimePaths,
        limit: usize,
    ) -> Result<Vec<RuntimeEvent>, ApplicationError> {
        if !paths.events_path.exists() {
            return Ok(vec![]);
        }

        let raw = fs::read_to_string(&paths.events_path).await?;
        let mut events = Vec::new();

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Ok(event) = serde_json::from_str::<RuntimeEvent>(trimmed) {
                events.push(event);
            }
        }

        let start = events.len().saturating_sub(limit);
        Ok(events[start..].to_vec())
    }

    fn resolve_paths(&self, workdir: PathBuf) -> RuntimePaths {
        let normalized = if workdir.is_absolute() {
            workdir
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(workdir)
        };

        let company_dir = normalized.join(".agentCompany");

        RuntimePaths {
            workdir: normalized,
            company_dir: company_dir.clone(),
            guideline_path: company_dir.join("AGENTS.md"),
            config_path: company_dir.join("config.json"),
            tasks_path: company_dir.join("tasks/queue.json"),
            events_path: company_dir.join("logs/events.ndjson"),
            runtime_state_path: company_dir.join("state/runtime.json"),
            live_state_path: company_dir.join("state/live.json"),
        }
    }
}
