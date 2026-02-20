use std::{
    collections::{HashMap, HashSet, VecDeque},
    env,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chrono::Utc;
use serde_json::Value;
use tokio::{
    fs,
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::{Mutex, RwLock, broadcast, oneshot},
    task::JoinHandle,
};
use tracing::error;

use crate::{
    application::{
        dto::{
            envelope::build_envelope,
            runtime::{
                ProviderStatusItem, RuntimeAgentGuidelineRoleItem, RuntimeAgentGuidelinesResponse,
                RuntimeAgentStreamPayload, RuntimeApprovalRuleItem,
                RuntimeApprovalValidateApprover, RuntimeApprovalValidateResponse,
                RuntimeCommandResponse, RuntimeErrorPayload, RuntimeLogPayload,
                RuntimeOrgChartNodeItem, RuntimeOrgChartResponse, RuntimeProvidersResponse,
                RuntimeSettingsResponse, RuntimeSnapshot,
            },
        },
        errors::ApplicationError,
        ports::outbound::{
            LlmGenerationInput, LlmPort, RuntimePaths, RuntimeRepository, RuntimeUserAgent,
            RuntimeUserLayout, RuntimeUserSettings,
        },
    },
    domain::runtime::{
        entities::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
        services::{
            ROLE_PROMPT_VERSION, STAGES, default_stage_message, role_from_agent, role_prompt,
            stage_agent, stage_level, stage_prompt, transition_task_status,
        },
    },
};

#[derive(Debug, Clone)]
pub struct WsPushEvent {
    pub workdir: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub loop_interval_ms: u64,
    pub events_tail_limit: usize,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            loop_interval_ms: std::env::var("AGENT_COMPANY_LOOP_INTERVAL_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(1500),
            events_tail_limit: 30,
        }
    }
}

#[derive(Debug, Default)]
struct LogBuffers {
    stdout: VecDeque<String>,
    stderr: VecDeque<String>,
}

impl LogBuffers {
    fn push_stdout(&mut self, line: String) {
        self.stdout.push_front(line);
        while self.stdout.len() > 80 {
            let _ = self.stdout.pop_back();
        }
    }

    fn push_stderr(&mut self, line: String) {
        self.stderr.push_front(line);
        while self.stderr.len() > 80 {
            let _ = self.stderr.pop_back();
        }
    }

    fn stdout_vec(&self) -> Vec<String> {
        self.stdout.iter().cloned().collect()
    }

    fn stderr_vec(&self) -> Vec<String> {
        self.stderr.iter().cloned().collect()
    }
}

#[derive(Debug)]
struct ActiveRuntime {
    workdir: PathBuf,
    stop_tx: Option<oneshot::Sender<String>>,
    join_handle: JoinHandle<()>,
    logs: Arc<RwLock<LogBuffers>>,
}

#[derive(Debug)]
struct ActiveCommand {
    workdir: PathBuf,
    agent: String,
    cancel_tx: Option<oneshot::Sender<String>>,
}

#[derive(Debug, Default)]
struct RuntimeExecutionState {
    active: Option<ActiveRuntime>,
    active_commands: HashMap<String, ActiveCommand>,
}

#[derive(Clone)]
pub struct RuntimeControlService {
    repository: Arc<dyn RuntimeRepository>,
    llm: Arc<dyn LlmPort>,
    config: RuntimeConfig,
    state: Arc<Mutex<RuntimeExecutionState>>,
    push_tx: broadcast::Sender<WsPushEvent>,
}

const ORG_LEVELS: [&str; 3] = ["chief", "lead", "member"];
const REQUIRED_CHIEF: [&str; 1] = ["chief"];
const REQUIRED_LEAD: [&str; 1] = ["lead"];
const APPROVAL_RULES: [(&str, &str, &[&str], bool); 6] = [
    ("PLAN", "WORK", &REQUIRED_CHIEF, false),
    ("WORK", "REVIEW", &REQUIRED_LEAD, false),
    ("REVIEW", "ADDITIONAL_WORK", &REQUIRED_CHIEF, false),
    ("ADDITIONAL_WORK", "REVIEW", &REQUIRED_LEAD, false),
    ("REVIEW", "COMPOUND", &REQUIRED_CHIEF, false),
    ("COMPOUND", "CYCLE_END", &REQUIRED_CHIEF, true),
];

#[derive(Debug, Clone)]
pub struct CreateAgentInput {
    pub workdir: String,
    pub agent_type: String,
    pub display_name: String,
    pub persona_summary: String,
    pub org_level: String,
    pub role_name: String,
    pub primary_goal: String,
}

#[derive(Debug, Clone)]
pub struct UpdateAgentInput {
    pub workdir: String,
    pub agent_id: String,
    pub agent_type: Option<String>,
    pub display_name: Option<String>,
    pub persona_summary: Option<String>,
    pub org_level: Option<String>,
    pub role_name: Option<String>,
    pub primary_goal: Option<String>,
}

