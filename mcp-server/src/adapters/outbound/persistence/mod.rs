use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env,
    path::{Path, PathBuf},
};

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
        ports::outbound::{
            RuntimePaths, RuntimeRepository, RuntimeUserAgent, RuntimeUserAgents,
            RuntimeUserLayout, RuntimeUserLayoutPoint, RuntimeUserLayoutSize, RuntimeUserSettings,
        },
    },
    domain::runtime::{
        entities::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
        services::STAGES,
    },
};

const RUNTIME_VERSION: &str = "1.0.0";
const DEFAULT_OPERATING_MODE: &str = "governed";
const COMPANY_GITIGNORE_CONTENT: &str = "# Runtime artifacts\n*\n!.gitignore\n";

#[derive(Debug, Clone)]
pub struct LocalRuntimeRepositoryConfig {
    pub guideline_candidates: Vec<PathBuf>,
    pub events_max_entries: usize,
}

impl Default for LocalRuntimeRepositoryConfig {
    fn default() -> Self {
        Self {
            guideline_candidates: vec![],
            events_max_entries: 1_000,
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

    fn resolve_docs_source_path(
        guideline_source_path: &Path,
    ) -> Result<Option<PathBuf>, ApplicationError> {
        let Some(parent) = guideline_source_path.parent() else {
            return Err(ApplicationError::NotFound(
                "guideline source의 상위 경로를 찾지 못했습니다.".to_string(),
            ));
        };

        if !parent.exists() {
            return Err(ApplicationError::NotFound(format!(
                "guideline source 상위 경로를 찾지 못했습니다: {}",
                parent.to_string_lossy()
            )));
        }

        if parent.file_name().and_then(|value| value.to_str()) == Some("knowledge-base") {
            return Ok(Some(parent.to_path_buf()));
        }

        let sibling_knowledge_base = parent.join("knowledge-base");
        if sibling_knowledge_base.exists() {
            return Ok(Some(sibling_knowledge_base));
        }

        Err(ApplicationError::NotFound(format!(
            "knowledge-base source 경로를 찾지 못했습니다: {}",
            sibling_knowledge_base.to_string_lossy()
        )))
    }

    async fn copy_directory_recursive(
        source: &Path,
        destination: &Path,
    ) -> Result<(), ApplicationError> {
        let mut stack = vec![(source.to_path_buf(), destination.to_path_buf())];

        while let Some((from_dir, to_dir)) = stack.pop() {
            fs::create_dir_all(&to_dir).await?;
            let mut entries = fs::read_dir(&from_dir).await?;

            while let Some(entry) = entries.next_entry().await? {
                let from_path = entry.path();
                let to_path = to_dir.join(entry.file_name());
                let file_type = entry.file_type().await?;

                if file_type.is_dir() {
                    stack.push((from_path, to_path));
                    continue;
                }

                if file_type.is_file() {
                    if let Some(parent) = to_path.parent() {
                        fs::create_dir_all(parent).await?;
                    }
                    fs::copy(&from_path, &to_path).await?;
                }
            }
        }

        Ok(())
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

    fn resolve_user_home_dir() -> Result<PathBuf, ApplicationError> {
        if let Some(home) = env::var_os("HOME")
            && !home.is_empty()
        {
            return Ok(PathBuf::from(home));
        }

        if let Some(user_profile) = env::var_os("USERPROFILE")
            && !user_profile.is_empty()
        {
            return Ok(PathBuf::from(user_profile));
        }

        if let (Some(home_drive), Some(home_path)) =
            (env::var_os("HOMEDRIVE"), env::var_os("HOMEPATH"))
            && !home_drive.is_empty()
            && !home_path.is_empty()
        {
            let mut path = PathBuf::from(home_drive);
            path.push(home_path);
            return Ok(path);
        }

        Err(ApplicationError::Runtime(
            "사용자 홈 디렉토리를 확인할 수 없습니다.".to_string(),
        ))
    }

    fn resolve_user_settings_path() -> Result<PathBuf, ApplicationError> {
        Ok(Self::resolve_user_home_dir()?
            .join(".agentCompany")
            .join("settings.json"))
    }

    fn resolve_user_agents_path() -> Result<PathBuf, ApplicationError> {
        Ok(Self::resolve_user_home_dir()?
            .join(".agentCompany")
            .join("agents.json"))
    }

    fn normalize_user_settings(settings: RuntimeUserSettings) -> RuntimeUserSettings {
        let mut seen = HashSet::new();
        let mut workdirs = Vec::new();

        settings.workdirs.into_iter().for_each(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() || seen.contains(trimmed) {
                return;
            }

            let normalized = trimmed.to_string();
            seen.insert(normalized.clone());
            workdirs.push(normalized);
        });

        let workdir = settings.workdir.and_then(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });

        if let Some(active) = workdir.as_ref()
            && !seen.contains(active)
        {
            workdirs.insert(0, active.clone());
        }

        let execution = Self::normalize_execution_settings(settings.execution);

        RuntimeUserSettings {
            workdir,
            workdirs,
            execution,
        }
    }

    fn normalize_extra_args(value: String) -> String {
        value.trim().to_string()
    }

    fn normalize_execution_settings(
        mut settings: crate::application::ports::outbound::RuntimeExecutionSettings,
    ) -> crate::application::ports::outbound::RuntimeExecutionSettings {
        settings.cli_timeout_ms = settings.cli_timeout_ms.max(1_000);
        settings.codex_extra_args = Self::normalize_extra_args(settings.codex_extra_args);
        settings.claude_extra_args = Self::normalize_extra_args(settings.claude_extra_args);
        settings.gemini_extra_args = Self::normalize_extra_args(settings.gemini_extra_args);
        settings
    }

    fn infer_org_level_from_role_name(role_name: &str) -> String {
        let normalized = role_name.trim().to_lowercase();
        if normalized.contains("chief") {
            return "chief".to_string();
        }
        if normalized.contains("lead") {
            return "lead".to_string();
        }
        "member".to_string()
    }

    fn normalize_agent_value(agent: RuntimeUserAgent) -> Option<RuntimeUserAgent> {
        let id = agent.id.trim().to_string();
        if id.is_empty() {
            return None;
        }

        let agent_type = agent.r#type.trim().to_lowercase();
        if agent_type.is_empty() {
            return None;
        }

        let display_name = agent.display_name.trim().to_string();
        if display_name.is_empty() {
            return None;
        }

        let persona_summary = agent.persona_summary.trim().to_string();
        if persona_summary.is_empty() {
            return None;
        }

        let role_name = agent.role_name.trim().to_string();
        if role_name.is_empty() {
            return None;
        }

        let org_level = {
            let normalized = agent.org_level.trim().to_lowercase();
            if normalized == "chief" || normalized == "lead" || normalized == "member" {
                normalized
            } else {
                Self::infer_org_level_from_role_name(&role_name)
            }
        };

        let primary_goal = agent.primary_goal.trim().to_string();
        if primary_goal.is_empty() {
            return None;
        }

        let created_at = agent.created_at.trim().to_string();
        if created_at.is_empty() {
            return None;
        }

        let reports_to = agent.reports_to.and_then(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() || trimmed == id.as_str() {
                None
            } else {
                Some(trimmed.to_string())
            }
        });

        Some(RuntimeUserAgent {
            id,
            r#type: agent_type,
            display_name,
            persona_summary,
            org_level,
            role_name,
            primary_goal,
            reports_to,
            created_at,
            tone: None,
            strengths: vec![],
            limitations: vec![],
            primary_kpis: vec![],
        })
    }