impl RuntimeControlService {
    pub fn new(
        repository: Arc<dyn RuntimeRepository>,
        llm: Arc<dyn LlmPort>,
        config: RuntimeConfig,
    ) -> Self {
        let (push_tx, _rx) = broadcast::channel(512);
        Self {
            repository,
            llm,
            config,
            state: Arc::new(Mutex::new(RuntimeExecutionState::default())),
            push_tx,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<WsPushEvent> {
        self.push_tx.subscribe()
    }

    pub fn providers(&self) -> RuntimeProvidersResponse {
        RuntimeProvidersResponse {
            providers: [
                build_provider_status_item("codex", "codex"),
                build_provider_status_item("claude", "claude"),
                build_provider_status_item("gemini", "gemini"),
            ]
            .to_vec(),
        }
    }

    pub async fn settings(&self) -> Result<RuntimeSettingsResponse, ApplicationError> {
        let settings_path = self.repository.user_settings_path()?;
        let loaded = self.repository.read_user_settings().await?;
        let normalized = normalize_runtime_user_settings(loaded);

        self.repository.write_user_settings(&normalized).await?;

        Ok(RuntimeSettingsResponse {
            workdir: normalized.workdir,
            workdirs: normalized.workdirs,
            settings_path: settings_path.to_string_lossy().to_string(),
        })
    }

    pub async fn save_settings(
        &self,
        workdir: Option<String>,
        workdirs: Vec<String>,
    ) -> Result<RuntimeSettingsResponse, ApplicationError> {
        let settings_path = self.repository.user_settings_path()?;
        let normalized = normalize_runtime_user_settings(RuntimeUserSettings { workdir, workdirs });
        self.repository.write_user_settings(&normalized).await?;

        Ok(RuntimeSettingsResponse {
            workdir: normalized.workdir,
            workdirs: normalized.workdirs,
            settings_path: settings_path.to_string_lossy().to_string(),
        })
    }

    pub async fn agent_guidelines(
        &self,
        workdir: String,
    ) -> Result<RuntimeAgentGuidelinesResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let docs_root = paths.company_dir.join("docs");
        let roles_path = docs_root.join("agents").join("roles");

        let mut roles = load_guideline_roles(&roles_path).await?;
        if roles.is_empty() {
            roles = default_guideline_roles();
        }

        Ok(RuntimeAgentGuidelinesResponse {
            workdir: normalized.to_string_lossy().to_string(),
            docs_root: docs_root.to_string_lossy().to_string(),
            org_levels: ORG_LEVELS
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            roles,
        })
    }

    pub async fn org_chart(
        &self,
        workdir: String,
    ) -> Result<RuntimeOrgChartResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let settings = self.repository.read_user_agents().await?;
        let agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        let rules = build_approval_rules();

        let chief_agent_id = agents
            .iter()
            .find(|agent| agent.org_level == "chief")
            .map(|agent| agent.id.clone());
        let lead_agent_id = agents
            .iter()
            .find(|agent| agent.org_level == "lead")
            .map(|agent| agent.id.clone());

        let mut nodes: Vec<RuntimeOrgChartNodeItem> = agents
            .into_iter()
            .map(|agent| {
                let reports_to = match agent.org_level.as_str() {
                    "chief" => None,
                    "lead" => chief_agent_id.clone(),
                    _ => lead_agent_id.clone().or_else(|| chief_agent_id.clone()),
                };

                let approvable_transitions = rules
                    .iter()
                    .filter(|rule| rule.required_org_levels.contains(&agent.org_level))
                    .map(|rule| rule.transition_key.clone())
                    .collect();

                RuntimeOrgChartNodeItem {
                    agent_id: agent.id,
                    display_name: agent.display_name,
                    agent_type: agent.r#type,
                    org_level: agent.org_level,
                    role_name: agent.role_name,
                    primary_goal: agent.primary_goal,
                    reports_to,
                    approvable_transitions,
                }
            })
            .collect();

        nodes.sort_by(|a, b| {
            org_level_priority(&a.org_level)
                .cmp(&org_level_priority(&b.org_level))
                .then(a.display_name.cmp(&b.display_name))
        });

        Ok(RuntimeOrgChartResponse {
            workdir: key,
            generated_at: Utc::now().to_rfc3339(),
            org_levels: ORG_LEVELS
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            nodes,
            approval_rules: rules,
        })
    }

    pub async fn validate_approval(
        &self,
        workdir: String,
        from_stage: String,
        to_stage: String,
        approver_agent_id: String,
    ) -> Result<RuntimeApprovalValidateResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_from = normalize_stage_name(&from_stage)?;
        let normalized_to = normalize_stage_name(&to_stage)?;
        let normalized_approver_id = normalize_agent_field(&approver_agent_id, "approverAgentId")?;

        let Some((_, _, required_org_levels, requires_user_approval)) =
            find_approval_rule(&normalized_from, &normalized_to)
        else {
            return Err(ApplicationError::Validation(format!(
                "지원하지 않는 전결 전환입니다: {} -> {}",
                normalized_from, normalized_to
            )));
        };

        let transition_key = build_transition_key(&normalized_from, &normalized_to);
        let settings = self.repository.read_user_agents().await?;
        let approver = settings
            .workdirs
            .get(&key)
            .and_then(|agents| agents.iter().find(|agent| agent.id == normalized_approver_id))
            .cloned()
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "승인 에이전트를 찾을 수 없습니다: {}",
                    normalized_approver_id
                ))
            })?;

        let required_levels: Vec<String> = required_org_levels
            .iter()
            .map(|value| (*value).to_string())
            .collect();

        let approver_payload = RuntimeApprovalValidateApprover {
            agent_id: approver.id.clone(),
            display_name: approver.display_name.clone(),
            org_level: approver.org_level.clone(),
            role_name: approver.role_name.clone(),
        };

        if !required_levels.contains(&approver.org_level) {
            return Ok(RuntimeApprovalValidateResponse {
                ok: true,
                allowed: false,
                transition_key,
                required_org_levels: required_levels,
                requires_user_approval,
                approver: Some(approver_payload),
                reason: format!(
                    "전결 권한 불충분: 승인자 레벨={}, 필요 레벨={}",
                    approver.org_level,
                    required_org_levels.join("|")
                ),
            });
        }

        let reason = if requires_user_approval {
            "전결은 통과했지만 최종 사용자 승인도 필요합니다.".to_string()
        } else {
            format!(
                "전결 통과: {}({}) 승인 가능",
                approver.display_name, approver.role_name
            )
        };

        Ok(RuntimeApprovalValidateResponse {
            ok: true,
            allowed: true,
            transition_key,
            required_org_levels: required_levels,
            requires_user_approval,
            approver: Some(approver_payload),
            reason,
        })
    }

    pub async fn list_agents(
        &self,
        workdir: String,
    ) -> Result<Vec<RuntimeUserAgent>, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let settings = self.repository.read_user_agents().await?;

        Ok(settings.workdirs.get(&key).cloned().unwrap_or_default())
    }

    pub async fn agent_layout(
        &self,
        workdir: String,
    ) -> Result<RuntimeUserLayout, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let settings = self.repository.read_user_agents().await?;

        Ok(settings.layouts.get(&key).cloned().unwrap_or_default())
    }

    pub async fn save_agent_layout(
        &self,
        workdir: String,
        layout: RuntimeUserLayout,
    ) -> Result<RuntimeUserLayout, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let mut settings = self.repository.read_user_agents().await?;
        settings.layouts.insert(key, layout.clone());
        self.repository.write_user_agents(&settings).await?;
        Ok(layout)
    }

    pub async fn create_agent(
        &self,
        input: CreateAgentInput,
    ) -> Result<RuntimeUserAgent, ApplicationError> {
        let CreateAgentInput {
            workdir,
            agent_type,
            display_name,
            persona_summary,
            org_level,
            role_name,
            primary_goal,
        } = input;
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();

        let agent = RuntimeUserAgent {
            id: uuid::Uuid::new_v4().to_string(),
            r#type: normalize_agent_type(&agent_type)?,
            display_name: normalize_agent_field(&display_name, "displayName")?,
            persona_summary: normalize_agent_field(&persona_summary, "personaSummary")?,
            org_level: normalize_org_level(&org_level)?,
            role_name: normalize_agent_field(&role_name, "roleName")?,
            primary_goal: normalize_agent_field(&primary_goal, "primaryGoal")?,
            created_at: Utc::now().to_rfc3339(),
        };

        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(key).or_default();
        bucket.retain(|item| item.id != agent.id);
        bucket.insert(0, agent.clone());
        self.repository.write_user_agents(&settings).await?;

        Ok(agent)
    }

    pub async fn update_agent(
        &self,
        input: UpdateAgentInput,
    ) -> Result<RuntimeUserAgent, ApplicationError> {
        let UpdateAgentInput {
            workdir,
            agent_id,
            agent_type,
            display_name,
            persona_summary,
            org_level,
            role_name,
            primary_goal,
        } = input;
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_id = normalize_agent_field(&agent_id, "agentId")?;

        let mut settings = self.repository.read_user_agents().await?;
        let Some(bucket) = settings.workdirs.get_mut(&key) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };

        let Some(index) = bucket.iter().position(|item| item.id == normalized_id) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };

        if let Some(value) = agent_type {
            bucket[index].r#type = normalize_agent_type(&value)?;
        }
        if let Some(value) = display_name {
            bucket[index].display_name = normalize_agent_field(&value, "displayName")?;
        }
        if let Some(value) = persona_summary {
            bucket[index].persona_summary = normalize_agent_field(&value, "personaSummary")?;
        }
        if let Some(value) = org_level {
            bucket[index].org_level = normalize_org_level(&value)?;
        }
        if let Some(value) = role_name {
            bucket[index].role_name = normalize_agent_field(&value, "roleName")?;
        }
        if let Some(value) = primary_goal {
            bucket[index].primary_goal = normalize_agent_field(&value, "primaryGoal")?;
        }

        let updated = bucket[index].clone();
        self.repository.write_user_agents(&settings).await?;
        Ok(updated)
    }

    pub async fn delete_agent(
        &self,
        workdir: String,
        agent_id: String,
    ) -> Result<(), ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_id = normalize_agent_field(&agent_id, "agentId")?;

        let mut settings = self.repository.read_user_agents().await?;
        let Some(bucket) = settings.workdirs.get_mut(&key) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };

        let before = bucket.len();
        bucket.retain(|item| item.id != normalized_id);
        if bucket.len() == before {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        }

        if bucket.is_empty() {
            settings.workdirs.remove(&key);
        }

        if let Some(layout) = settings.layouts.get_mut(&key) {
            layout.positions.remove(&normalized_id);
            layout.sizes.remove(&normalized_id);
        }

        self.repository.write_user_agents(&settings).await?;
        Ok(())
    }

    pub async fn current_workdir(&self) -> Option<String> {
        let state = self.state.lock().await;
        state
            .active
            .as_ref()
            .map(|active| active.workdir.to_string_lossy().to_string())
    }

    pub async fn init(
        &self,
        workdir: String,
        reset: bool,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let init_result = self
            .repository
            .init_workspace(normalized.clone(), reset)
            .await?;
        let snapshot = self
            .snapshot_for_workdir(normalized.clone(), &init_result.paths, None, None, false)
            .await?;
        self.broadcast_snapshot(&normalized, &snapshot);
        Ok(snapshot)
    }

    pub async fn status(&self, workdir: String) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());

        let (is_running, log_ref) = self.runtime_status_and_logs(&normalized).await;

        self.snapshot_for_workdir(normalized, &paths, log_ref, None, is_running)
            .await
    }

    pub async fn start(&self, workdir: String) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;

        self.stop_if_other_runtime(&normalized).await?;

        {
            let state = self.state.lock().await;
            if let Some(active) = state.active.as_ref()
                && active.workdir == normalized
                && !active.join_handle.is_finished()
            {
                let paths = self.repository.resolve_paths(normalized.clone());
                let snapshot = self
                    .snapshot_for_workdir(
                        normalized.clone(),
                        &paths,
                        Some(active.logs.clone()),
                        None,
                        true,
                    )
                    .await?;
                return Ok(snapshot);
            }
        }

        let init_result = self
            .repository
            .init_workspace(normalized.clone(), false)
            .await?;
        let tasks = self.repository.read_tasks(&init_result.paths).await?;

        let runtime_state = RuntimeStateFile {
            status: "running".to_string(),
            updated_at: Utc::now().to_rfc3339(),
            active_workdir: normalized.to_string_lossy().to_string(),
            started_at: Some(Utc::now().to_rfc3339()),
            guideline_path: Some(
                init_result
                    .paths
                    .guideline_path
                    .to_string_lossy()
                    .to_string(),
            ),
            processed_events: Some(0),
            pid: Some(std::process::id()),
            llm_enabled: Some(self.llm.is_enabled()),
            llm_model: Some(self.llm.model_name()),
            role_prompt_version: Some(ROLE_PROMPT_VERSION.to_string()),
            stopped_at: None,
            reason: None,
        };

        self.repository
            .write_runtime_state(&init_result.paths, &runtime_state)
            .await?;

        let logs = Arc::new(RwLock::new(LogBuffers::default()));
        let (stop_tx, stop_rx) = oneshot::channel::<String>();

        let loop_repo = self.repository.clone();
        let loop_llm = self.llm.clone();
        let loop_push_tx = self.push_tx.clone();
        let loop_paths = init_result.paths.clone();
        let loop_workdir = normalized.clone();
        let loop_config = self.config.clone();
        let loop_logs = logs.clone();
        let guideline_excerpt = init_result.guideline_excerpt.clone();

        let join_handle = tokio::spawn(async move {
            run_runtime_loop(RuntimeLoopArgs {
                repository: loop_repo,
                llm: loop_llm,
                push_tx: loop_push_tx,
                paths: loop_paths,
                workdir: loop_workdir,
                logs: loop_logs,
                config: loop_config,
                guideline_excerpt,
                tasks,
                stop_rx,
            })
            .await;
        });

        {
            let mut state = self.state.lock().await;
            state.active = Some(ActiveRuntime {
                workdir: normalized.clone(),
                stop_tx: Some(stop_tx),
                join_handle,
                logs: logs.clone(),
            });
        }

        let snapshot = self
            .snapshot_for_workdir(
                normalized.clone(),
                &init_result.paths,
                Some(logs),
                None,
                true,
            )
            .await?;

        self.broadcast_snapshot(&normalized, &snapshot);
        Ok(snapshot)
    }

    pub async fn stop(&self, workdir: Option<String>) -> Result<RuntimeSnapshot, ApplicationError> {
        let requested = match workdir {
            Some(value) if !value.trim().is_empty() => Some(normalize_workdir(&value)?),
            _ => None,
        };

        let (active, active_workdir) = {
            let mut state = self.state.lock().await;
            let active_workdir = state.active.as_ref().map(|runtime| runtime.workdir.clone());
            (state.active.take(), active_workdir)
        };

        if let Some(mut active_runtime) = active {
            if let Some(stop_tx) = active_runtime.stop_tx.take() {
                let _ = stop_tx.send("SIGINT".to_string());
            }

            if let Err(join_err) = active_runtime.join_handle.await {
                error!("runtime join error: {}", join_err);
            }
        }

        let target = if let Some(requested_workdir) = requested {
            requested_workdir
        } else if let Some(current) = active_workdir {
            current
        } else {
            let empty = RuntimeSnapshot {
                workdir: None,
                initialized: false,
                is_running: false,
                runtime_state: None,
                live_state: None,
                events: vec![],
                stdout: vec![],
                stderr: vec![],
            };
            return Ok(empty);
        };

        let paths = self.repository.resolve_paths(target.clone());
        let snapshot = self
            .snapshot_for_workdir(target.clone(), &paths, None, None, false)
            .await?;
        self.broadcast_snapshot(&target, &snapshot);
        Ok(snapshot)
    }

    pub async fn command(
        &self,
        workdir: String,
        agent_id: String,
        provider: String,
        language: Option<String>,
        command: String,
    ) -> Result<RuntimeCommandResponse, ApplicationError> {
        let normalized_workdir = normalize_workdir(&workdir)?;
        if !normalized_workdir.exists() {
            return Err(ApplicationError::NotFound(format!(
                "workdir를 찾을 수 없습니다: {}",
                normalized_workdir.to_string_lossy()
            )));
        }

        if !normalized_workdir.is_dir() {
            return Err(ApplicationError::Validation(format!(
                "workdir는 디렉토리여야 합니다: {}",
                normalized_workdir.to_string_lossy()
            )));
        }

        if agent_id.trim().is_empty() {
            return Err(ApplicationError::Validation(
                "agent는 비어있지 않은 문자열이어야 합니다.".to_string(),
            ));
        }

        let provider_binary = resolve_provider_binary(&provider)?;
        let normalized_language = normalize_optional_language(language)?;
        let command_with_language =
            apply_language_instruction(&command, normalized_language.as_deref());
        let cli_args = resolve_cli_args(&provider_binary, &command_with_language)?;
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let timeout_ms = std::env::var("AGENT_COMPANY_CLI_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(120_000);
        let (cancel_tx, cancel_rx) = oneshot::channel::<String>();

        let push_tx = self.push_tx.clone();
        let workdir_for_task = normalized_workdir;
        let stream_agent_for_task = agent_id;
        let provider_for_task = provider_binary;
        let request_id_for_task = request_id.clone();
        let state_for_task = self.state.clone();

        {
            let mut state = self.state.lock().await;
            state.active_commands.insert(
                request_id.clone(),
                ActiveCommand {
                    workdir: workdir_for_task.clone(),
                    agent: stream_agent_for_task.clone(),
                    cancel_tx: Some(cancel_tx),
                },
            );
        }

        tokio::spawn(async move {
            execute_agent_command(ExecuteAgentCommandArgs {
                push_tx,
                workdir: workdir_for_task,
                stream_agent: stream_agent_for_task,
                provider_binary: provider_for_task,
                request_id: request_id_for_task,
                cli_args,
                timeout_ms,
                cancel_rx,
                execution_state: state_for_task,
            })
            .await;
        });

        Ok(RuntimeCommandResponse {
            ok: true,
            request_id: request_id.clone(),
        })
    }

    pub async fn cancel_command(
        &self,
        workdir: String,
        agent_id: String,
        request_id: String,
    ) -> Result<RuntimeCommandResponse, ApplicationError> {
        let normalized_workdir = normalize_workdir(&workdir)?;
        let normalized_agent = normalize_agent_field(&agent_id, "agent")?;
        let normalized_request_id = normalize_agent_field(&request_id, "requestId")?;

        let cancel_tx = {
            let mut state = self.state.lock().await;
            let Some(active_command) = state.active_commands.get_mut(&normalized_request_id) else {
                return Err(ApplicationError::NotFound(format!(
                    "실행 중인 명령을 찾을 수 없습니다: {}",
                    normalized_request_id
                )));
            };

            if active_command.workdir != normalized_workdir
                || active_command.agent != normalized_agent
            {
                return Err(ApplicationError::NotFound(format!(
                    "요청한 에이전트 명령을 찾을 수 없습니다: {}",
                    normalized_request_id
                )));
            }

            active_command.cancel_tx.take().ok_or_else(|| {
                ApplicationError::Validation("이미 취소 요청이 전송된 명령입니다.".to_string())
            })?
        };

        cancel_tx
            .send("USER_CANCEL".to_string())
            .map_err(|_| ApplicationError::Validation("이미 종료된 명령입니다.".to_string()))?;

        Ok(RuntimeCommandResponse {
            ok: true,
            request_id: normalized_request_id,
        })
    }

    async fn stop_if_other_runtime(&self, target_workdir: &Path) -> Result<(), ApplicationError> {
        let should_stop = {
            let state = self.state.lock().await;
            if let Some(active) = state.active.as_ref() {
                active.workdir != *target_workdir && !active.join_handle.is_finished()
            } else {
                false
            }
        };

        if should_stop {
            self.stop(None).await?;
        }

        Ok(())
    }

    async fn runtime_status_and_logs(
        &self,
        workdir: &Path,
    ) -> (bool, Option<Arc<RwLock<LogBuffers>>>) {
        let state = self.state.lock().await;
        if let Some(active) = state.active.as_ref()
            && active.workdir == *workdir
            && !active.join_handle.is_finished()
        {
            return (true, Some(active.logs.clone()));
        }

        (false, None)
    }

    async fn snapshot_for_workdir(
        &self,
        workdir: PathBuf,
        paths: &RuntimePaths,
        log_buffers: Option<Arc<RwLock<LogBuffers>>>,
        force_workdir: Option<String>,
        is_running: bool,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let initialized = self.repository.workspace_exists(workdir.as_path()).await;
        let runtime_state = self.repository.read_runtime_state_value(paths).await?;
        let live_state = self.repository.read_live_state_value(paths).await?;
        let events = self
            .repository
            .read_events_tail(paths, self.config.events_tail_limit)
            .await?;

        let (stdout, stderr) = if let Some(buffers) = log_buffers {
            let read = buffers.read().await;
            (read.stdout_vec(), read.stderr_vec())
        } else {
            (vec![], vec![])
        };

        Ok(RuntimeSnapshot {
            workdir: Some(force_workdir.unwrap_or_else(|| workdir.to_string_lossy().to_string())),
            initialized,
            is_running,
            runtime_state,
            live_state,
            events,
            stdout,
            stderr,
        })
    }

    fn broadcast_snapshot(&self, workdir: &Path, snapshot: &RuntimeSnapshot) {
        let envelope = build_envelope("runtime:snapshot", snapshot);
        if let Ok(payload) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: Some(workdir.to_string_lossy().to_string()),
                payload,
            });
        }
    }

    pub fn build_connected_message(&self, workdir: Option<String>) -> Value {
        serde_json::to_value(build_envelope(
            "runtime:connected",
            serde_json::json!({ "workdir": workdir }),
        ))
        .unwrap_or_else(|_| serde_json::json!({}))
    }

    pub fn build_subscribed_message(&self, workdir: Option<String>) -> Value {
        serde_json::to_value(build_envelope(
            "runtime:subscribed",
            serde_json::json!({ "workdir": workdir }),
        ))
        .unwrap_or_else(|_| serde_json::json!({}))
    }

    pub fn build_error_message(&self, message: impl Into<String>) -> Value {
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let payload = RuntimeErrorPayload {
            error_code: "TRANSPORT_ERROR".to_string(),
            message: message.into(),
            request_id: request_id.clone(),
        };

        serde_json::to_value(build_envelope("runtime:error", payload))
            .unwrap_or_else(|_| serde_json::json!({}))
    }
}