    fn can_report_to(child_level: &str, parent_level: &str) -> bool {
        match child_level {
            "chief" => false,
            "lead" => parent_level == "chief",
            "member" => parent_level == "lead",
            _ => false,
        }
    }

    fn normalize_agent_relationships(agents: &mut [RuntimeUserAgent]) {
        let org_level_by_id: HashMap<String, String> = agents
            .iter()
            .map(|agent| (agent.id.clone(), agent.org_level.clone()))
            .collect();

        for agent in agents.iter_mut() {
            if agent.org_level == "chief" {
                agent.reports_to = None;
                continue;
            }

            let Some(parent_id) = agent.reports_to.as_ref() else {
                continue;
            };

            let Some(parent_level) = org_level_by_id.get(parent_id) else {
                agent.reports_to = None;
                continue;
            };

            if !Self::can_report_to(agent.org_level.as_str(), parent_level.as_str()) {
                agent.reports_to = None;
            }
        }

        for index in 0..agents.len() {
            let mut visited = HashSet::new();
            let mut cursor = Some(agents[index].id.clone());
            let mut has_cycle = false;
            while let Some(current_id) = cursor {
                if !visited.insert(current_id.clone()) {
                    has_cycle = true;
                    break;
                }

                cursor = agents
                    .iter()
                    .find(|agent| agent.id == current_id)
                    .and_then(|agent| agent.reports_to.clone());
            }

            if has_cycle {
                agents[index].reports_to = None;
            }
        }
    }

    fn normalize_layout_point(value: RuntimeUserLayoutPoint) -> Option<RuntimeUserLayoutPoint> {
        if !value.x.is_finite() || !value.y.is_finite() {
            return None;
        }

        Some(value)
    }