async fn load_guideline_roles(
    roles_dir: &Path,
) -> Result<Vec<RuntimeAgentGuidelineRoleItem>, ApplicationError> {
    if !roles_dir.exists() {
        return Ok(vec![]);
    }

    let mut files = Vec::new();
    let mut entries = fs::read_dir(roles_dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        let is_markdown = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("md"))
            .unwrap_or(false);
        if !is_markdown {
            continue;
        }

        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if stem == "readme" || stem == "role-template" {
            continue;
        }

        files.push(path);
    }

    files.sort();

    let mut roles = Vec::new();
    for path in files {
        let raw = fs::read_to_string(&path).await?;
        let parsed = parse_role_guideline_content(&raw);
        let role_name = match parsed.role_name {
            Some(value) => value,
            None => path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .trim()
                .to_string(),
        };
        if role_name.is_empty() {
            continue;
        }

        let org_level = match parsed.org_level {
            Some(value) => normalize_org_level(&value)?,
            None => infer_org_level_from_role_name(&role_name),
        };

        roles.push(RuntimeAgentGuidelineRoleItem {
            role_name,
            org_level,
            source_path: path.to_string_lossy().to_string(),
        });
    }

    Ok(roles)
}

#[derive(Debug, Default)]
struct ParsedRoleGuideline {
    role_name: Option<String>,
    org_level: Option<String>,
}

fn parse_role_guideline_content(content: &str) -> ParsedRoleGuideline {
    let mut parsed = ParsedRoleGuideline::default();
    let mut section = "";

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with("## ") {
            section = match line {
                "## Role Name" => "role_name",
                "## Org Level" => "org_level",
                _ => "",
            };
            continue;
        }

        if section.is_empty() {
            continue;
        }

        let normalized = line.trim_matches('`').trim().to_string();
        if normalized.is_empty() {
            continue;
        }

        if section == "role_name" && parsed.role_name.is_none() {
            parsed.role_name = Some(normalized);
            continue;
        }

        if section == "org_level" && parsed.org_level.is_none() {
            parsed.org_level = Some(normalized);
        }
    }

    parsed
}

fn default_guideline_roles() -> Vec<RuntimeAgentGuidelineRoleItem> {
    vec![
        RuntimeAgentGuidelineRoleItem {
            role_name: "strategy-chief".to_string(),
            org_level: "chief".to_string(),
            source_path: "docs/agents/roles/strategy-chief.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "delivery-lead".to_string(),
            org_level: "lead".to_string(),
            source_path: "docs/agents/roles/delivery-lead.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "implementation-engineer".to_string(),
            org_level: "member".to_string(),
            source_path: "docs/agents/roles/implementation-engineer.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "data-analyst".to_string(),
            org_level: "member".to_string(),
            source_path: "docs/agents/roles/data-analyst.md".to_string(),
        },
    ]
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

fn org_level_priority(level: &str) -> usize {
    match level {
        "chief" => 0,
        "lead" => 1,
        "member" => 2,
        _ => 3,
    }
}

fn build_transition_key(from_stage: &str, to_stage: &str) -> String {
    format!("{from_stage}->{to_stage}")
}

fn normalize_stage_name(value: &str) -> Result<String, ApplicationError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(
            "stage는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    let normalized = trimmed
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect::<String>();

    let compact = normalized
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");

    if compact.is_empty() {
        return Err(ApplicationError::Validation(
            "stage는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    Ok(compact)
}

fn find_approval_rule(
    from_stage: &str,
    to_stage: &str,
) -> Option<(&'static str, &'static str, &'static [&'static str], bool)> {
    APPROVAL_RULES
        .iter()
        .copied()
        .find(|(from, to, _, _)| *from == from_stage && *to == to_stage)
}

fn build_approval_rules() -> Vec<RuntimeApprovalRuleItem> {
    APPROVAL_RULES
        .iter()
        .map(|(from_stage, to_stage, required_org_levels, requires_user_approval)| {
            RuntimeApprovalRuleItem {
                from_stage: (*from_stage).to_string(),
                to_stage: (*to_stage).to_string(),
                transition_key: build_transition_key(from_stage, to_stage),
                required_org_levels: required_org_levels
                    .iter()
                    .map(|level| (*level).to_string())
                    .collect(),
                requires_user_approval: *requires_user_approval,
            }
        })
        .collect()
}

fn normalize_agent_field(value: &str, field: &str) -> Result<String, ApplicationError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "{field}는 비어있지 않은 문자열이어야 합니다."
        )));
    }

    Ok(trimmed.to_string())
}

fn normalize_org_level(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "orgLevel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        "chief" | "lead" | "member" => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 orgLevel입니다: {}",
            value
        ))),
    }
}