    fn normalize_layout_size(value: RuntimeUserLayoutSize) -> Option<RuntimeUserLayoutSize> {
        if !value.width.is_finite() || !value.height.is_finite() {
            return None;
        }

        if value.width <= 0.0 || value.height <= 0.0 {
            return None;
        }

        Some(value)
    }

    fn normalize_layout_zoom(value: Option<f64>) -> Option<f64> {
        let zoom = value?;
        if !zoom.is_finite() {
            return None;
        }
        Some(zoom.clamp(0.1, 3.0))
    }

    fn normalize_layout(layout: RuntimeUserLayout) -> RuntimeUserLayout {
        let mut positions = BTreeMap::new();
        layout.positions.into_iter().for_each(|(agent_id, point)| {
            let normalized_agent_id = agent_id.trim().to_string();
            if normalized_agent_id.is_empty() {
                return;
            }

            let Some(normalized_point) = Self::normalize_layout_point(point) else {
                return;
            };

            positions.insert(normalized_agent_id, normalized_point);
        });

        let mut sizes = BTreeMap::new();
        layout.sizes.into_iter().for_each(|(agent_id, size)| {
            let normalized_agent_id = agent_id.trim().to_string();
            if normalized_agent_id.is_empty() {
                return;
            }

            let Some(normalized_size) = Self::normalize_layout_size(size) else {
                return;
            };

            sizes.insert(normalized_agent_id, normalized_size);
        });

        RuntimeUserLayout {
            positions,
            sizes,
            zoom: Self::normalize_layout_zoom(layout.zoom),
        }
    }

    fn normalize_user_agents(agents: RuntimeUserAgents) -> RuntimeUserAgents {
        let mut normalized_workdirs = BTreeMap::new();

        agents.workdirs.into_iter().for_each(|(workdir, values)| {
            let normalized_workdir = workdir.trim().to_string();
            if normalized_workdir.is_empty() {
                return;
            }

            let mut deduped = Vec::new();
            let mut seen = HashSet::new();
            values.into_iter().for_each(|agent| {
                let Some(normalized_agent) = Self::normalize_agent_value(agent) else {
                    return;
                };

                if seen.contains(&normalized_agent.id) {
                    return;
                }

                seen.insert(normalized_agent.id.clone());
                deduped.push(normalized_agent);
            });
            Self::normalize_agent_relationships(&mut deduped);

            normalized_workdirs.insert(normalized_workdir, deduped);
        });

        let mut normalized_layouts = BTreeMap::new();
        agents.layouts.into_iter().for_each(|(workdir, layout)| {
            let normalized_workdir = workdir.trim().to_string();
            if normalized_workdir.is_empty() {
                return;
            }

            normalized_layouts.insert(normalized_workdir, Self::normalize_layout(layout));
        });

        RuntimeUserAgents {
            workdirs: normalized_workdirs,
            layouts: normalized_layouts,
        }
    }

    async fn trim_events_file(path: &Path, max_entries: usize) -> Result<(), ApplicationError> {
        if max_entries == 0 || !path.exists() {
            return Ok(());
        }

        let raw = fs::read_to_string(path).await?;
        let lines: Vec<&str> = raw.lines().filter(|line| !line.trim().is_empty()).collect();
        if lines.len() <= max_entries {
            return Ok(());
        }

        let start = lines.len().saturating_sub(max_entries);
        let mut trimmed = lines[start..].join("\n");
        trimmed.push('\n');
        fs::write(path, trimmed).await?;
        Ok(())
    }
}