fn normalize_agent_type(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "type은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        "codex" | "claude" | "gemini" => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 agent type입니다: {}",
            value
        ))),
    }
}

fn resolve_provider_binary(agent: &str) -> Result<String, ApplicationError> {
    let normalized = agent.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "agent는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    if normalized == "claude" || normalized.contains("claude") {
        return Ok("claude".to_string());
    }

    if normalized == "gemini" || normalized.contains("gemini") {
        return Ok("gemini".to_string());
    }

    if normalized == "codex" || normalized.contains("codex") {
        return Ok("codex".to_string());
    }

    Err(ApplicationError::Validation(format!(
        "지원하지 않는 agent/provider입니다: {}",
        agent
    )))
}

fn build_provider_status_item(provider: &str, binary: &str) -> ProviderStatusItem {
    let installed = is_binary_installed(binary);
    ProviderStatusItem {
        provider: provider.to_string(),
        binary: binary.to_string(),
        installed,
        creatable: installed,
        reason: if installed {
            None
        } else {
            Some(format!(
                "`{}` CLI가 PATH에서 발견되지 않아 생성이 비활성화됩니다.",
                binary
            ))
        },
    }
}

fn is_binary_installed(binary: &str) -> bool {
    let Some(path_value) = env::var_os("PATH") else {
        return false;
    };

    for dir in env::split_paths(&path_value) {
        if cfg!(windows) {
            for suffix in windows_executable_suffixes() {
                let candidate = if suffix.is_empty() {
                    dir.join(binary)
                } else {
                    dir.join(format!("{}{}", binary, suffix))
                };

                if candidate.is_file() {
                    return true;
                }
            }
            continue;
        }

        if dir.join(binary).is_file() {
            return true;
        }
    }

    false
}

fn windows_executable_suffixes() -> Vec<String> {
    let mut values = vec![String::new()];
    if let Some(raw) = env::var_os("PATHEXT") {
        let normalized = raw.to_string_lossy();
        for token in normalized.split(';') {
            let trimmed = token.trim();
            if trimmed.is_empty() {
                continue;
            }
            values.push(trimmed.to_string());
        }
    }

    values
}

fn resolve_cli_args(
    provider_binary: &str,
    raw_command: &str,
) -> Result<Vec<String>, ApplicationError> {
    let trimmed = raw_command.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(
            "command는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    if let Some(rest) = trimmed.strip_prefix("args:") {
        let raw_args = rest.trim();
        if raw_args.is_empty() {
            return Err(ApplicationError::Validation(
                "args: 뒤에 실행 인자를 입력해 주세요.".to_string(),
            ));
        }

        let parsed = shlex::split(raw_args).ok_or_else(|| {
            ApplicationError::Validation(
                "명령 인자 파싱에 실패했습니다. 따옴표를 확인해 주세요.".to_string(),
            )
        })?;

        if parsed.is_empty() {
            return Err(ApplicationError::Validation(
                "실행 인자가 비어 있습니다.".to_string(),
            ));
        }

        return Ok(parsed);
    }

    if provider_binary == "codex" {
        return Ok(vec!["exec".to_string(), trimmed.to_string()]);
    }

    Ok(vec![trimmed.to_string()])
}

fn normalize_optional_language(
    language: Option<String>,
) -> Result<Option<String>, ApplicationError> {
    let Some(language) = language else {
        return Ok(None);
    };

    let trimmed = language.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    if trimmed.len() > 64 {
        return Err(ApplicationError::Validation(
            "language는 64자 이하여야 합니다.".to_string(),
        ));
    }

    Ok(Some(trimmed.to_string()))
}

fn apply_language_instruction(command: &str, language: Option<&str>) -> String {
    let trimmed = command.trim();
    let Some(language) = language else {
        return trimmed.to_string();
    };

    if trimmed.starts_with("args:") {
        return trimmed.to_string();
    }

    format!(
        "{}\n\n[Response Language]\n모든 사용자 응답은 반드시 {}로 작성하고, 코드/명령어/경로는 원문을 유지하세요.",
        trimmed, language
    )
}

struct ExecuteAgentCommandArgs {
    push_tx: broadcast::Sender<WsPushEvent>,
    workdir: PathBuf,
    stream_agent: String,
    provider_binary: String,
    request_id: String,
    cli_args: Vec<String>,
    timeout_ms: u64,
    cancel_rx: oneshot::Receiver<String>,
    execution_state: Arc<Mutex<RuntimeExecutionState>>,
}

async fn execute_agent_command(args: ExecuteAgentCommandArgs) {
    let ExecuteAgentCommandArgs {
        push_tx,
        workdir,
        stream_agent,
        provider_binary,
        request_id,
        cli_args,
        timeout_ms,
        mut cancel_rx,
        execution_state,
    } = args;
    let workdir_string = workdir.to_string_lossy().to_string();
    let rendered_command = format!("{} {}", provider_binary, cli_args.join(" "));

    push_agent_stream_message(
        &push_tx,
        &workdir_string,
        &stream_agent,
        &request_id,
        "system",
        format!("실행 시작: {}", rendered_command),
    );

    let mut child = match Command::new(&provider_binary)
        .args(&cli_args)
        .current_dir(&workdir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            push_agent_stream_message(
                &push_tx,
                &workdir_string,
                &stream_agent,
                &request_id,
                "stderr",
                format!("실행 실패: {}", error),
            );
            remove_active_command(&execution_state, &request_id).await;
            return;
        }
    };

    let mut stdout_task = None;
    if let Some(stdout) = child.stdout.take() {
        let push_tx_clone = push_tx.clone();
        let workdir_clone = workdir_string.clone();
        let stream_agent_clone = stream_agent.clone();
        let request_id_clone = request_id.clone();
        stdout_task = Some(tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stdout",
                            line,
                        );
                    }
                    Ok(None) => break,
                    Err(error) => {
                        push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stderr",
                            format!("stdout 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }
        }));
    }

    let mut stderr_task = None;
    if let Some(stderr) = child.stderr.take() {
        let push_tx_clone = push_tx.clone();
        let workdir_clone = workdir_string.clone();
        let stream_agent_clone = stream_agent.clone();
        let request_id_clone = request_id.clone();
        stderr_task = Some(tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stderr",
                            line,
                        );
                    }
                    Ok(None) => break,
                    Err(error) => {
                        push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stderr",
                            format!("stderr 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }
        }));
    }

    tokio::select! {
        cancel_reason = &mut cancel_rx => {
            let reason = cancel_reason.unwrap_or_else(|_| "USER_CANCEL".to_string());
            if let Err(error) = child.kill().await {
                push_agent_stream_message(
                    &push_tx,
                    &workdir_string,
                    &stream_agent,
                    &request_id,
                    "stderr",
                    format!("실행 취소 kill 실패: {}", error),
                );
            }

            if let Err(error) = child.wait().await {
                push_agent_stream_message(
                    &push_tx,
                    &workdir_string,
                    &stream_agent,
                    &request_id,
                    "stderr",
                    format!("취소 후 프로세스 종료 대기 실패: {}", error),
                );
            }

            push_agent_stream_message(
                &push_tx,
                &workdir_string,
                &stream_agent,
                &request_id,
                "system",
                format!("실행 취소: {}", reason),
            );
        }
        wait_result = tokio::time::timeout(Duration::from_millis(timeout_ms), child.wait()) => {
            match wait_result {
                Ok(Ok(status)) => {
                    let status_message = if let Some(code) = status.code() {
                        format!("실행 종료: exitCode={}", code)
                    } else {
                        "실행 종료: signal 종료".to_string()
                    };
                    push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "system",
                        status_message,
                    );
                }
                Ok(Err(error)) => {
                    push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "stderr",
                        format!("프로세스 종료 대기 실패: {}", error),
                    );
                }
                Err(_) => {
                    let _ = child.kill().await;
                    push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "stderr",
                        format!("실행 시간 초과: {}ms", timeout_ms),
                    );
                }
            }
        }
    }

    if let Some(task) = stdout_task {
        let _ = task.await;
    }
    if let Some(task) = stderr_task {
        let _ = task.await;
    }

    remove_active_command(&execution_state, &request_id).await;
}

async fn remove_active_command(
    execution_state: &Arc<Mutex<RuntimeExecutionState>>,
    request_id: &str,
) {
    let mut state = execution_state.lock().await;
    state.active_commands.remove(request_id);
}

fn normalize_workdir(raw: &str) -> Result<PathBuf, ApplicationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(
            "workdir는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    let parsed = PathBuf::from(trimmed);
    if parsed.is_absolute() {
        return Ok(parsed);
    }

    let current_dir = std::env::current_dir().map_err(|error| {
        ApplicationError::Runtime(format!("현재 디렉토리 확인 실패: {}", error))
    })?;

    Ok(current_dir.join(parsed))
}

fn normalize_runtime_user_settings(settings: RuntimeUserSettings) -> RuntimeUserSettings {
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

    RuntimeUserSettings { workdir, workdirs }
}

struct RuntimeLoopArgs {
    repository: Arc<dyn RuntimeRepository>,
    llm: Arc<dyn LlmPort>,
    push_tx: broadcast::Sender<WsPushEvent>,
    paths: RuntimePaths,
    workdir: PathBuf,
    logs: Arc<RwLock<LogBuffers>>,
    config: RuntimeConfig,
    guideline_excerpt: String,
    tasks: Vec<WorkTask>,
    stop_rx: oneshot::Receiver<String>,
}