#[async_trait]
impl RuntimeRepository for LocalRuntimeRepository {
    async fn init_workspace(&self, workdir: PathBuf, reset: bool) -> Result<(), ApplicationError> {
        let paths = self.resolve_paths(workdir.clone());

        if reset && paths.company_dir.exists() {
            fs::remove_dir_all(&paths.company_dir).await?;
        }

        fs::create_dir_all(&paths.company_dir).await?;
        fs::create_dir_all(paths.company_dir.join("logs")).await?;
        fs::create_dir_all(paths.company_dir.join("state")).await?;
        fs::create_dir_all(paths.company_dir.join("tasks")).await?;

        let company_gitignore_path = paths.company_dir.join(".gitignore");
        if !company_gitignore_path.exists() {
            fs::write(&company_gitignore_path, COMPANY_GITIGNORE_CONTENT).await?;
        }

        let guideline_source_path = self.resolve_guideline_source_path().await?;
        let docs_source_path = Self::resolve_docs_source_path(&guideline_source_path)?;
        let docs_target_path = paths.company_dir.join("docs");

        if docs_target_path.exists() {
            fs::remove_dir_all(&docs_target_path).await?;
        }
        fs::create_dir_all(&docs_target_path).await?;
        if let Some(source_path) = docs_source_path.as_ref() {
            Self::copy_directory_recursive(source_path, &docs_target_path).await?;
            let mirrored_guideline_path = docs_target_path.join("AGENTS.md");
            if mirrored_guideline_path.exists() {
                fs::remove_file(mirrored_guideline_path).await?;
            }
        }

        let guideline_content = fs::read_to_string(&guideline_source_path).await?;
        fs::write(&paths.guideline_path, &guideline_content).await?;

        let config = json!({
            "sourceGuidelinePath": guideline_source_path,
            "sourceDocsPath": docs_source_path,
            "docsMirrorPath": docs_target_path,
            "docsBootstrapMode": if docs_source_path.is_some() {
                "mirror-directory"
            } else {
                "agents-only"
            },
            "operatingMode": DEFAULT_OPERATING_MODE,
            "createdAt": Utc::now().to_rfc3339(),
            "workdir": paths.workdir,
            "runtimeVersion": RUNTIME_VERSION,
            "stages": STAGES,
            "eventsMaxEntries": self.config.events_max_entries,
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

            self.write_json_pretty(&paths.runtime_state_path, &state)
                .await?;
        }

        if !paths.live_state_path.exists() {
            let state = LiveStateFile {
                active_task: None,
                last_event: None,
                recent_events: vec![],
            };

            self.write_json_pretty(&paths.live_state_path, &state)
                .await?;
        }

        Ok(())
    }

    async fn workspace_exists(&self, workdir: &Path) -> bool {
        self.resolve_paths(workdir.to_path_buf())
            .company_dir
            .exists()
    }

    async fn read_tasks(&self, paths: &RuntimePaths) -> Result<Vec<WorkTask>, ApplicationError> {
        if !paths.tasks_path.exists() {
            return Ok(vec![]);
        }

        let raw = fs::read_to_string(&paths.tasks_path).await?;
        let parsed = serde_json::from_str::<Vec<WorkTask>>(&raw).unwrap_or_default();
        Ok(parsed)
    }

    async fn write_tasks(
        &self,
        paths: &RuntimePaths,
        tasks: &[WorkTask],
    ) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.tasks_path, tasks).await
    }

    async fn append_event(
        &self,
        paths: &RuntimePaths,
        event: &RuntimeEvent,
    ) -> Result<(), ApplicationError> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&paths.events_path)
            .await?;
        let line = serde_json::to_string(event)?;
        file.write_all(line.as_bytes()).await?;
        file.write_all(b"\n").await?;
        file.flush().await?;

        Self::trim_events_file(&paths.events_path, self.config.events_max_entries).await?;
        Ok(())
    }

    async fn write_runtime_state(
        &self,
        paths: &RuntimePaths,
        state: &RuntimeStateFile,
    ) -> Result<(), ApplicationError> {
        self.write_json_pretty(&paths.runtime_state_path, state)
            .await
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

    async fn read_live_state_value(
        &self,
        paths: &RuntimePaths,
    ) -> Result<Option<Value>, ApplicationError> {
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

    async fn read_user_settings(&self) -> Result<RuntimeUserSettings, ApplicationError> {
        let path = Self::resolve_user_settings_path()?;
        if !path.exists() {
            return Ok(RuntimeUserSettings {
                workdir: None,
                workdirs: vec![],
                execution: Default::default(),
            });
        }

        let raw = fs::read_to_string(&path).await?;
        let parsed = serde_json::from_str::<RuntimeUserSettings>(&raw)?;
        Ok(Self::normalize_user_settings(parsed))
    }

    async fn write_user_settings(
        &self,
        settings: &RuntimeUserSettings,
    ) -> Result<(), ApplicationError> {
        let path = Self::resolve_user_settings_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }

        let normalized = Self::normalize_user_settings(settings.clone());
        self.write_json_pretty(&path, &normalized).await
    }

    fn user_settings_path(&self) -> Result<PathBuf, ApplicationError> {
        Self::resolve_user_settings_path()
    }

    async fn read_user_agents(&self) -> Result<RuntimeUserAgents, ApplicationError> {
        let path = Self::resolve_user_agents_path()?;
        if !path.exists() {
            return Ok(RuntimeUserAgents::default());
        }

        let raw = fs::read_to_string(&path).await?;
        let parsed = serde_json::from_str::<RuntimeUserAgents>(&raw)?;
        Ok(Self::normalize_user_agents(parsed))
    }

    async fn write_user_agents(&self, agents: &RuntimeUserAgents) -> Result<(), ApplicationError> {
        let path = Self::resolve_user_agents_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }

        let normalized = Self::normalize_user_agents(agents.clone());
        self.write_json_pretty(&path, &normalized).await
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