async fn run_runtime_loop(args: RuntimeLoopArgs) {
    let mut tasks = args.tasks;

    let mut runtime_state = RuntimeStateFile {
        status: "running".to_string(),
        updated_at: Utc::now().to_rfc3339(),
        active_workdir: args.workdir.to_string_lossy().to_string(),
        started_at: Some(Utc::now().to_rfc3339()),
        guideline_path: Some(args.paths.guideline_path.to_string_lossy().to_string()),
        processed_events: Some(0),
        pid: Some(std::process::id()),
        llm_enabled: Some(args.llm.is_enabled()),
        llm_model: Some(args.llm.model_name()),
        role_prompt_version: Some(ROLE_PROMPT_VERSION.to_string()),
        stopped_at: None,
        reason: None,
    };

    let mut task_index = 0usize;
    let mut stage_index = 0usize;
    let mut recent_events: Vec<RuntimeEvent> = Vec::new();
    let mut stop_rx = args.stop_rx;

    push_stdout(
        &args.logs,
        format!(
            "[agent-company] workdir: {}",
            args.workdir.to_string_lossy()
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        format!(
            "[agent-company] guideline: {}",
            args.paths.guideline_path.to_string_lossy()
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        format!(
            "[agent-company] mode: {}",
            if args.llm.is_enabled() {
                format!("llm:{}", args.llm.model_name())
            } else {
                "simulation".to_string()
            }
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        "[agent-company] 실시간 에이전트 루프 시작 (종료: Ctrl+C)".to_string(),
    )
    .await;

    let workdir_string = args.workdir.to_string_lossy().to_string();

    loop {
        tokio::select! {
            reason = &mut stop_rx => {
                let reason = reason.unwrap_or_else(|_| "STOP".to_string());
                runtime_state.status = "stopped".to_string();
                runtime_state.updated_at = Utc::now().to_rfc3339();
                runtime_state.stopped_at = Some(Utc::now().to_rfc3339());
                runtime_state.reason = Some(reason.clone());

                if let Err(err) = args.repository.write_runtime_state(&args.paths, &runtime_state).await {
                    error!("failed to write stop runtime state: {}", err);
                }

                push_stdout(&args.logs, format!("[agent-company] 종료: {}", reason)).await;
                push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, false).await;
                break;
            }
            _ = tokio::time::sleep(Duration::from_millis(args.config.loop_interval_ms)) => {
                let now = Utc::now().to_rfc3339();

                let Some(active_task) = tasks.get_mut(task_index) else {
                    let idle_event = RuntimeEvent {
                        timestamp: now.clone(),
                        level: "info".to_string(),
                        stage: "IDLE".to_string(),
                        agent: "chief-integration".to_string(),
                        work_id: "-".to_string(),
                        title: None,
                        message: "처리할 작업이 없어 대기 중입니다.".to_string(),
                        source: None,
                    };

                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                        *processed += 1;
                    }
                    runtime_state.updated_at = now.clone();

                    recent_events.insert(0, idle_event.clone());
                    recent_events.truncate(20);

                    let live = LiveStateFile {
                        active_task: None,
                        last_event: Some(idle_event.clone()),
                        recent_events: recent_events.clone(),
                    };

                    let _ = args.repository.append_event(&args.paths, &idle_event).await;
                    let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                    let _ = args.repository.write_live_state(&args.paths, &live).await;

                    push_stdout(
                        &args.logs,
                        format!("[{}] [{}] {}", idle_event.timestamp, idle_event.agent, idle_event.message),
                    )
                    .await;
                    push_log_message(&args.push_tx, &workdir_string, "stdout", &format!("[{}] [{}] {}", idle_event.timestamp, idle_event.agent, idle_event.message));
                    push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, true).await;
                    continue;
                };

                let stage = STAGES[stage_index];
                let agent = match stage_agent(stage) {
                    Ok(value) => value.to_string(),
                    Err(err) => {
                        let error_line = format!("stage resolve error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        continue;
                    }
                };

                transition_task_status(active_task, stage);

                let mut message = default_stage_message(active_task, stage);
                let mut source = Some("template".to_string());

                if args.llm.is_enabled() {
                    let role = role_from_agent(&agent).to_string();
                    let dod_summary = active_task.dod.join(", ");
                    let llm_input = LlmGenerationInput {
                        guideline_excerpt: args.guideline_excerpt.clone(),
                        stage: stage.to_string(),
                        agent: agent.clone(),
                        role: role.clone(),
                        stage_intent: stage_prompt(stage).to_string(),
                        work_id: active_task.work_id.clone(),
                        title: active_task.title.clone(),
                        dod_summary,
                        role_prompt: role_prompt(&role).to_string(),
                        role_prompt_version: ROLE_PROMPT_VERSION.to_string(),
                    };

                    match args.llm.generate_stage_message(llm_input).await {
                        Ok(Some(llm_message)) => {
                            message = llm_message;
                            source = Some("llm".to_string());
                        }
                        Ok(None) => {}
                        Err(err) => {
                            let error_line = format!("llm error: {}", err);
                            push_stderr(&args.logs, error_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        }
                    }
                }

                let event = RuntimeEvent {
                    timestamp: now.clone(),
                    level: stage_level(stage).to_string(),
                    stage: stage.to_string(),
                    agent: agent.clone(),
                    work_id: active_task.work_id.clone(),
                    title: Some(active_task.title.clone()),
                    message,
                    source,
                };

                if let Some(processed) = runtime_state.processed_events.as_mut() {
                    *processed += 1;
                }
                runtime_state.updated_at = now;

                recent_events.insert(0, event.clone());
                recent_events.truncate(20);

                let live_state = LiveStateFile {
                    active_task: Some(active_task.clone()),
                    last_event: Some(event.clone()),
                    recent_events: recent_events.clone(),
                };

                let _ = args.repository.append_event(&args.paths, &event).await;
                let _ = args.repository.write_tasks(&args.paths, &tasks).await;
                let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                let _ = args.repository.write_live_state(&args.paths, &live_state).await;

                let log_line = format!("[{}] [{}] {}", event.timestamp, event.agent, event.message);
                push_stdout(&args.logs, log_line.clone()).await;
                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, true).await;

                if stage_index >= STAGES.len() - 1 {
                    stage_index = 0;
                    task_index += 1;
                    if task_index >= tasks.len() {
                        task_index = 0;
                        for task in &mut tasks {
                            task.status = "pending".to_string();
                        }
                    }
                } else {
                    stage_index += 1;
                }
            }
        }
    }
}

async fn push_snapshot(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    logs: &Arc<RwLock<LogBuffers>>,
    is_running: bool,
) {
    let runtime_state = match repository.read_runtime_state_value(paths).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read runtime state: {}", err);
            None
        }
    };
    let live_state = match repository.read_live_state_value(paths).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read live state: {}", err);
            None
        }
    };
    let events = match repository.read_events_tail(paths, 30).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read events: {}", err);
            vec![]
        }
    };

    let log_values = logs.read().await;

    let snapshot = RuntimeSnapshot {
        workdir: Some(workdir.to_string()),
        initialized: repository.workspace_exists(Path::new(workdir)).await,
        is_running,
        runtime_state,
        live_state,
        events,
        stdout: log_values.stdout_vec(),
        stderr: log_values.stderr_vec(),
    };

    let envelope = build_envelope("runtime:snapshot", snapshot);
    if let Ok(payload) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload,
        });
    }
}

fn push_log_message(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    stream: &str,
    line: &str,
) {
    let payload = RuntimeLogPayload {
        workdir: workdir.to_string(),
        stream: stream.to_string(),
        line: line.to_string(),
        timestamp: Utc::now().to_rfc3339(),
    };

    let envelope = build_envelope("runtime:log", payload);
    if let Ok(value) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload: value,
        });
    }
}

fn push_agent_stream_message(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    agent: &str,
    request_id: &str,
    stream: &str,
    content: impl Into<String>,
) {
    let content = content.into();
    let payload = RuntimeAgentStreamPayload {
        workdir: workdir.to_string(),
        agent: agent.to_string(),
        stream: stream.to_string(),
        content: truncate_stream_content(&content),
        request_id: request_id.to_string(),
        timestamp: Utc::now().to_rfc3339(),
    };

    let envelope = build_envelope("runtime:agent_stream", payload);
    if let Ok(value) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload: value,
        });
    }
}

fn truncate_stream_content(raw: &str) -> String {
    let max_len = 4_000usize;
    let mut output: String = raw.chars().take(max_len).collect();
    if raw.chars().count() > max_len {
        output.push_str(" ...");
    }
    output
}

async fn push_stdout(logs: &Arc<RwLock<LogBuffers>>, line: String) {
    let mut write = logs.write().await;
    write.push_stdout(line);
}

async fn push_stderr(logs: &Arc<RwLock<LogBuffers>>, line: String) {
    let mut write = logs.write().await;
    write.push_stderr(line);
}

#[allow(dead_code)]
fn new_request_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("req-{}", millis)
}

#[cfg(test)]
mod tests {
    use super::{apply_language_instruction, normalize_optional_language};
    use crate::application::errors::ApplicationError;

    #[test]
    fn normalize_optional_language_returns_none_when_empty() {
        let value = normalize_optional_language(Some("   ".to_string()));
        assert!(matches!(value, Ok(None)));
    }

    #[test]
    fn normalize_optional_language_rejects_too_long_values() {
        let input = "a".repeat(65);
        let result = normalize_optional_language(Some(input));

        assert!(matches!(result, Err(ApplicationError::Validation(_))));
    }

    #[test]
    fn apply_language_instruction_appends_language_guide_to_prompt_mode() {
        let rendered = apply_language_instruction("원인 분석해줘", Some("Korean"));

        assert!(rendered.contains("원인 분석해줘"));
        assert!(rendered.contains("Korean"));
        assert!(rendered.contains("[Response Language]"));
    }

    #[test]
    fn apply_language_instruction_keeps_args_mode_unchanged() {
        let rendered = apply_language_instruction("args: --help", Some("Korean"));
        assert_eq!(rendered, "args: --help");
    }
}
