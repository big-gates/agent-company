use std::{
    collections::{HashMap, HashSet, VecDeque},
    env,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::{Mutex, RwLock, broadcast, oneshot},
    task::{JoinHandle, JoinSet},
};
use tracing::{error, info, warn};

use crate::{
    application::{
        dto::{
            envelope::build_envelope,
            runtime::{
                ProviderStatusItem, RuntimeAgentGuidelineRoleItem, RuntimeAgentGuidelinesResponse,
                RuntimeAgentMessageResponse, RuntimeAgentStreamPayload, RuntimeApprovalRuleItem,
                RuntimeApprovalValidateApprover, RuntimeApprovalValidateResponse,
                RuntimeCommandResponse, RuntimeDirectiveResponse, RuntimeErrorPayload,
                RuntimeExecutionSettingsRequest, RuntimeExecutionSettingsResponse,
                RuntimeLogPayload, RuntimeMetricsResponse, RuntimeOperatingModeResponse,
                RuntimeOrgChartGroupItem, RuntimeOrgChartNodeItem, RuntimeOrgChartResponse,
                RuntimeProvidersResponse, RuntimeScalingDecisionItem, RuntimeScalingLeadStatus,
                RuntimeScalingMembersStatus, RuntimeScalingPolicyItem,
                RuntimeScalingPolicyResponse, RuntimeScalingPolicySaveResponse,
                RuntimeScalingReconcileResponse, RuntimeScalingSocketPayload,
                RuntimeScalingStatusResponse, RuntimeSettingsResponse, RuntimeSnapshot,
                RuntimeUserApprovalResponse,
            },
        },
        errors::ApplicationError,
        ports::outbound::{
            LlmGenerationInput, LlmPort, ResetMode, RuntimeExecutionSettings, RuntimePaths,
            RuntimeRepository, RuntimeUserAgent, RuntimeUserLayout, RuntimeUserSettings,
        },
    },
    domain::runtime::{
        entities::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
        services::{
            ROLE_PROMPT_VERSION, STAGES, default_stage_message, role_prompt, stage_level,
            stage_prompt, transition_task_status,
        },
    },
};

#[derive(Debug, Clone)]
struct ApprovalRuleDef {
    from_stage: String,
    to_stage: String,
    required_org_levels: Vec<String>,
    requires_user_approval: bool,
}

#[derive(Debug, Clone)]
pub struct WsPushEvent {
    pub workdir: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub loop_interval_ms: u64,
    pub events_tail_limit: usize,
    pub metrics_max_entries: usize,
    pub rag_engine_root: Option<PathBuf>,
    pub rag_reindex_on_init: bool,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            loop_interval_ms: std::env::var("AGENT_COMPANY_LOOP_INTERVAL_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(1500),
            events_tail_limit: 30,
            metrics_max_entries: std::env::var("AGENT_COMPANY_METRICS_MAX_ENTRIES")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(20_000)
                .max(5_000)
                .max(140),
            rag_engine_root: None,
            rag_reindex_on_init: false,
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
    active_runtimes: HashMap<String, ActiveRuntime>,
    last_active_workdir: Option<String>,
    active_commands: HashMap<String, ActiveCommand>,
}

#[derive(Debug, Clone)]
enum CommandExecutionOutcome {
    Succeeded,
    Failed(String),
}

impl CommandExecutionOutcome {
    fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }

    fn is_success(&self) -> bool {
        matches!(self, Self::Succeeded)
    }

    fn message(&self) -> Option<&str> {
        match self {
            Self::Succeeded => None,
            Self::Failed(message) => Some(message.as_str()),
        }
    }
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
const OPERATING_MODE_GOVERNED: &str = "governed";
const OPERATING_MODE_SILICON_VALLEY: &str = "silicon-valley";
const OPERATING_MODES: [&str; 2] = [OPERATING_MODE_GOVERNED, OPERATING_MODE_SILICON_VALLEY];
const RISK_LEVEL_LOW: &str = "low";
const RISK_LEVEL_HIGH: &str = "high";
const RISK_LEVEL_UNKNOWN: &str = "unknown";
const CHANNEL_PLAN: &str = "plan";
const CHANNEL_WORK: &str = "work";
const CHANNEL_REVIEW: &str = "review";
const CHANNEL_RISK: &str = "risk";
const TRANSITION_COMPOUND_TO_CYCLE_END: &str = "COMPOUND->CYCLE_END";
const TRANSITION_PLAN_TO_WORK: &str = "PLAN->WORK";
const TRANSITION_WORK_TO_REVIEW: &str = "WORK->REVIEW";
const TRANSITION_REVIEW_TO_ADDITIONAL_WORK: &str = "REVIEW->ADDITIONAL_WORK";
const TRANSITION_ADDITIONAL_WORK_TO_REVIEW: &str = "ADDITIONAL_WORK->REVIEW";
const TRANSITION_REVIEW_TO_COMPOUND: &str = "REVIEW->COMPOUND";
const APPROVAL_MATRIX_KEYS: [&str; 6] = [
    TRANSITION_PLAN_TO_WORK,
    TRANSITION_WORK_TO_REVIEW,
    TRANSITION_REVIEW_TO_ADDITIONAL_WORK,
    TRANSITION_ADDITIONAL_WORK_TO_REVIEW,
    TRANSITION_REVIEW_TO_COMPOUND,
    TRANSITION_COMPOUND_TO_CYCLE_END,
];
const COMMAND_LEVELS_PLAN: [&str; 2] = ["chief", "lead"];
const COMMAND_LEVELS_WORK: [&str; 2] = ["lead", "member"];
const COMMAND_LEVELS_REVIEW_GOVERNED: [&str; 2] = ["chief", "lead"];
const COMMAND_LEVELS_REVIEW_SILICON_VALLEY: [&str; 3] = ["chief", "lead", "member"];
const COMMAND_LEVELS_COMPOUND: [&str; 2] = ["chief", "lead"];
const DIRECTIVE_STATUS_SUBMITTED: &str = "submitted";
const DIRECTIVE_STATUS_ROUTED: &str = "routed";
const CAPACITY_CONTROLLER_EVALUATE: &str = "evaluate";
const CAPACITY_CONTROLLER_DRAIN: &str = "drain";
const CAPACITY_CONTROLLER_APPLY: &str = "apply";
const ROLE_TYPE_LEAD: &str = "lead";
const ROLE_TYPE_MEMBER: &str = "member";
const ACTION_UP: &str = "up";
const ACTION_DOWN: &str = "down";
const ACTION_ACTIVATE: &str = "activate";
const ACTION_DEACTIVATE: &str = "deactivate";
const RAG_CONTEXT_MAX_CHARS: usize = 2_400;
const LLM_GUIDELINE_MAX_CHARS: usize = 12_000;
const HISTORY_OUTPUT_EXCERPT_MAX_CHARS: usize = 12_000;
const AGENT_DOCS_DOMAIN: &str = "agents";
const AGENT_DOCS_SUBDOMAIN_PERSONAS: &str = "personas";
const AGENT_DOCS_SUBDOMAIN_ROLES: &str = "roles";
const AGENT_DOCS_MANIFEST_STATS_MARKER: &str =
    "\n# ──────────────────────────────────────────────────────\n# 통계 요약";

fn resolve_user_home_dir() -> Option<PathBuf> {
    if let Some(home) = env::var_os("HOME")
        && !home.is_empty()
    {
        return Some(PathBuf::from(home));
    }

    if let Some(user_profile) = env::var_os("USERPROFILE")
        && !user_profile.is_empty()
    {
        return Some(PathBuf::from(user_profile));
    }

    if let (Some(home_drive), Some(home_path)) = (env::var_os("HOMEDRIVE"), env::var_os("HOMEPATH"))
        && !home_drive.is_empty()
        && !home_path.is_empty()
    {
        let mut path = PathBuf::from(home_drive);
        path.push(home_path);
        return Some(path);
    }

    None
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        path.metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }

    #[cfg(not(unix))]
    {
        true
    }
}

fn find_binary_in_path(binary: &str) -> Option<PathBuf> {
    let path_value = env::var_os("PATH")?;

    for dir in env::split_paths(&path_value) {
        if cfg!(windows) {
            for suffix in windows_executable_suffixes() {
                let candidate = if suffix.is_empty() {
                    dir.join(binary)
                } else {
                    dir.join(format!("{}{}", binary, suffix))
                };

                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
            continue;
        }

        let candidate = dir.join(binary);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }

    None
}

fn resolve_uv_binary_runtime() -> Option<PathBuf> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Ok(raw) = env::var("AGENT_COMPANY_UV_BIN") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = PathBuf::from(trimmed);
            let resolved = if parsed.is_absolute() {
                parsed
            } else {
                cwd.join(parsed)
            };

            if is_executable_file(&resolved) {
                return Some(resolved);
            }
        }
    }

    let mut candidates = vec![
        PathBuf::from("/usr/local/bin/uv"),
        PathBuf::from("/opt/homebrew/bin/uv"),
    ];
    if let Some(home_dir) = resolve_user_home_dir() {
        candidates.push(home_dir.join(".local/bin/uv"));
        candidates.push(home_dir.join(".cargo/bin/uv"));
    }

    for candidate in candidates {
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }

    find_binary_in_path("uv")
}

fn is_valid_rag_engine_root(path: &Path) -> bool {
    path.join("cli.py").exists() && path.join("pyproject.toml").exists()
}

fn discover_latest_versioned_rag_engine_root(base: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(base).ok()?;
    let mut latest: Option<(SystemTime, PathBuf)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() || !is_valid_rag_engine_root(&path) {
            continue;
        }

        let modified = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .unwrap_or(UNIX_EPOCH);

        match latest.as_ref() {
            None => latest = Some((modified, path)),
            Some((current_modified, current_path))
                if modified > *current_modified
                    || (modified == *current_modified && path > *current_path) =>
            {
                latest = Some((modified, path));
            }
            _ => {}
        }
    }

    latest.map(|(_, path)| path)
}

fn discover_rag_engine_root_runtime() -> Option<PathBuf> {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Ok(raw) = env::var("AGENT_COMPANY_RAG_ENGINE_ROOT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed = PathBuf::from(trimmed);
            let resolved = if parsed.is_absolute() {
                parsed
            } else {
                cwd.join(parsed)
            };
            if is_valid_rag_engine_root(&resolved) {
                return Some(resolved);
            }
        }
    }

    let mut candidates = vec![cwd.join("rag-engine"), cwd.join("../rag-engine")];

    if let Ok(current_exe) = env::current_exe()
        && let Some(exe_dir) = current_exe.parent()
    {
        candidates.push(exe_dir.join("rag-engine"));
        candidates.push(exe_dir.join("../rag-engine"));
        candidates.push(exe_dir.join("../../rag-engine"));
        candidates.push(exe_dir.join("../../../rag-engine"));
    }

    if let Some(home_dir) = resolve_user_home_dir() {
        let home_rag_root = home_dir.join(".agentCompany").join("rag-engine");
        candidates.push(home_rag_root.clone());
        candidates.push(home_rag_root.join("current"));
        if let Some(versioned) = discover_latest_versioned_rag_engine_root(&home_rag_root) {
            candidates.push(versioned);
        }
    }

    candidates
        .into_iter()
        .find(|path| is_valid_rag_engine_root(path))
}

fn should_emit_rag_progress_line(line: &str) -> bool {
    let normalized = line.trim().to_lowercase();
    if normalized.is_empty() {
        return false;
    }

    [
        "rag",
        "reindex",
        "ingest",
        "index",
        "install",
        "download",
        "resolve",
        "build",
        "huggingface",
        "sentence-transformers",
        "bge-m3",
        "chromadb",
        "설치",
        "다운로드",
        "인덱",
        "완료",
        "실패",
        "error",
        "failed",
    ]
    .iter()
    .any(|keyword| normalized.contains(keyword))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DirectiveRecord {
    directive_id: String,
    workdir: String,
    issued_by: String,
    instruction: String,
    priority: String,
    operating_mode: String,
    risk_level: String,
    status: String,
    target_chiefs: Vec<String>,
    due_by: String,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CapacityControllerStateFile {
    phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_evaluated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_applied_at: Option<String>,
    #[serde(default)]
    draining_members: Vec<DrainingMemberState>,
}

impl Default for CapacityControllerStateFile {
    fn default() -> Self {
        Self {
            phase: CAPACITY_CONTROLLER_EVALUATE.to_string(),
            last_evaluated_at: None,
            last_applied_at: None,
            draining_members: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DrainingMemberState {
    agent_id: String,
    chief_group_id: String,
    requested_at: String,
}

#[derive(Debug, Clone)]
struct CapacityGroupStats {
    queue_depth: usize,
    in_progress_work_orders: usize,
    risk_high_count: usize,
    weighted_backlog: usize,
    lead_active: bool,
    member_active: usize,
    member_draining: usize,
    chief_agent_id: Option<String>,
    lead_agent_ids: Vec<String>,
    member_agent_ids: Vec<String>,
}

#[derive(Debug, Clone)]
struct PlannedScalingDecision {
    role_type: String,
    action: String,
    delta: usize,
    reason: String,
}

#[derive(Debug, Clone)]
pub struct CreateAgentInput {
    pub workdir: String,
    pub agent_type: String,
    pub display_name: String,
    pub persona_summary: String,
    pub org_level: String,
    pub role_name: String,
    pub primary_goal: String,
    pub reports_to: Option<String>,
    // AGENTS.md Section 4 — persona minimum fields
    pub tone: Option<String>,
    pub strengths: Vec<String>,
    pub limitations: Vec<String>,
    pub primary_kpis: Vec<String>,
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
    pub reports_to: Option<Option<String>>,
    // AGENTS.md Section 4 — persona minimum fields (all optional for partial update)
    pub tone: Option<String>,
    pub strengths: Option<Vec<String>>,
    pub limitations: Option<Vec<String>>,
    pub primary_kpis: Option<Vec<String>>,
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
            execution: to_runtime_execution_settings_response(&normalized.execution),
        })
    }

    pub async fn save_settings(
        &self,
        workdir: Option<String>,
        workdirs: Vec<String>,
        execution: Option<RuntimeExecutionSettingsRequest>,
    ) -> Result<RuntimeSettingsResponse, ApplicationError> {
        let settings_path = self.repository.user_settings_path()?;
        let current = normalize_runtime_user_settings(self.repository.read_user_settings().await?);
        let merged_execution = merge_runtime_execution_settings(current.execution, execution);
        let normalized = normalize_runtime_user_settings(RuntimeUserSettings {
            workdir,
            workdirs,
            execution: merged_execution,
        });
        self.repository.write_user_settings(&normalized).await?;
        self.reconcile_always_on_runtimes(&normalized.workdirs)
            .await;

        Ok(RuntimeSettingsResponse {
            workdir: normalized.workdir,
            workdirs: normalized.workdirs,
            settings_path: settings_path.to_string_lossy().to_string(),
            execution: to_runtime_execution_settings_response(&normalized.execution),
        })
    }

    pub async fn start_configured_runtimes(&self) {
        let loaded = match self.repository.read_user_settings().await {
            Ok(value) => value,
            Err(err) => {
                warn!("always-on runtime bootstrap skipped: {}", err);
                return;
            }
        };

        let normalized = normalize_runtime_user_settings(loaded);
        self.reconcile_always_on_runtimes(&normalized.workdirs)
            .await;
    }

    pub async fn operating_mode(
        &self,
        workdir: String,
    ) -> Result<RuntimeOperatingModeResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let key = normalized.to_string_lossy().to_string();
        let mode = read_operating_mode_from_config(&paths).await?;

        Ok(RuntimeOperatingModeResponse {
            workdir: key,
            operating_mode: mode,
            available_modes: OPERATING_MODES
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            initialized: paths.config_path.exists(),
            config_path: paths.config_path.to_string_lossy().to_string(),
        })
    }

    pub async fn save_operating_mode(
        &self,
        workdir: String,
        operating_mode: String,
    ) -> Result<RuntimeOperatingModeResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let key = normalized.to_string_lossy().to_string();
        let normalized_mode = normalize_operating_mode(&operating_mode)?;

        if !paths.config_path.exists() {
            return Err(ApplicationError::Validation(
                "워크스페이스가 초기화되지 않았습니다. 먼저 Runtime 초기화를 실행해 주세요."
                    .to_string(),
            ));
        }

        let current_mode = read_operating_mode_from_config(&paths).await?;
        if current_mode == normalized_mode {
            return Ok(RuntimeOperatingModeResponse {
                workdir: key,
                operating_mode: current_mode,
                available_modes: OPERATING_MODES
                    .iter()
                    .map(|value| (*value).to_string())
                    .collect(),
                initialized: true,
                config_path: paths.config_path.to_string_lossy().to_string(),
            });
        }
        ensure_mode_change_cycle_boundary(self.repository.as_ref(), &paths).await?;

        let raw = fs::read_to_string(&paths.config_path).await?;
        let mut config = serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| json!({}));
        if !config.is_object() {
            config = json!({});
        }

        if let Some(object) = config.as_object_mut() {
            object.insert(
                "operatingMode".to_string(),
                Value::String(normalized_mode.clone()),
            );
            object.insert(
                "updatedAt".to_string(),
                Value::String(Utc::now().to_rfc3339()),
            );
        }

        let encoded = serde_json::to_string_pretty(&config)?;
        fs::write(&paths.config_path, format!("{encoded}\n")).await?;

        if let Err(err) = append_metrics_event(
            &paths,
            json!({
                "eventType": "mode.changed",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": key.clone(),
                "operatingMode": normalized_mode.clone(),
            }),
            self.config.metrics_max_entries,
        )
        .await
        {
            error!("failed to append mode.changed metric event: {}", err);
        }

        Ok(RuntimeOperatingModeResponse {
            workdir: key,
            operating_mode: normalized_mode,
            available_modes: OPERATING_MODES
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            initialized: true,
            config_path: paths.config_path.to_string_lossy().to_string(),
        })
    }

    pub async fn metrics_events(
        &self,
        workdir: String,
        limit: usize,
    ) -> Result<RuntimeMetricsResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let source_path = paths.company_dir.join("logs").join("metrics.ndjson");

        if !source_path.exists() {
            return Ok(RuntimeMetricsResponse {
                workdir: normalized.to_string_lossy().to_string(),
                count: 0,
                source_path: source_path.to_string_lossy().to_string(),
                events: vec![],
            });
        }

        let raw = fs::read_to_string(&source_path).await?;
        let mut events = Vec::<Value>::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
                events.push(value);
            }
        }

        let safe_limit = if limit == 0 { 200 } else { limit.min(2_000) };
        let start = events.len().saturating_sub(safe_limit);
        let selected = events[start..].to_vec();

        Ok(RuntimeMetricsResponse {
            workdir: normalized.to_string_lossy().to_string(),
            count: selected.len(),
            source_path: source_path.to_string_lossy().to_string(),
            events: selected,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn receive_agent_message(
        &self,
        workdir: String,
        work_id: String,
        from_agent: String,
        to_agent: String,
        channel: String,
        operating_mode: String,
        risk_level: String,
        summary: String,
        required_action: String,
        required_approver: String,
        due_by: String,
    ) -> Result<RuntimeAgentMessageResponse, ApplicationError> {
        let normalized_workdir = normalize_workdir(&workdir)?;
        let key = normalized_workdir.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized_workdir.clone());

        let runtime_mode = read_operating_mode_from_config(&paths).await?;
        let normalized_operating_mode = normalize_operating_mode(&operating_mode)?;
        if runtime_mode != normalized_operating_mode {
            return Err(ApplicationError::Validation(format!(
                "operatingMode 불일치: runtime={}, message={}",
                runtime_mode, normalized_operating_mode
            )));
        }

        let normalized_work_id = normalize_agent_field(&work_id, "workId")?;
        let normalized_from_agent = normalize_agent_field(&from_agent, "fromAgent")?;
        let normalized_to_agent = normalize_agent_field(&to_agent, "toAgent")?;
        let normalized_channel = normalize_message_channel(&channel)?;
        let normalized_risk_level = normalize_required_risk_level(&risk_level)?;
        let normalized_summary = normalize_agent_field(&summary, "summary")?;
        let normalized_required_action = normalize_agent_field(&required_action, "requiredAction")?;
        let normalized_required_approver =
            normalize_agent_field(&required_approver, "requiredApprover")?;
        let normalized_due_by = normalize_due_by(&due_by)?;
        let settings = self.repository.read_user_agents().await?;
        let workdir_agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        if workdir_agents.is_empty() {
            return Err(ApplicationError::Validation(
                "현재 workdir에 등록된 에이전트가 없습니다. 에이전트 등록 후 메시지를 전송해 주세요."
                    .to_string(),
            ));
        }
        let from_agent_entity = resolve_runtime_agent(&workdir_agents, &normalized_from_agent)?
            .ok_or_else(|| {
                ApplicationError::Validation(format!(
                    "fromAgent가 현재 workdir 에이전트 목록에 없습니다: {}",
                    normalized_from_agent
                ))
            })?;
        let to_agent_entity = resolve_runtime_agent(&workdir_agents, &normalized_to_agent)?
            .ok_or_else(|| {
                ApplicationError::Validation(format!(
                    "toAgent가 현재 workdir 에이전트 목록에 없습니다: {}",
                    normalized_to_agent
                ))
            })?;
        if from_agent_entity.id == to_agent_entity.id {
            return Err(ApplicationError::Validation(
                "fromAgent와 toAgent는 서로 달라야 합니다.".to_string(),
            ));
        }

        if normalized_risk_level == RISK_LEVEL_HIGH
            && !normalized_required_approver
                .to_lowercase()
                .contains("chief")
        {
            return Err(ApplicationError::Validation(
                "riskLevel=high에서는 requiredApprover를 chief 이상으로 지정해야 합니다."
                    .to_string(),
            ));
        }

        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let timestamp = Utc::now().to_rfc3339();

        let stage = match normalized_channel.as_str() {
            CHANNEL_PLAN => "PLAN",
            CHANNEL_WORK => "WORK",
            CHANNEL_REVIEW => "REVIEW",
            CHANNEL_RISK => "REVIEW",
            _ => "PLAN",
        };
        let level =
            if normalized_channel == CHANNEL_RISK || normalized_risk_level == RISK_LEVEL_HIGH {
                "warning"
            } else {
                "info"
            };

        let runtime_event = RuntimeEvent {
            timestamp: timestamp.clone(),
            level: level.to_string(),
            stage: stage.to_string(),
            agent: from_agent_entity.id.clone(),
            workdir: key.clone(),
            work_id: normalized_work_id.clone(),
            operating_mode: runtime_mode.clone(),
            risk_level: normalized_risk_level.clone(),
            policy_hash: policy_hash.clone(),
            title: None,
            message: format!(
                "to={} channel={} summary={} required-action={}",
                to_agent_entity.id,
                normalized_channel,
                normalized_summary,
                normalized_required_action
            ),
            source: Some("agent-message".to_string()),
        };
        self.repository.append_event(&paths, &runtime_event).await?;

        append_metrics_event(
            &paths,
            json!({
                "eventType": "agent.message.received",
                "timestamp": timestamp,
                "requestId": request_id,
                "workdir": key,
                "workId": normalized_work_id,
                "fromAgent": from_agent_entity.id,
                "toAgent": to_agent_entity.id,
                "fromAgentInput": normalized_from_agent,
                "toAgentInput": normalized_to_agent,
                "channel": normalized_channel,
                "operatingMode": runtime_mode,
                "riskLevel": normalized_risk_level,
                "policyHash": policy_hash,
                "summary": normalized_summary,
                "requiredAction": normalized_required_action,
                "requiredApprover": normalized_required_approver,
                "dueBy": normalized_due_by,
            }),
            self.config.metrics_max_entries,
        )
        .await?;

        Ok(RuntimeAgentMessageResponse {
            ok: true,
            request_id,
            message: "에이전트 메시지를 수신하고 스키마 검증/기록했습니다.".to_string(),
        })
    }

    pub async fn agent_guidelines(
        &self,
        workdir: String,
    ) -> Result<RuntimeAgentGuidelinesResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let docs_root = paths.company_dir.join("knowledge-base");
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
        let paths = self.repository.resolve_paths(normalized.clone());
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let rules = load_approval_rules(&paths, &operating_mode).await?;
        let settings = self.repository.read_user_agents().await?;
        let agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        let response_rules = build_approval_rules(&rules);
        let reports_to_map = build_effective_reports_to_map(&agents);
        let org_level_by_id: HashMap<String, String> = agents
            .iter()
            .map(|agent| (agent.id.clone(), agent.org_level.clone()))
            .collect();

        let mut nodes: Vec<RuntimeOrgChartNodeItem> = agents
            .into_iter()
            .map(|agent| {
                let reports_to = reports_to_map
                    .get(&agent.id)
                    .and_then(|value| value.clone());
                let group_id = resolve_group_root_id(&agent.id, &reports_to_map);
                let team_id = resolve_team_lead_id(&agent.id, &reports_to_map, &org_level_by_id);

                let approvable_transitions = rules
                    .iter()
                    .filter(|rule| rule.required_org_levels.contains(&agent.org_level))
                    .map(|rule| build_transition_key(&rule.from_stage, &rule.to_stage))
                    .collect();

                RuntimeOrgChartNodeItem {
                    agent_id: agent.id,
                    display_name: agent.display_name,
                    agent_type: agent.r#type,
                    org_level: agent.org_level,
                    role_name: agent.role_name,
                    primary_goal: agent.primary_goal,
                    group_id,
                    team_id,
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
        let groups = build_org_chart_groups(&nodes);

        Ok(RuntimeOrgChartResponse {
            workdir: key,
            generated_at: Utc::now().to_rfc3339(),
            operating_mode,
            org_levels: ORG_LEVELS
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            nodes,
            groups,
            approval_rules: response_rules,
        })
    }

    pub async fn validate_approval(
        &self,
        workdir: String,
        work_id: String,
        from_stage: String,
        to_stage: String,
        approver_agent_id: String,
        risk_level: Option<String>,
    ) -> Result<RuntimeApprovalValidateResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let rules = load_approval_rules(&paths, &operating_mode).await?;
        let normalized_risk_level = normalize_risk_level(risk_level)?;
        let normalized_work_id = normalize_agent_field(&work_id, "workId")?;
        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let normalized_from = normalize_stage_name(&from_stage)?;
        let normalized_to = normalize_stage_name(&to_stage)?;
        let normalized_approver_id = normalize_agent_field(&approver_agent_id, "approverAgentId")?;

        let Some(rule) = find_approval_rule(&rules, &normalized_from, &normalized_to) else {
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
            .and_then(|agents| {
                agents
                    .iter()
                    .find(|agent| agent.id == normalized_approver_id)
            })
            .cloned()
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "승인 에이전트를 찾을 수 없습니다: {}",
                    normalized_approver_id
                ))
            })?;

        let required_levels: Vec<String> = rule
            .required_org_levels
            .iter()
            .map(|value| value.to_string())
            .collect();

        let approver_payload = RuntimeApprovalValidateApprover {
            agent_id: approver.id.clone(),
            display_name: approver.display_name.clone(),
            org_level: approver.org_level.clone(),
            role_name: approver.role_name.clone(),
        };

        if !required_levels.contains(&approver.org_level) {
            let response = RuntimeApprovalValidateResponse {
                ok: true,
                allowed: false,
                transition_key: transition_key.clone(),
                operating_mode: operating_mode.clone(),
                required_org_levels: required_levels.clone(),
                requires_user_approval: rule.requires_user_approval,
                approver: Some(approver_payload.clone()),
                reason: format!(
                    "전결 권한 불충분: 승인자 레벨={}, 필요 레벨={}",
                    approver.org_level,
                    required_levels.join("|")
                ),
            };

            if let Err(err) = append_metrics_event(
                &paths,
                json!({
                    "eventType": "approval.validated",
                    "timestamp": Utc::now().to_rfc3339(),
                    "workdir": key,
                    "workId": normalized_work_id,
                    "operatingMode": operating_mode,
                    "riskLevel": normalized_risk_level,
                    "policyHash": policy_hash,
                    "transitionKey": transition_key,
                    "fromStage": normalized_from,
                    "toStage": normalized_to,
                    "requiredOrgLevels": required_levels,
                    "requiresUserApproval": rule.requires_user_approval,
                    "allowed": false,
                    "approver": {
                        "agentId": approver_payload.agent_id,
                        "displayName": approver_payload.display_name,
                        "orgLevel": approver_payload.org_level,
                        "roleName": approver_payload.role_name,
                    },
                    "reason": response.reason,
                }),
                self.config.metrics_max_entries,
            )
            .await
            {
                error!("failed to append approval.validated metric event: {}", err);
            }

            return Ok(response);
        }

        let reason = if rule.requires_user_approval {
            "전결은 통과했지만 최종 사용자 승인도 필요합니다.".to_string()
        } else {
            format!(
                "전결 통과: {}({}) 승인 가능",
                approver.display_name, approver.role_name
            )
        };

        let response = RuntimeApprovalValidateResponse {
            ok: true,
            allowed: true,
            transition_key: transition_key.clone(),
            operating_mode: operating_mode.clone(),
            required_org_levels: required_levels.clone(),
            requires_user_approval: rule.requires_user_approval,
            approver: Some(approver_payload.clone()),
            reason,
        };

        if let Err(err) = append_metrics_event(
            &paths,
            json!({
                "eventType": "approval.validated",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": key,
                "workId": normalized_work_id,
                "operatingMode": operating_mode,
                "riskLevel": normalized_risk_level,
                "policyHash": policy_hash,
                "transitionKey": transition_key,
                "fromStage": normalized_from,
                "toStage": normalized_to,
                "requiredOrgLevels": required_levels,
                "requiresUserApproval": rule.requires_user_approval,
                "allowed": true,
                "approver": {
                    "agentId": approver_payload.agent_id,
                    "displayName": approver_payload.display_name,
                    "orgLevel": approver_payload.org_level,
                    "roleName": approver_payload.role_name,
                },
                "reason": response.reason,
            }),
            self.config.metrics_max_entries,
        )
        .await
        {
            error!("failed to append approval.validated metric event: {}", err);
        }

        Ok(response)
    }

    pub async fn record_user_approval(
        &self,
        workdir: String,
        work_id: String,
        transition_key: String,
        approved: bool,
        actor: String,
        note: Option<String>,
    ) -> Result<RuntimeUserApprovalResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let normalized_work_id = normalize_agent_field(&work_id, "workId")?;
        let normalized_transition_key = normalize_transition_key(&transition_key)?;
        let normalized_actor = normalize_agent_field(&actor, "actor")?;
        if normalized_transition_key != TRANSITION_COMPOUND_TO_CYCLE_END {
            return Err(ApplicationError::Validation(format!(
                "사용자 최종 승인은 {} 전환에만 허용됩니다.",
                TRANSITION_COMPOUND_TO_CYCLE_END
            )));
        }

        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let normalized_note = normalize_optional_note(note)?;
        let timestamp = Utc::now().to_rfc3339();
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let status = if approved { "approved" } else { "rejected" };
        let note_suffix = normalized_note
            .as_ref()
            .map(|value| format!(" note={value}"))
            .unwrap_or_default();

        let runtime_event = RuntimeEvent {
            timestamp: timestamp.clone(),
            level: if approved {
                "info".to_string()
            } else {
                "warning".to_string()
            },
            stage: "APPROVAL".to_string(),
            agent: normalized_actor.clone(),
            workdir: key.clone(),
            work_id: normalized_work_id.clone(),
            operating_mode: operating_mode.clone(),
            risk_level: RISK_LEVEL_HIGH.to_string(),
            policy_hash: policy_hash.clone(),
            title: None,
            message: format!(
                "user {} transition {}.{}",
                status, normalized_transition_key, note_suffix
            ),
            source: Some("user-approval".to_string()),
        };
        self.repository.append_event(&paths, &runtime_event).await?;

        append_metrics_event(
            &paths,
            json!({
                "eventType": "approval.user-confirmed",
                "timestamp": timestamp,
                "requestId": request_id,
                "workdir": key,
                "workId": normalized_work_id,
                "operatingMode": operating_mode,
                "riskLevel": RISK_LEVEL_HIGH,
                "policyHash": policy_hash,
                "transitionKey": normalized_transition_key,
                "approved": approved,
                "actor": normalized_actor,
                "note": normalized_note,
            }),
            self.config.metrics_max_entries,
        )
        .await?;

        Ok(RuntimeUserApprovalResponse {
            ok: true,
            request_id,
            transition_key: TRANSITION_COMPOUND_TO_CYCLE_END.to_string(),
            message: if approved {
                "사용자 최종 승인을 기록했습니다.".to_string()
            } else {
                "사용자 최종 거절을 기록했습니다.".to_string()
            },
        })
    }

    pub async fn list_agents(
        &self,
        workdir: String,
    ) -> Result<Vec<RuntimeUserAgent>, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let settings = self.repository.read_user_agents().await?;
        let mut agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        let reports_to_map = build_effective_reports_to_map(&agents);
        for agent in &mut agents {
            agent.reports_to = reports_to_map
                .get(&agent.id)
                .and_then(|value| value.clone());
        }

        Ok(agents)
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
            reports_to,
            tone,
            strengths,
            limitations,
            primary_kpis,
        } = input;
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_org_level = normalize_org_level(&org_level)?;
        let normalized_reports_to = normalize_optional_agent_reference(reports_to, "reportsTo")?;

        let mut agent = RuntimeUserAgent {
            id: uuid::Uuid::new_v4().to_string(),
            r#type: normalize_agent_type(&agent_type)?,
            display_name: normalize_agent_field(&display_name, "displayName")?,
            persona_summary: normalize_agent_field(&persona_summary, "personaSummary")?,
            org_level: normalized_org_level,
            role_name: normalize_agent_field(&role_name, "roleName")?,
            primary_goal: normalize_agent_field(&primary_goal, "primaryGoal")?,
            reports_to: normalized_reports_to,
            created_at: Utc::now().to_rfc3339(),
            tone: normalize_optional_string(tone),
            strengths,
            limitations,
            primary_kpis,
        };

        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(key.clone()).or_default();
        let mut next_bucket = bucket.clone();
        next_bucket.retain(|item| item.id != agent.id);
        if agent.org_level != "chief" && agent.reports_to.is_none() {
            agent.reports_to =
                default_parent_for_org_level(&next_bucket, &agent.id, &agent.org_level);
            if agent.reports_to.is_none() {
                let required_parent_level = if agent.org_level == "lead" {
                    "chief"
                } else {
                    "lead"
                };
                return Err(ApplicationError::Validation(format!(
                    "{} 생성에는 reportsTo가 필요합니다. {} 에이전트를 먼저 생성하거나 reportsTo를 지정해 주세요.",
                    agent.org_level, required_parent_level
                )));
            }
        }
        next_bucket.insert(0, agent.clone());
        validate_agent_topology(&next_bucket)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let docs_changed = sync_agent_knowledge_docs(&paths, &agent).await?;
        *bucket = next_bucket;
        self.repository.write_user_agents(&settings).await?;
        if docs_changed {
            self.trigger_rag_reindex_for_domain(normalized.clone(), Some("agents"));
        }
        self.broadcast_org_chart_message(&key).await;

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
            reports_to,
            tone,
            strengths,
            limitations,
            primary_kpis,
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
            let next_level = normalize_org_level(&value)?;
            if bucket[index].org_level == "chief" && next_level != "chief" {
                let chief_count = bucket
                    .iter()
                    .filter(|agent| agent.org_level == "chief")
                    .count();
                if chief_count <= 1 {
                    return Err(ApplicationError::Validation(
                        "최소 1명의 chief는 고정 운영되어야 하므로 orgLevel을 변경할 수 없습니다."
                            .to_string(),
                    ));
                }
            }
            bucket[index].org_level = next_level;
        }
        if let Some(value) = role_name {
            bucket[index].role_name = normalize_agent_field(&value, "roleName")?;
        }
        if let Some(value) = primary_goal {
            bucket[index].primary_goal = normalize_agent_field(&value, "primaryGoal")?;
        }
        if let Some(value) = reports_to {
            bucket[index].reports_to = normalize_optional_agent_reference(value, "reportsTo")?;
        }
        if let Some(value) = tone {
            bucket[index].tone = normalize_optional_string(Some(value));
        }
        if let Some(value) = strengths {
            bucket[index].strengths = value;
        }
        if let Some(value) = limitations {
            bucket[index].limitations = value;
        }
        if let Some(value) = primary_kpis {
            bucket[index].primary_kpis = value;
        }
        if bucket[index].org_level == "chief" {
            bucket[index].reports_to = None;
        } else if bucket[index].reports_to.is_none() {
            let fallback_parent = {
                let target = &bucket[index];
                default_parent_for_org_level(bucket, &target.id, &target.org_level)
            };
            if let Some(parent_id) = fallback_parent {
                bucket[index].reports_to = Some(parent_id);
            } else {
                let required_parent_level = if bucket[index].org_level == "lead" {
                    "chief"
                } else {
                    "lead"
                };
                return Err(ApplicationError::Validation(format!(
                    "{}(orgLevel={}) 업데이트에는 reportsTo가 필요합니다. {} 에이전트를 먼저 생성하거나 reportsTo를 지정해 주세요.",
                    bucket[index].display_name, bucket[index].org_level, required_parent_level
                )));
            }
        }

        validate_agent_topology(bucket)?;

        let updated = bucket[index].clone();
        let paths = self.repository.resolve_paths(normalized.clone());
        let docs_changed = sync_agent_knowledge_docs(&paths, &updated).await?;
        self.repository.write_user_agents(&settings).await?;
        if docs_changed {
            self.trigger_rag_reindex_for_domain(normalized.clone(), Some("agents"));
        }
        self.broadcast_org_chart_message(&key).await;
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

        let Some(index) = bucket.iter().position(|item| item.id == normalized_id) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };
        if bucket[index].org_level == "chief" {
            let chief_count = bucket
                .iter()
                .filter(|agent| agent.org_level == "chief")
                .count();
            if chief_count <= 1 {
                return Err(ApplicationError::Validation(
                    "최소 1명의 chief는 고정 운영되어야 하므로 삭제할 수 없습니다.".to_string(),
                ));
            }
        }
        let removed = bucket.remove(index);
        let parent_level_by_id: HashMap<String, String> = bucket
            .iter()
            .map(|agent| (agent.id.clone(), agent.org_level.clone()))
            .collect();
        let fallback_lead_parent = sorted_agent_refs(bucket)
            .into_iter()
            .find(|agent| agent.org_level == "lead")
            .map(|agent| agent.id.clone());
        let fallback_chief_parent = sorted_agent_refs(bucket)
            .into_iter()
            .find(|agent| agent.org_level == "chief")
            .map(|agent| agent.id.clone());

        for child in bucket.iter_mut() {
            let reports_to = child.reports_to.as_deref();
            if reports_to != Some(removed.id.as_str()) {
                continue;
            }

            let inherited_parent = removed.reports_to.as_ref().and_then(|parent_id| {
                let parent_level = parent_level_by_id.get(parent_id)?;
                can_report_to(child.org_level.as_str(), parent_level.as_str())
                    .then_some(parent_id.clone())
            });
            let fallback_parent = match child.org_level.as_str() {
                "lead" => fallback_chief_parent.clone().filter(|id| id != &child.id),
                "member" => fallback_lead_parent.clone().filter(|id| id != &child.id),
                _ => None,
            };
            child.reports_to = inherited_parent.or(fallback_parent);
        }

        validate_agent_topology(bucket)?;

        if bucket.is_empty() {
            settings.workdirs.remove(&key);
        }

        if let Some(layout) = settings.layouts.get_mut(&key) {
            layout.positions.remove(&normalized_id);
            layout.sizes.remove(&normalized_id);
        }

        self.repository.write_user_agents(&settings).await?;
        self.broadcast_org_chart_message(&key).await;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn submit_directive(
        &self,
        workdir: String,
        issued_by: String,
        instruction: String,
        priority: String,
        operating_mode: Option<String>,
        risk_level: String,
        target_chiefs: Vec<String>,
        due_by: Option<String>,
    ) -> Result<RuntimeDirectiveResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        if !self.repository.workspace_exists(&normalized).await {
            return Err(ApplicationError::Validation(
                "워크스페이스가 초기화되지 않았습니다. 먼저 Runtime 초기화를 실행해 주세요."
                    .to_string(),
            ));
        }

        let workdir_key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let normalized_instruction = normalize_agent_field(&instruction, "instruction")?;
        let normalized_priority = normalize_priority(&priority)?;
        let normalized_risk_level = normalize_risk_level(Some(risk_level))?;
        let normalized_issued_by = normalize_agent_field(&issued_by, "issuedBy")?;
        let operating_mode_from_runtime = read_operating_mode_from_config(&paths).await?;
        if let Some(requested_mode) = operating_mode {
            let normalized_mode = normalize_operating_mode(&requested_mode)?;
            if normalized_mode != operating_mode_from_runtime {
                return Err(ApplicationError::Validation(format!(
                    "operatingMode 불일치: runtime={}, directive={}",
                    operating_mode_from_runtime, normalized_mode
                )));
            }
        }

        let normalized_due_by = match due_by {
            Some(value) => normalize_due_by(&value)?,
            None => (Utc::now() + chrono::Duration::hours(24)).to_rfc3339(),
        };
        let settings = self.repository.read_user_agents().await?;
        let agents = settings
            .workdirs
            .get(workdir_key.as_str())
            .cloned()
            .unwrap_or_default();
        if agents.is_empty() {
            return Err(ApplicationError::Validation(
                "현재 workdir에 등록된 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요."
                    .to_string(),
            ));
        }

        let mut routed_chiefs = Vec::<RuntimeUserAgent>::new();
        if target_chiefs.is_empty() {
            routed_chiefs = sorted_agent_refs(&agents)
                .into_iter()
                .filter(|agent| agent.org_level == "chief")
                .cloned()
                .collect();
        } else {
            for target in target_chiefs {
                let chief = resolve_runtime_agent(&agents, &target)?
                    .ok_or_else(|| {
                        ApplicationError::NotFound(format!("chief를 찾을 수 없습니다: {}", target))
                    })?
                    .clone();
                if chief.org_level != "chief" {
                    return Err(ApplicationError::Forbidden(format!(
                        "directive 수신자는 chief만 허용됩니다: {}({})",
                        chief.display_name, chief.org_level
                    )));
                }
                if routed_chiefs.iter().any(|item| item.id == chief.id) {
                    continue;
                }
                routed_chiefs.push(chief);
            }
        }
        if routed_chiefs.is_empty() {
            return Err(ApplicationError::Validation(
                "directive를 라우팅할 chief가 없습니다. chief 에이전트를 먼저 등록해 주세요."
                    .to_string(),
            ));
        }

        let directive_id = format!("directive-{}", uuid::Uuid::new_v4());
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        let mut directives = read_directive_records_for_paths(&paths).await?;
        directives.insert(
            0,
            DirectiveRecord {
                directive_id: directive_id.clone(),
                workdir: workdir_key.clone(),
                issued_by: normalized_issued_by.clone(),
                instruction: normalized_instruction.clone(),
                priority: normalized_priority.clone(),
                operating_mode: operating_mode_from_runtime.clone(),
                risk_level: normalized_risk_level.clone(),
                status: DIRECTIVE_STATUS_SUBMITTED.to_string(),
                target_chiefs: routed_chiefs.iter().map(|item| item.id.clone()).collect(),
                due_by: normalized_due_by.clone(),
                created_at: now.clone(),
                updated_at: now.clone(),
            },
        );
        write_directive_records_for_paths(&paths, &directives).await?;

        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let runtime_settings =
            normalize_runtime_user_settings(self.repository.read_user_settings().await?);
        let directive_auto_approve = runtime_settings.execution.directive_auto_approve;
        let submitted_event = RuntimeEvent {
            timestamp: now.clone(),
            level: "info".to_string(),
            stage: "DIRECTIVE".to_string(),
            agent: normalized_issued_by.clone(),
            workdir: workdir_key.clone(),
            work_id: directive_id.clone(),
            operating_mode: operating_mode_from_runtime.clone(),
            risk_level: normalized_risk_level.clone(),
            policy_hash: policy_hash.clone(),
            title: Some(normalized_instruction.clone()),
            message: "CEO directive submitted".to_string(),
            source: Some("directive.submitted".to_string()),
        };
        self.repository
            .append_event(&paths, &submitted_event)
            .await?;
        append_metrics_event(
            &paths,
            json!({
                "eventType": "directive.submitted",
                "timestamp": now.clone(),
                "workdir": workdir_key.clone(),
                "directiveId": directive_id.clone(),
                "requestId": request_id.clone(),
                "actorType": "ceo-user",
                "actorId": normalized_issued_by.clone(),
                "instruction": normalized_instruction.clone(),
                "priority": normalized_priority.clone(),
                "operatingMode": operating_mode_from_runtime.clone(),
                "riskLevel": normalized_risk_level.clone(),
                "policyHash": policy_hash.clone(),
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        self.push_directive_message(
            &workdir_key,
            &directive_id,
            DIRECTIVE_STATUS_SUBMITTED,
            "directive.submitted",
            "CEO 지시를 등록했습니다.",
        );

        let mut tasks = self.repository.read_tasks(&paths).await?;
        let reports_to_map = build_effective_reports_to_map(&agents);
        for (index, chief) in routed_chiefs.iter().enumerate() {
            let timestamp_suffix = work_id_timestamp_suffix();
            let work_id = format!(
                "work-{}-{}-{}",
                directive_id.chars().skip(10).take(8).collect::<String>(),
                index + 1,
                timestamp_suffix
            );
            tasks.push(WorkTask {
                work_id: work_id.clone(),
                title: truncate_with_ellipsis(&normalized_instruction, 120),
                dod: vec![
                    "Chief brief가 작성/확정되었다.".to_string(),
                    "Lead/Member 실행 결과가 리뷰 완료되었다.".to_string(),
                    "CEO 대시보드에 완료 상태가 반영되었다.".to_string(),
                ],
                assignee: chief.id.clone(),
                status: "pending".to_string(),
                directive_id: Some(directive_id.clone()),
                risk_level: Some(normalized_risk_level.clone()),
                due_by: Some(normalized_due_by.clone()),
            });

            let chief_group_id = resolve_group_root_id(&chief.id, &reports_to_map);
            let routed_event = RuntimeEvent {
                timestamp: Utc::now().to_rfc3339(),
                level: "info".to_string(),
                stage: "DIRECTIVE".to_string(),
                agent: chief.id.clone(),
                workdir: workdir_key.clone(),
                work_id: work_id.clone(),
                operating_mode: operating_mode_from_runtime.clone(),
                risk_level: normalized_risk_level.clone(),
                policy_hash: policy_hash.clone(),
                title: Some(normalized_instruction.clone()),
                message: format!("directive routed to chief {}", chief.display_name),
                source: Some("directive.routed".to_string()),
            };
            self.repository.append_event(&paths, &routed_event).await?;
            append_metrics_event(
                &paths,
                json!({
                    "eventType": "directive.routed",
                    "timestamp": routed_event.timestamp,
                    "workdir": workdir_key.clone(),
                    "directiveId": directive_id.clone(),
                    "workId": work_id.clone(),
                    "requestId": request_id.clone(),
                    "actorType": "system",
                    "actorId": "orchestrator",
                    "targetChief": chief.id.clone(),
                    "chiefGroupId": chief_group_id,
                    "operatingMode": operating_mode_from_runtime.clone(),
                    "riskLevel": normalized_risk_level.clone(),
                    "policyHash": policy_hash.clone(),
                }),
                self.config.metrics_max_entries,
            )
            .await?;
            if directive_auto_approve {
                append_auto_approval_events(
                    &paths,
                    &workdir_key,
                    &directive_id,
                    &work_id,
                    &operating_mode_from_runtime,
                    &normalized_risk_level,
                    &policy_hash,
                    &chief.id,
                    &normalized_issued_by,
                    self.config.metrics_max_entries,
                )
                .await?;
            }
        }
        write_tasks_with_merge(&self.repository, &paths, &tasks).await?;

        if let Some(item) = directives
            .iter_mut()
            .find(|item| item.directive_id == directive_id)
        {
            item.status = DIRECTIVE_STATUS_ROUTED.to_string();
            item.updated_at = Utc::now().to_rfc3339();
        }
        write_directive_records_for_paths(&paths, &directives).await?;
        self.push_directive_message(
            &workdir_key,
            &directive_id,
            DIRECTIVE_STATUS_ROUTED,
            "directive.routed",
            "Chief 라우팅 및 work-order 생성을 완료했습니다.",
        );

        let _ = self.start(workdir_key.clone()).await?;

        let mut reconciled_groups = HashSet::<String>::new();
        for chief in routed_chiefs {
            let chief_group_id = resolve_group_root_id(&chief.id, &reports_to_map);
            if !reconciled_groups.insert(chief_group_id.clone()) {
                continue;
            }
            let _ = self
                .reconcile_scaling(
                    workdir_key.clone(),
                    Some(chief_group_id),
                    Some("directive-submitted".to_string()),
                )
                .await;
        }

        Ok(RuntimeDirectiveResponse {
            ok: true,
            directive_id,
            status: DIRECTIVE_STATUS_ROUTED.to_string(),
            request_id,
            message: "CEO 지시를 등록하고 chief 라우팅을 시작했습니다.".to_string(),
        })
    }

    pub async fn scaling_policy(
        &self,
        workdir: String,
    ) -> Result<RuntimeScalingPolicyResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let policy = read_scaling_policy_for_paths(&paths, &operating_mode).await?;

        Ok(RuntimeScalingPolicyResponse {
            workdir: key,
            policy,
        })
    }

    pub async fn save_scaling_policy(
        &self,
        workdir: String,
        min_members: u32,
        max_members: u32,
        target_throughput_per_member: u32,
        evaluation_interval_sec: u64,
        cooldown_sec: u64,
    ) -> Result<RuntimeScalingPolicySaveResponse, ApplicationError> {
        if min_members < 1 {
            return Err(ApplicationError::Validation(
                "minMembers는 1 이상이어야 합니다.".to_string(),
            ));
        }
        if max_members < min_members {
            return Err(ApplicationError::Validation(
                "maxMembers는 minMembers 이상이어야 합니다.".to_string(),
            ));
        }
        if target_throughput_per_member < 1 {
            return Err(ApplicationError::Validation(
                "targetThroughputPerMember는 1 이상이어야 합니다.".to_string(),
            ));
        }
        if evaluation_interval_sec < 10 {
            return Err(ApplicationError::Validation(
                "evaluationIntervalSec는 10 이상이어야 합니다.".to_string(),
            ));
        }
        if cooldown_sec < 60 {
            return Err(ApplicationError::Validation(
                "cooldownSec는 60 이상이어야 합니다.".to_string(),
            ));
        }

        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let policy = RuntimeScalingPolicyItem {
            min_members,
            max_members,
            target_throughput_per_member,
            evaluation_interval_sec,
            cooldown_sec,
        };
        write_scaling_policy_for_paths(&paths, &policy).await?;

        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        append_scaling_log_event(
            &paths,
            json!({
                "eventType": "scaling.policy.saved",
                "timestamp": now.clone(),
                "workdir": key.clone(),
                "requestId": request_id.clone(),
                "policy": policy,
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        let status_workdir = key.clone();
        self.push_scaling_message(
            RuntimeScalingSocketPayload {
                workdir: key.clone(),
                chief_group_id: "all".to_string(),
                state: CAPACITY_CONTROLLER_EVALUATE.to_string(),
                event_type: "scaling.policy.saved".to_string(),
                reason: "policy-updated".to_string(),
                timestamp: now,
                decisions: vec![],
                status: RuntimeScalingStatusResponse {
                    workdir: status_workdir,
                    chief_group_id: "all".to_string(),
                    queue_depth: 0,
                    in_progress_work_orders: 0,
                    risk_high_count: 0,
                    lead: RuntimeScalingLeadStatus {
                        required: false,
                        active: false,
                    },
                    members: RuntimeScalingMembersStatus {
                        desired: 0,
                        active: 0,
                        draining: 0,
                    },
                    controller_state: CAPACITY_CONTROLLER_EVALUATE.to_string(),
                    last_evaluated_at: None,
                },
            },
            Some(&key),
        );

        Ok(RuntimeScalingPolicySaveResponse {
            ok: true,
            request_id,
            message: "역할 탄력 정책을 저장했습니다.".to_string(),
        })
    }

    pub async fn scaling_status(
        &self,
        workdir: String,
        chief_group_id: Option<String>,
    ) -> Result<RuntimeScalingStatusResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let policy = read_scaling_policy_for_paths(&paths, &operating_mode).await?;
        let controller_state = read_capacity_controller_state_for_paths(&paths).await?;
        let settings = self.repository.read_user_agents().await?;
        let agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        let tasks = self.repository.read_tasks(&paths).await?;
        let target_group = chief_group_id
            .and_then(|value| {
                let trimmed = value.trim().to_string();
                (!trimmed.is_empty()).then_some(trimmed)
            })
            .or_else(|| first_chief_group_id(&agents));

        let Some(target_group_id) = target_group else {
            return Err(ApplicationError::Validation(
                "chief 그룹을 찾을 수 없습니다. chief 에이전트를 먼저 생성해 주세요.".to_string(),
            ));
        };
        let stats_map =
            compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
        let status = build_scaling_status_response(
            &key,
            &target_group_id,
            stats_map.get(target_group_id.as_str()),
            &controller_state,
            &policy,
        );
        Ok(status)
    }

    pub async fn reconcile_scaling(
        &self,
        workdir: String,
        chief_group_id: Option<String>,
        reason: Option<String>,
    ) -> Result<RuntimeScalingReconcileResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let policy = read_scaling_policy_for_paths(&paths, &operating_mode).await?;
        let mut controller_state = read_capacity_controller_state_for_paths(&paths).await?;
        let reconcile_reason = reason
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "manual-reconcile".to_string());
        let settings = self.repository.read_user_agents().await?;
        let mut agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        if agents.is_empty() {
            return Err(ApplicationError::Validation(
                "스케일링 대상 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요.".to_string(),
            ));
        }
        let tasks = self.repository.read_tasks(&paths).await?;
        let stats_map =
            compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
        let target_group = chief_group_id
            .and_then(|value| {
                let trimmed = value.trim().to_string();
                (!trimmed.is_empty()).then_some(trimmed)
            })
            .or_else(|| first_chief_group_id(&agents));
        let Some(target_group_id) = target_group else {
            return Err(ApplicationError::Validation(
                "chief 그룹을 찾을 수 없습니다. chief 에이전트를 먼저 생성해 주세요.".to_string(),
            ));
        };

        let target_stats = stats_map
            .get(target_group_id.as_str())
            .cloned()
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "스케일링 그룹을 찾을 수 없습니다: {}",
                    target_group_id
                ))
            })?;
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let evaluate_at = Utc::now().to_rfc3339();
        controller_state.phase = CAPACITY_CONTROLLER_EVALUATE.to_string();
        controller_state.last_evaluated_at = Some(evaluate_at.clone());

        let mut planned = build_reconcile_decisions(&target_stats, &policy);
        let evaluate_payload_decisions: Vec<RuntimeScalingDecisionItem> = planned
            .iter()
            .map(|item| RuntimeScalingDecisionItem {
                role_type: item.role_type.clone(),
                action: item.action.clone(),
                delta: item.delta as i32,
                reason: item.reason.clone(),
            })
            .collect();
        let evaluated_status = build_scaling_status_response(
            &key,
            &target_group_id,
            Some(&target_stats),
            &controller_state,
            &policy,
        );
        append_scaling_log_event(
            &paths,
            json!({
                "eventType": "scaling.evaluated",
                "timestamp": evaluate_at.clone(),
                "workdir": key.clone(),
                "requestId": request_id.clone(),
                "chiefGroupId": target_group_id.clone(),
                "reason": reconcile_reason.clone(),
                "policy": policy,
                "status": evaluated_status,
                "decisions": evaluate_payload_decisions,
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        self.push_scaling_message(
            RuntimeScalingSocketPayload {
                workdir: key.clone(),
                chief_group_id: target_group_id.clone(),
                state: CAPACITY_CONTROLLER_EVALUATE.to_string(),
                event_type: "scaling.evaluated".to_string(),
                reason: reconcile_reason.clone(),
                timestamp: evaluate_at,
                decisions: evaluate_payload_decisions.clone(),
                status: evaluated_status.clone(),
            },
            Some(&key),
        );

        controller_state.phase = CAPACITY_CONTROLLER_APPLY.to_string();
        if planned.iter().any(|decision| {
            decision.action == ACTION_DOWN && decision.role_type == ROLE_TYPE_MEMBER
        }) {
            controller_state.phase = CAPACITY_CONTROLLER_DRAIN.to_string();
            let drain_at = Utc::now().to_rfc3339();
            let mut drained_member_ids = Vec::<String>::new();
            if let Some(down_decision) = planned.iter().find(|decision| {
                decision.role_type == ROLE_TYPE_MEMBER && decision.action == ACTION_DOWN
            }) {
                let mut candidates = target_stats.member_agent_ids.clone();
                candidates.retain(|member_id| {
                    !controller_state
                        .draining_members
                        .iter()
                        .any(|draining| draining.agent_id == *member_id)
                });
                candidates.sort();
                let selected: Vec<String> =
                    candidates.into_iter().take(down_decision.delta).collect();
                for member_id in &selected {
                    controller_state.draining_members.push(DrainingMemberState {
                        agent_id: member_id.clone(),
                        chief_group_id: target_group_id.clone(),
                        requested_at: drain_at.clone(),
                    });
                }
                drained_member_ids = selected;
            }

            append_scaling_log_event(
                &paths,
                json!({
                    "eventType": "member.drained",
                    "timestamp": drain_at.clone(),
                    "workdir": key.clone(),
                    "requestId": request_id.clone(),
                    "chiefGroupId": target_group_id.clone(),
                    "drainingMembers": drained_member_ids,
                    "state": CAPACITY_CONTROLLER_DRAIN,
                }),
                self.config.metrics_max_entries,
            )
            .await?;
            let drain_stats_map =
                compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
            let drain_status = build_scaling_status_response(
                &key,
                &target_group_id,
                drain_stats_map.get(target_group_id.as_str()),
                &controller_state,
                &policy,
            );
            self.push_scaling_message(
                RuntimeScalingSocketPayload {
                    workdir: key.clone(),
                    chief_group_id: target_group_id.clone(),
                    state: CAPACITY_CONTROLLER_DRAIN.to_string(),
                    event_type: "member.drained".to_string(),
                    reason: reconcile_reason.clone(),
                    timestamp: drain_at,
                    decisions: planned
                        .iter()
                        .map(|item| RuntimeScalingDecisionItem {
                            role_type: item.role_type.clone(),
                            action: item.action.clone(),
                            delta: item.delta as i32,
                            reason: item.reason.clone(),
                        })
                        .collect(),
                    status: drain_status,
                },
                Some(&key),
            );
            controller_state.phase = CAPACITY_CONTROLLER_APPLY.to_string();
        }

        let mut bucket = agents.clone();
        let mut applied = Vec::<RuntimeScalingDecisionItem>::new();
        for decision in planned.drain(..) {
            match (decision.role_type.as_str(), decision.action.as_str()) {
                (ROLE_TYPE_MEMBER, ACTION_UP) => {
                    let mut created = 0usize;
                    for index in 0..decision.delta {
                        let Some(reports_to) =
                            choose_parent_for_new_member(&target_group_id, &bucket)
                        else {
                            continue;
                        };
                        let agent = RuntimeUserAgent {
                            id: uuid::Uuid::new_v4().to_string(),
                            r#type: "codex".to_string(),
                            display_name: format!("Member {} {}", target_group_id, index + 1),
                            persona_summary: "자동 스케일업으로 생성된 실행 담당".to_string(),
                            org_level: "member".to_string(),
                            role_name: "implementation-engineer".to_string(),
                            primary_goal: "백로그 처리량 안정화".to_string(),
                            reports_to: Some(reports_to),
                            created_at: Utc::now().to_rfc3339(),
                            tone: None,
                            strengths: vec![],
                            limitations: vec![],
                            primary_kpis: vec![],
                        };
                        bucket.push(agent);
                        created += 1;
                    }
                    if created > 0 {
                        applied.push(RuntimeScalingDecisionItem {
                            role_type: ROLE_TYPE_MEMBER.to_string(),
                            action: ACTION_UP.to_string(),
                            delta: created as i32,
                            reason: decision.reason,
                        });
                    }
                }
                (ROLE_TYPE_MEMBER, ACTION_DOWN) => {
                    let mut removed = 0usize;
                    let draining_ids: Vec<String> = controller_state
                        .draining_members
                        .iter()
                        .filter(|item| item.chief_group_id == target_group_id)
                        .map(|item| item.agent_id.clone())
                        .collect();
                    for member_id in draining_ids.into_iter().take(decision.delta) {
                        if let Some(index) = bucket.iter().position(|agent| agent.id == member_id) {
                            bucket.remove(index);
                            removed += 1;
                        }
                    }
                    if removed > 0 {
                        controller_state.draining_members.retain(|item| {
                            if item.chief_group_id != target_group_id {
                                return true;
                            }
                            bucket.iter().any(|agent| agent.id == item.agent_id)
                        });
                        applied.push(RuntimeScalingDecisionItem {
                            role_type: ROLE_TYPE_MEMBER.to_string(),
                            action: ACTION_DOWN.to_string(),
                            delta: removed as i32,
                            reason: decision.reason,
                        });
                    }
                }
                (ROLE_TYPE_LEAD, ACTION_ACTIVATE) => {
                    if !bucket.iter().any(|agent| {
                        agent.org_level == "lead"
                            && resolve_group_root_id(
                                &agent.id,
                                &build_effective_reports_to_map(&bucket),
                            ) == target_group_id
                    }) {
                        let lead = RuntimeUserAgent {
                            id: uuid::Uuid::new_v4().to_string(),
                            r#type: "claude".to_string(),
                            display_name: format!("Lead {}", target_group_id),
                            persona_summary: "자동 활성화된 팀 리드".to_string(),
                            org_level: "lead".to_string(),
                            role_name: "delivery-lead".to_string(),
                            primary_goal: "작업 조율 및 리스크 관리".to_string(),
                            reports_to: target_stats.chief_agent_id.clone(),
                            created_at: Utc::now().to_rfc3339(),
                            tone: None,
                            strengths: vec![],
                            limitations: vec![],
                            primary_kpis: vec![],
                        };
                        bucket.push(lead);
                        applied.push(RuntimeScalingDecisionItem {
                            role_type: ROLE_TYPE_LEAD.to_string(),
                            action: ACTION_ACTIVATE.to_string(),
                            delta: 1,
                            reason: decision.reason,
                        });
                    }
                }
                (ROLE_TYPE_LEAD, ACTION_DEACTIVATE) => {
                    let reports_to_map = build_effective_reports_to_map(&bucket);
                    let removable = bucket
                        .iter()
                        .filter(|agent| agent.org_level == "lead")
                        .filter(|agent| {
                            resolve_group_root_id(&agent.id, &reports_to_map) == target_group_id
                        })
                        .find(|lead| {
                            !bucket.iter().any(|child| {
                                child.reports_to.as_deref() == Some(lead.id.as_str())
                                    && child.org_level == "member"
                            })
                        })
                        .map(|lead| lead.id.clone());
                    if let Some(lead_id) = removable {
                        if let Some(index) = bucket.iter().position(|agent| agent.id == lead_id) {
                            bucket.remove(index);
                            applied.push(RuntimeScalingDecisionItem {
                                role_type: ROLE_TYPE_LEAD.to_string(),
                                action: ACTION_DEACTIVATE.to_string(),
                                delta: 1,
                                reason: decision.reason,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        validate_agent_topology(&bucket)?;
        let mut next_settings = settings.clone();
        next_settings.workdirs.insert(key.clone(), bucket.clone());
        self.repository.write_user_agents(&next_settings).await?;
        agents = bucket;

        controller_state.phase = CAPACITY_CONTROLLER_APPLY.to_string();
        controller_state.last_applied_at = Some(Utc::now().to_rfc3339());
        write_capacity_controller_state_for_paths(&paths, &controller_state).await?;

        let stats_map_after =
            compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
        let final_status = build_scaling_status_response(
            &key,
            &target_group_id,
            stats_map_after.get(target_group_id.as_str()),
            &controller_state,
            &policy,
        );
        let event_type = resolve_scaling_apply_event_type(&applied);
        let apply_at = Utc::now().to_rfc3339();
        append_scaling_log_event(
            &paths,
            json!({
                "eventType": event_type,
                "timestamp": apply_at.clone(),
                "workdir": key.clone(),
                "requestId": request_id.clone(),
                "chiefGroupId": target_group_id.clone(),
                "state": CAPACITY_CONTROLLER_APPLY,
                "reason": reconcile_reason.clone(),
                "appliedDecisions": applied,
                "status": final_status,
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        self.push_scaling_message(
            RuntimeScalingSocketPayload {
                workdir: key.clone(),
                chief_group_id: target_group_id.clone(),
                state: CAPACITY_CONTROLLER_APPLY.to_string(),
                event_type: event_type.to_string(),
                reason: reconcile_reason,
                timestamp: apply_at,
                decisions: applied.clone(),
                status: final_status.clone(),
            },
            Some(&key),
        );

        // 에이전트 목록이 변경됐으므로 org_chart를 즉시 브로드캐스트한다.
        // 프론트엔드가 runtime:org_chart를 수신하면 에이전트 목록을 갱신한다.
        self.broadcast_org_chart_message(&key).await;

        Ok(RuntimeScalingReconcileResponse {
            ok: true,
            request_id,
            state: CAPACITY_CONTROLLER_APPLY.to_string(),
            applied_decisions: applied,
            status: final_status,
        })
    }

    pub async fn current_workdir(&self) -> Option<String> {
        let mut state = self.state.lock().await;
        state
            .active_runtimes
            .retain(|_, runtime| !runtime.join_handle.is_finished());
        if let Some(last) = state.last_active_workdir.clone()
            && let Some(active) = state.active_runtimes.get(&last)
            && !active.join_handle.is_finished()
        {
            return Some(last);
        }

        let next = state
            .active_runtimes
            .iter()
            .find(|(_, active)| !active.join_handle.is_finished())
            .map(|(workdir, _)| workdir.clone());
        state.last_active_workdir = next.clone();
        next
    }

    pub async fn init(
        &self,
        workdir: String,
        reset: ResetMode,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let normalized_key = runtime_workdir_key(&normalized);
        if reset != ResetMode::None {
            let _ = self.stop(Some(normalized_key.clone())).await?;
        }

        self.repository
            .init_workspace(normalized.clone(), reset)
            .await?;
        self.ensure_fixed_chief_agent(&normalized_key).await?;
        self.trigger_rag_reindex_on_init(normalized.clone());
        self.start(normalized_key).await
    }

    async fn ensure_fixed_chief_agent(&self, workdir_key: &str) -> Result<(), ApplicationError> {
        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings
            .workdirs
            .entry(workdir_key.to_string())
            .or_default();
        let mut changed = false;

        if !bucket.iter().any(|agent| agent.org_level == "chief") {
            bucket.insert(
                0,
                RuntimeUserAgent {
                    id: uuid::Uuid::new_v4().to_string(),
                    // 로컬에 이미 인증된 Claude Code를 기본값으로 사용해
                    // 첫 실행에서 바로 WORK 스테이지가 동작하도록 한다.
                    // 웹 UI에서 에이전트 타입을 언제든 변경할 수 있다.
                    r#type: "claude".to_string(),
                    display_name: "Strategy Chief".to_string(),
                    persona_summary:
                        "고정 운영 chief. CEO 지시를 lead/team으로 위임하고 리스크를 통제한다."
                            .to_string(),
                    org_level: "chief".to_string(),
                    role_name: "strategy-chief".to_string(),
                    primary_goal: "CEO directive를 안정적으로 분해/위임하고 최종 책임을 진다."
                        .to_string(),
                    reports_to: None,
                    created_at: Utc::now().to_rfc3339(),
                    tone: None,
                    strengths: vec![],
                    limitations: vec![],
                    primary_kpis: vec![],
                },
            );
            changed = true;
        }

        let Some(chief_id) = bucket
            .iter()
            .find(|agent| agent.org_level == "chief")
            .map(|agent| agent.id.clone())
        else {
            return Ok(());
        };

        for lead in bucket.iter_mut().filter(|agent| agent.org_level == "lead") {
            if lead.reports_to.as_deref() != Some(chief_id.as_str()) {
                lead.reports_to = Some(chief_id.clone());
                changed = true;
            }
        }

        let mut lead_id = bucket
            .iter()
            .find(|agent| {
                agent.org_level == "lead" && agent.reports_to.as_deref() == Some(chief_id.as_str())
            })
            .map(|agent| agent.id.clone());
        let has_member = bucket.iter().any(|agent| agent.org_level == "member");
        if has_member && lead_id.is_none() {
            let generated_lead = RuntimeUserAgent {
                id: uuid::Uuid::new_v4().to_string(),
                r#type: "claude".to_string(),
                display_name: format!("Lead {}", chief_id.chars().take(8).collect::<String>()),
                persona_summary: "고정 체계 유지를 위해 자동 생성된 팀 리드".to_string(),
                org_level: "lead".to_string(),
                role_name: "delivery-lead".to_string(),
                primary_goal: "Chief 지시를 팀 실행 단위로 분해/위임한다.".to_string(),
                reports_to: Some(chief_id.clone()),
                created_at: Utc::now().to_rfc3339(),
                tone: None,
                strengths: vec![],
                limitations: vec![],
                primary_kpis: vec![],
            };
            lead_id = Some(generated_lead.id.clone());
            bucket.push(generated_lead);
            changed = true;
        }

        if let Some(lead_id) = lead_id {
            for member in bucket
                .iter_mut()
                .filter(|agent| agent.org_level == "member")
            {
                if member.reports_to.as_deref() != Some(lead_id.as_str()) {
                    member.reports_to = Some(lead_id.clone());
                    changed = true;
                }
            }
        }

        if !changed {
            return Ok(());
        }

        validate_agent_topology(bucket)?;
        self.repository.write_user_agents(&settings).await?;
        self.broadcast_org_chart_message(workdir_key).await;
        Ok(())
    }

    fn trigger_rag_reindex_on_init(&self, workdir: PathBuf) {
        if !self.config.rag_reindex_on_init {
            return;
        }

        self.trigger_rag_reindex_for_domain(workdir, None);
    }

    fn trigger_rag_reindex_for_domain(&self, workdir: PathBuf, domain: Option<&str>) {
        let workdir_display = workdir.to_string_lossy().to_string();
        let Some(rag_engine_root) = self
            .config
            .rag_engine_root
            .clone()
            .or_else(discover_rag_engine_root_runtime)
        else {
            warn!(
                "rag reindex skipped (engine root unresolved): workdir={}, domain={}, hint=set AGENT_COMPANY_RAG_ENGINE_ROOT or provision ~/.agentCompany/rag-engine/<version>",
                workdir_display,
                domain.unwrap_or("all")
            );
            return;
        };
        let Some(uv_binary) = resolve_uv_binary_runtime() else {
            warn!(
                "rag reindex skipped (uv unresolved): workdir={}, domain={}, hint=set AGENT_COMPANY_UV_BIN or install uv in PATH",
                workdir_display,
                domain.unwrap_or("all")
            );
            return;
        };
        let domain = domain.map(str::to_string);
        let uv_binary_arg = uv_binary.to_string_lossy().to_string();
        let reindex_push_tx = self.push_tx.clone();

        tokio::spawn(async move {
            let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
            let rag_docs_root = workdir.join(".agentCompany").join("knowledge-base");
            if let Err(error) = fs::create_dir_all(&rag_data_dir).await {
                warn!(
                    "rag reindex skipped (mkdir failed): workdir={}, error={}",
                    workdir_display, error
                );
                return;
            }
            if !rag_docs_root.exists() {
                warn!(
                    "rag reindex skipped (kb root missing): workdir={}, kbRoot={}",
                    workdir_display,
                    rag_docs_root.to_string_lossy()
                );
                return;
            }

            let project_arg = rag_engine_root.to_string_lossy().to_string();
            let cli_path = rag_engine_root.join("cli.py");
            let cli_arg = cli_path.to_string_lossy().to_string();
            let rag_data_arg = rag_data_dir.to_string_lossy().to_string();
            let rag_docs_arg = rag_docs_root.to_string_lossy().to_string();
            let domain_label = domain.as_deref().unwrap_or("all");

            push_log_message(
                &reindex_push_tx,
                &workdir_display,
                "stdout",
                &format!("[rag-reindex] 시작: domain={domain_label}"),
            );

            // .venv가 없으면 sentence-transformers 최초 설치 구간이므로 사용자에게 알린다.
            let needs_install = !rag_engine_root.join(".venv").exists();
            if needs_install {
                push_log_message(
                    &reindex_push_tx,
                    &workdir_display,
                    "stdout",
                    "RAG 로컬 임베딩(sentence-transformers) 설치 중... 처음 실행 시 수분이 걸릴 수 있습니다.",
                );
            }

            let mut command = Command::new(&uv_binary_arg);
            command
                .arg("run")
                .arg("--project")
                .arg(&project_arg)
                .arg("--extra")
                .arg("local")
                .arg(&cli_arg)
                .arg("ingest");
            if let Some(domain_name) = domain.as_ref() {
                command.arg("--domain").arg(domain_name);
            }

            let mut child = match command
                .env("RAG_ENGINE_DATA_DIR", &rag_data_arg)
                .env("RAG_ENGINE_KB_ROOT", &rag_docs_arg)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(child) => child,
                Err(error) => {
                    warn!(
                        "rag reindex failed (uv spawn): workdir={}, domain={}, error={}",
                        workdir_display, domain_label, error
                    );
                    push_log_message(
                        &reindex_push_tx,
                        &workdir_display,
                        "stderr",
                        &format!("[rag-reindex] 실행 실패: {}", error),
                    );
                    if needs_install {
                        push_log_message(
                            &reindex_push_tx,
                            &workdir_display,
                            "stderr",
                            "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
                        );
                    }
                    return;
                }
            };

            let stdout_task = child.stdout.take().map(|stdout| {
                let push_tx = reindex_push_tx.clone();
                let workdir = workdir_display.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stdout).lines();
                    loop {
                        match lines.next_line().await {
                            Ok(Some(line)) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() || !should_emit_rag_progress_line(trimmed) {
                                    continue;
                                }
                                push_log_message(
                                    &push_tx,
                                    &workdir,
                                    "stdout",
                                    &format!(
                                        "[rag-reindex] {}",
                                        truncate_with_ellipsis(trimmed, 240)
                                    ),
                                );
                            }
                            Ok(None) => break,
                            Err(error) => {
                                push_log_message(
                                    &push_tx,
                                    &workdir,
                                    "stderr",
                                    &format!("[rag-reindex] stdout 읽기 실패: {}", error),
                                );
                                break;
                            }
                        }
                    }
                })
            });

            let stderr_task = child.stderr.take().map(|stderr| {
                let push_tx = reindex_push_tx.clone();
                let workdir = workdir_display.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stderr).lines();
                    let mut tail = Vec::<String>::new();

                    loop {
                        match lines.next_line().await {
                            Ok(Some(line)) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() {
                                    continue;
                                }

                                if tail.len() >= 30 {
                                    let _ = tail.remove(0);
                                }
                                tail.push(trimmed.to_string());

                                if !should_emit_rag_progress_line(trimmed) {
                                    continue;
                                }
                                push_log_message(
                                    &push_tx,
                                    &workdir,
                                    "stderr",
                                    &format!(
                                        "[rag-reindex] {}",
                                        truncate_with_ellipsis(trimmed, 240)
                                    ),
                                );
                            }
                            Ok(None) => break,
                            Err(error) => {
                                push_log_message(
                                    &push_tx,
                                    &workdir,
                                    "stderr",
                                    &format!("[rag-reindex] stderr 읽기 실패: {}", error),
                                );
                                break;
                            }
                        }
                    }

                    tail
                })
            });

            let status = match child.wait().await {
                Ok(value) => value,
                Err(error) => {
                    warn!(
                        "rag reindex failed (wait): workdir={}, domain={}, error={}",
                        workdir_display, domain_label, error
                    );
                    push_log_message(
                        &reindex_push_tx,
                        &workdir_display,
                        "stderr",
                        &format!("[rag-reindex] 실행 대기 실패: {}", error),
                    );
                    if needs_install {
                        push_log_message(
                            &reindex_push_tx,
                            &workdir_display,
                            "stderr",
                            "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
                        );
                    }
                    return;
                }
            };

            if let Some(task) = stdout_task {
                let _ = task.await;
            }
            let stderr_tail = match stderr_task {
                Some(task) => task.await.unwrap_or_default(),
                None => vec![],
            };

            if status.success() {
                info!(
                    "rag reindex completed: workdir={}, dataDir={}, kbRoot={}, domain={}",
                    workdir_display, rag_data_arg, rag_docs_arg, domain_label
                );
                push_log_message(
                    &reindex_push_tx,
                    &workdir_display,
                    "stdout",
                    &format!("[rag-reindex] 완료: domain={domain_label}"),
                );
                if needs_install {
                    push_log_message(
                        &reindex_push_tx,
                        &workdir_display,
                        "stdout",
                        "RAG 로컬 임베딩 설치 완료. RAG 검색이 활성화되었습니다.",
                    );
                }
                return;
            }

            let status_detail = format_exit_status_detail(&status);
            let stderr_summary = stderr_tail
                .iter()
                .rev()
                .find(|line| !line.trim().is_empty())
                .map(|line| truncate_with_ellipsis(line, 240))
                .unwrap_or_else(|| status_detail.clone());
            warn!(
                "rag reindex failed: workdir={}, domain={}, status={}, stderr={}",
                workdir_display, domain_label, status, stderr_summary
            );
            push_log_message(
                &reindex_push_tx,
                &workdir_display,
                "stderr",
                &format!(
                    "[rag-reindex] 실패: status={}, detail={}",
                    status_detail, stderr_summary
                ),
            );
            if needs_install {
                push_log_message(
                    &reindex_push_tx,
                    &workdir_display,
                    "stderr",
                    "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
                );
            }
        });
    }

    pub async fn pause_task(
        &self,
        workdir: String,
        work_id: String,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let mut tasks = self.repository.read_tasks(&paths).await?;

        let task = tasks
            .iter_mut()
            .find(|t| t.work_id == work_id)
            .ok_or_else(|| {
                ApplicationError::NotFound(format!("task를 찾을 수 없습니다: {}", work_id))
            })?;

        if is_done_task_status(&task.status) {
            return Err(ApplicationError::Validation(format!(
                "완료된 task는 정지할 수 없습니다: {}",
                work_id
            )));
        }
        if is_paused_task_status(&task.status) {
            return Err(ApplicationError::Validation(format!(
                "이미 정지된 task입니다: {}",
                work_id
            )));
        }

        task.status = "paused".to_string();
        self.repository.write_tasks(&paths, &tasks).await?;

        let (is_running, log_ref) = self.runtime_status_and_logs(&normalized).await;
        self.snapshot_for_workdir(normalized, &paths, log_ref, None, is_running)
            .await
    }

    pub async fn resume_task(
        &self,
        workdir: String,
        work_id: String,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let mut tasks = self.repository.read_tasks(&paths).await?;

        let task = tasks
            .iter_mut()
            .find(|t| t.work_id == work_id)
            .ok_or_else(|| {
                ApplicationError::NotFound(format!("task를 찾을 수 없습니다: {}", work_id))
            })?;

        if !is_paused_task_status(&task.status) {
            return Err(ApplicationError::Validation(format!(
                "정지 상태가 아닌 task입니다: {} (현재 상태: {})",
                work_id, task.status
            )));
        }

        // PLAN부터 재시작 — 정지 전 단계에 관계없이 안전하게 처음부터
        task.status = "pending".to_string();
        self.repository.write_tasks(&paths, &tasks).await?;

        let (is_running, log_ref) = self.runtime_status_and_logs(&normalized).await;
        self.snapshot_for_workdir(normalized, &paths, log_ref, None, is_running)
            .await
    }

    pub async fn status(&self, workdir: String) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());

        let (is_running, log_ref) = self.runtime_status_and_logs(&normalized).await;
        if !is_running && self.repository.workspace_exists(&normalized).await {
            return self.start(runtime_workdir_key(&normalized)).await;
        }

        self.snapshot_for_workdir(normalized, &paths, log_ref, None, is_running)
            .await
    }

    pub async fn start(&self, workdir: String) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let runtime_key = runtime_workdir_key(&normalized);
        let existing_logs = {
            let mut state = self.state.lock().await;
            state
                .active_runtimes
                .retain(|_, runtime| !runtime.join_handle.is_finished());
            let existing = state.active_runtimes.get(&runtime_key).and_then(|active| {
                (!active.join_handle.is_finished()).then_some(active.logs.clone())
            });
            if existing.is_some() {
                state.last_active_workdir = Some(runtime_key.clone());
            }
            existing
        };
        if let Some(logs) = existing_logs {
            let snapshot = self
                .snapshot_for_workdir(normalized.clone(), &paths, Some(logs), None, true)
                .await?;
            return Ok(snapshot);
        }

        if !self.repository.workspace_exists(&normalized).await {
            return Err(ApplicationError::Validation(
                "워크스페이스가 초기화되지 않았습니다. 먼저 Runtime 초기화를 실행해 주세요."
                    .to_string(),
            ));
        }
        self.ensure_fixed_chief_agent(&runtime_key).await?;
        let tasks = self.repository.read_tasks(&paths).await?;
        let guideline_path = runtime_guideline_path_for_paths(&paths);
        let guideline_content = read_runtime_guideline_content(&paths).await?;

        let runtime_state = RuntimeStateFile {
            status: "running".to_string(),
            updated_at: Utc::now().to_rfc3339(),
            active_workdir: normalized.to_string_lossy().to_string(),
            started_at: Some(Utc::now().to_rfc3339()),
            guideline_path: Some(guideline_path.to_string_lossy().to_string()),
            processed_events: Some(0),
            pid: Some(std::process::id()),
            stage_message_generation_enabled: Some(self.llm.is_enabled()),
            stage_message_model: Some(self.llm.model_name()),
            role_prompt_version: Some(ROLE_PROMPT_VERSION.to_string()),
            stopped_at: None,
            reason: None,
        };

        self.repository
            .write_runtime_state(&paths, &runtime_state)
            .await?;

        let logs = Arc::new(RwLock::new(LogBuffers::default()));
        let (stop_tx, stop_rx) = oneshot::channel::<String>();

        let loop_repo = self.repository.clone();
        let loop_llm = self.llm.clone();
        let loop_push_tx = self.push_tx.clone();
        let loop_execution_state = self.state.clone();
        let loop_paths = paths.clone();
        let loop_workdir = normalized.clone();
        let loop_config = self.config.clone();
        let loop_logs = logs.clone();

        let join_handle = tokio::spawn(async move {
            run_runtime_loop(RuntimeLoopArgs {
                repository: loop_repo,
                llm: loop_llm,
                push_tx: loop_push_tx,
                execution_state: loop_execution_state,
                paths: loop_paths,
                workdir: loop_workdir,
                logs: loop_logs,
                config: loop_config,
                guideline_content,
                tasks,
                stop_rx,
            })
            .await;
        });

        {
            let mut state = self.state.lock().await;
            state.active_runtimes.insert(
                runtime_key.clone(),
                ActiveRuntime {
                    stop_tx: Some(stop_tx),
                    join_handle,
                    logs: logs.clone(),
                },
            );
            state.last_active_workdir = Some(runtime_key);
        }

        let snapshot = self
            .snapshot_for_workdir(normalized.clone(), &paths, Some(logs), None, true)
            .await?;

        self.broadcast_snapshot(&normalized, &snapshot);
        Ok(snapshot)
    }

    pub async fn stop(&self, workdir: Option<String>) -> Result<RuntimeSnapshot, ApplicationError> {
        let requested = match workdir {
            Some(value) if !value.trim().is_empty() => Some(normalize_workdir(&value)?),
            _ => None,
        };
        if let Some(requested_workdir) = requested {
            let requested_key = runtime_workdir_key(&requested_workdir);
            let (active, command_cancels) = {
                let mut state = self.state.lock().await;
                state
                    .active_runtimes
                    .retain(|_, runtime| !runtime.join_handle.is_finished());
                let active = state.active_runtimes.remove(&requested_key);
                let mut command_cancels = Vec::<(String, oneshot::Sender<String>)>::new();
                if active.is_some() {
                    let mut remove_ids = Vec::<String>::new();
                    for (request_id, command) in state.active_commands.iter_mut() {
                        if runtime_workdir_key(&command.workdir) != requested_key {
                            continue;
                        }

                        if let Some(cancel_tx) = command.cancel_tx.take() {
                            command_cancels.push((request_id.clone(), cancel_tx));
                        }
                        remove_ids.push(request_id.clone());
                    }
                    for request_id in remove_ids {
                        state.active_commands.remove(&request_id);
                    }
                }
                if state.last_active_workdir.as_deref() == Some(requested_key.as_str()) {
                    state.last_active_workdir = state
                        .active_runtimes
                        .iter()
                        .find(|(_, runtime)| !runtime.join_handle.is_finished())
                        .map(|(workdir, _)| workdir.clone());
                }
                (active, command_cancels)
            };

            for (request_id, cancel_tx) in command_cancels {
                let _ = cancel_tx.send(format!(
                    "RUNTIME_STOP_REQUESTED(workdir={}, requestId={})",
                    requested_key, request_id
                ));
            }

            if let Some(mut active_runtime) = active {
                if let Some(stop_tx) = active_runtime.stop_tx.take() {
                    let _ = stop_tx.send("SIGINT".to_string());
                }

                if let Err(join_err) = active_runtime.join_handle.await {
                    error!("runtime join error: {}", join_err);
                }
            }

            let paths = self.repository.resolve_paths(requested_workdir.clone());
            let snapshot = self
                .snapshot_for_workdir(requested_workdir.clone(), &paths, None, None, false)
                .await?;
            self.broadcast_snapshot(&requested_workdir, &snapshot);
            return Ok(snapshot);
        }

        let (targets, response_target, runtimes_to_stop, command_cancels) = {
            let mut state = self.state.lock().await;
            state
                .active_runtimes
                .retain(|_, runtime| !runtime.join_handle.is_finished());
            let running_keys: Vec<String> = state
                .active_runtimes
                .iter()
                .filter(|(_, runtime)| !runtime.join_handle.is_finished())
                .map(|(workdir, _)| workdir.clone())
                .collect();
            let mut running_keys = running_keys;
            running_keys.sort();
            if running_keys.is_empty() {
                return Ok(empty_runtime_snapshot());
            }

            let response_target = state
                .last_active_workdir
                .clone()
                .filter(|value| running_keys.iter().any(|key| key == value))
                .or_else(|| running_keys.first().cloned());

            let target_set: HashSet<String> = running_keys.iter().cloned().collect();
            let mut runtimes = Vec::new();
            for key in &running_keys {
                if let Some(runtime) = state.active_runtimes.remove(key) {
                    runtimes.push(runtime);
                }
            }
            let mut command_cancels = Vec::<(String, oneshot::Sender<String>)>::new();
            let mut remove_ids = Vec::<String>::new();
            for (request_id, command) in state.active_commands.iter_mut() {
                let command_workdir_key = runtime_workdir_key(&command.workdir);
                if !target_set.contains(&command_workdir_key) {
                    continue;
                }

                if let Some(cancel_tx) = command.cancel_tx.take() {
                    command_cancels.push((request_id.clone(), cancel_tx));
                }
                remove_ids.push(request_id.clone());
            }
            for request_id in remove_ids {
                state.active_commands.remove(&request_id);
            }
            state.last_active_workdir = state
                .active_runtimes
                .iter()
                .find(|(_, runtime)| !runtime.join_handle.is_finished())
                .map(|(workdir, _)| workdir.clone());

            (running_keys, response_target, runtimes, command_cancels)
        };

        for (request_id, cancel_tx) in command_cancels {
            let _ = cancel_tx.send(format!("RUNTIME_STOP_ALL(requestId={})", request_id));
        }

        for mut active_runtime in runtimes_to_stop {
            if let Some(stop_tx) = active_runtime.stop_tx.take() {
                let _ = stop_tx.send("SIGINT".to_string());
            }

            if let Err(join_err) = active_runtime.join_handle.await {
                error!("runtime join error: {}", join_err);
            }
        }

        let mut response_snapshot: Option<RuntimeSnapshot> = None;
        for target_key in targets {
            let target = PathBuf::from(target_key.clone());
            let paths = self.repository.resolve_paths(target.clone());
            let snapshot = self
                .snapshot_for_workdir(target.clone(), &paths, None, None, false)
                .await?;
            self.broadcast_snapshot(&target, &snapshot);
            if response_snapshot.is_none()
                && response_target.as_deref() == Some(target_key.as_str())
            {
                response_snapshot = Some(snapshot);
            }
        }

        Ok(response_snapshot.unwrap_or_else(empty_runtime_snapshot))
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

        let paths = self.repository.resolve_paths(normalized_workdir.clone());
        let workdir_key = runtime_workdir_key(&normalized_workdir);
        let settings = self.repository.read_user_agents().await?;
        let agents = settings
            .workdirs
            .get(workdir_key.as_str())
            .cloned()
            .unwrap_or_default();
        if agents.is_empty() {
            return Err(ApplicationError::Validation(
                "현재 workdir에 등록된 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요."
                    .to_string(),
            ));
        }
        let resolved_agent = resolve_runtime_agent(&agents, &agent_id)?
            .cloned()
            .ok_or_else(|| {
                ApplicationError::Validation(format!(
                    "agent가 현재 workdir 에이전트 목록에 없습니다: {}",
                    agent_id.trim()
                ))
            })?;

        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let live_state = self.repository.read_live_state_value(&paths).await?;
        let current_stage = infer_runtime_stage(live_state.as_ref())?;
        let allowed_levels = allowed_command_org_levels(&current_stage, &operating_mode)?;
        if !allowed_levels
            .iter()
            .any(|level| *level == resolved_agent.org_level)
        {
            return Err(ApplicationError::Validation(format!(
                "현재 stage({})에서는 orgLevel={} 명령 실행이 허용되지 않습니다. 허용: {}",
                current_stage,
                resolved_agent.org_level,
                allowed_levels.join("|")
            )));
        }

        let provider_binary = resolve_provider_binary(&provider)?;
        if resolved_agent.r#type != provider_binary {
            return Err(ApplicationError::Validation(format!(
                "agent type/provider 불일치: agentType={}, provider={}",
                resolved_agent.r#type, provider_binary
            )));
        }
        let execution_settings =
            normalize_runtime_user_settings(self.repository.read_user_settings().await?).execution;
        let normalized_language = normalize_optional_language(language)?;
        let command_with_language =
            apply_language_instruction(&command, normalized_language.as_deref());
        let cli_args = resolve_cli_args(
            &provider_binary,
            &command_with_language,
            &execution_settings,
        )?;
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let timeout_ms = resolve_cli_timeout_ms(&execution_settings);
        let (cancel_tx, cancel_rx) = oneshot::channel::<String>();

        let push_tx = self.push_tx.clone();
        let workdir_for_task = normalized_workdir;
        let stream_agent_for_task = resolved_agent.id.clone();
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
            let _ = execute_agent_command(ExecuteAgentCommandArgs {
                push_tx,
                workdir: workdir_for_task,
                stream_agent: stream_agent_for_task,
                command_label: "manual-command".to_string(),
                provider_binary: provider_for_task,
                request_id: request_id_for_task,
                cli_args,
                timeout_ms,
                cancel_rx,
                execution_state: state_for_task,
                stdout_capture_path: None, // 수동 명령 실행은 파일 캡처 없음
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
        let workdir_key = runtime_workdir_key(&normalized_workdir);

        let settings = self.repository.read_user_agents().await?;
        let agents = settings
            .workdirs
            .get(workdir_key.as_str())
            .cloned()
            .unwrap_or_default();
        let resolved_agent_id = resolve_runtime_agent(&agents, &normalized_agent)?
            .map(|agent| agent.id.clone())
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "요청한 에이전트를 찾을 수 없습니다: {}",
                    normalized_agent
                ))
            })?;

        let cancel_tx = {
            let mut state = self.state.lock().await;
            let Some(active_command) = state.active_commands.get_mut(&normalized_request_id) else {
                return Err(ApplicationError::NotFound(format!(
                    "실행 중인 명령을 찾을 수 없습니다: {}",
                    normalized_request_id
                )));
            };

            if active_command.workdir != normalized_workdir
                || active_command.agent != resolved_agent_id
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
            .send("API_CANCEL_REQUEST".to_string())
            .map_err(|_| ApplicationError::Validation("이미 종료된 명령입니다.".to_string()))?;
        push_agent_stream_message(
            &self.push_tx,
            &runtime_workdir_key(&normalized_workdir),
            &resolved_agent_id,
            &normalized_request_id,
            "system",
            "취소 요청 수신: source=api endpoint=/api/runtime/command/cancel".to_string(),
        );

        Ok(RuntimeCommandResponse {
            ok: true,
            request_id: normalized_request_id,
        })
    }

    async fn runtime_status_and_logs(
        &self,
        workdir: &Path,
    ) -> (bool, Option<Arc<RwLock<LogBuffers>>>) {
        let mut state = self.state.lock().await;
        state
            .active_runtimes
            .retain(|_, runtime| !runtime.join_handle.is_finished());
        if state
            .last_active_workdir
            .as_ref()
            .is_some_and(|value| !state.active_runtimes.contains_key(value))
        {
            state.last_active_workdir = None;
        }
        let key = runtime_workdir_key(workdir);
        let logs = state
            .active_runtimes
            .get(&key)
            .and_then(|active| (!active.join_handle.is_finished()).then_some(active.logs.clone()));
        if logs.is_some() {
            state.last_active_workdir = Some(key);
            return (true, logs);
        }
        (false, None)
    }

    async fn reconcile_always_on_runtimes(&self, configured_workdirs: &[String]) {
        let mut desired_keys = HashSet::<String>::new();

        for configured in configured_workdirs {
            let normalized = match normalize_workdir(configured) {
                Ok(value) => value,
                Err(err) => {
                    warn!(
                        "invalid workdir in runtime settings ({}): {}",
                        configured, err
                    );
                    continue;
                }
            };

            let key = runtime_workdir_key(&normalized);
            if !desired_keys.insert(key.clone()) {
                continue;
            }

            if !self.repository.workspace_exists(&normalized).await {
                continue;
            }

            if let Err(err) = self.start(key.clone()).await {
                warn!("failed to start always-on runtime ({}): {}", key, err);
            }
        }

        let running_keys = {
            let mut state = self.state.lock().await;
            state
                .active_runtimes
                .retain(|_, runtime| !runtime.join_handle.is_finished());
            if state
                .last_active_workdir
                .as_ref()
                .is_some_and(|value| !state.active_runtimes.contains_key(value))
            {
                state.last_active_workdir = None;
            }
            state.active_runtimes.keys().cloned().collect::<Vec<_>>()
        };

        for running_key in running_keys {
            if desired_keys.contains(&running_key) {
                continue;
            }

            if let Err(err) = self.stop(Some(running_key.clone())).await {
                warn!(
                    "failed to stop runtime after settings removal ({}): {}",
                    running_key, err
                );
            }
        }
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

        let tasks = self.repository.read_tasks(&paths).await.unwrap_or_default();

        Ok(RuntimeSnapshot {
            workdir: Some(force_workdir.unwrap_or_else(|| workdir.to_string_lossy().to_string())),
            initialized,
            is_running,
            runtime_state,
            live_state,
            events,
            stdout,
            stderr,
            tasks,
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

    fn push_directive_message(
        &self,
        workdir: &str,
        directive_id: &str,
        status: &str,
        event_type: &str,
        message: &str,
    ) {
        let payload = json!({
            "directiveId": directive_id,
            "status": status,
            "eventType": event_type,
            "message": message,
            "workdir": workdir,
            "timestamp": Utc::now().to_rfc3339(),
        });
        let envelope = build_envelope("runtime:directive", payload);
        if let Ok(value) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: Some(workdir.to_string()),
                payload: value,
            });
        }
    }

    fn push_scaling_message(&self, payload: RuntimeScalingSocketPayload, workdir: Option<&str>) {
        let envelope = build_envelope("runtime:scaling", payload);
        if let Ok(value) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: workdir.map(|value| value.to_string()),
                payload: value,
            });
        }
    }

    async fn broadcast_org_chart_message(&self, workdir: &str) {
        let response = match self.org_chart(workdir.to_string()).await {
            Ok(value) => value,
            Err(error) => {
                warn!("failed to broadcast runtime:org_chart: {}", error);
                return;
            }
        };

        let envelope = build_envelope("runtime:org_chart", response);
        if let Ok(payload) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: Some(workdir.to_string()),
                payload,
            });
        }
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
            source_path: "knowledge-base/agents/roles/strategy-chief.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "delivery-lead".to_string(),
            org_level: "lead".to_string(),
            source_path: "knowledge-base/agents/roles/delivery-lead.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "implementation-engineer".to_string(),
            org_level: "member".to_string(),
            source_path: "knowledge-base/agents/roles/implementation-engineer.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "data-analyst".to_string(),
            org_level: "member".to_string(),
            source_path: "knowledge-base/agents/roles/data-analyst.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "rag-engineer".to_string(),
            org_level: "member".to_string(),
            source_path: "knowledge-base/agents/roles/rag-engineer.md".to_string(),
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

fn build_effective_reports_to_map(agents: &[RuntimeUserAgent]) -> HashMap<String, Option<String>> {
    let by_id: HashMap<&str, &RuntimeUserAgent> = agents
        .iter()
        .map(|agent| (agent.id.as_str(), agent))
        .collect();
    let mut reports_to: HashMap<String, Option<String>> = agents
        .iter()
        .map(|agent| {
            let normalized_parent = agent.reports_to.as_deref().and_then(|parent_id| {
                if parent_id == agent.id.as_str() {
                    return None;
                }
                let parent = by_id.get(parent_id).copied()?;
                can_report_to(agent.org_level.as_str(), parent.org_level.as_str())
                    .then_some(parent_id.to_string())
            });
            (agent.id.clone(), normalized_parent)
        })
        .collect();

    let ids: Vec<String> = agents.iter().map(|agent| agent.id.clone()).collect();
    for id in &ids {
        if has_reports_to_cycle(id, &reports_to) {
            reports_to.insert(id.clone(), None);
        }
    }

    let chief_ids: Vec<String> = agents
        .iter()
        .filter(|agent| agent.org_level == "chief")
        .map(|agent| agent.id.clone())
        .collect();
    let lead_ids: Vec<String> = agents
        .iter()
        .filter(|agent| agent.org_level == "lead")
        .map(|agent| agent.id.clone())
        .collect();

    let chief_fallback = (chief_ids.len() == 1).then(|| chief_ids[0].clone());
    let lead_fallback = (lead_ids.len() == 1).then(|| lead_ids[0].clone());

    for agent in agents {
        let has_parent = reports_to
            .get(&agent.id)
            .and_then(|value| value.as_deref())
            .is_some();
        if has_parent {
            continue;
        }

        let fallback_parent = match agent.org_level.as_str() {
            "chief" => None,
            "lead" => chief_fallback.clone().filter(|id| id != &agent.id),
            "member" => lead_fallback.clone().filter(|id| id != &agent.id),
            _ => None,
        };
        reports_to.insert(agent.id.clone(), fallback_parent);
    }

    reports_to
}

fn has_reports_to_cycle(start_id: &str, reports_to: &HashMap<String, Option<String>>) -> bool {
    let mut visited = HashSet::new();
    let mut cursor = Some(start_id.to_string());
    while let Some(current_id) = cursor {
        if !visited.insert(current_id.clone()) {
            return true;
        }
        cursor = reports_to
            .get(&current_id)
            .and_then(|next| next.as_ref().cloned());
    }

    false
}

fn resolve_group_root_id(agent_id: &str, reports_to: &HashMap<String, Option<String>>) -> String {
    let mut root = agent_id.to_string();
    let mut visited = HashSet::new();
    let mut cursor = Some(agent_id.to_string());

    while let Some(current_id) = cursor {
        if !visited.insert(current_id.clone()) {
            break;
        }
        root = current_id.clone();
        cursor = reports_to
            .get(&current_id)
            .and_then(|next| next.as_ref().cloned());
    }

    root
}

fn resolve_team_lead_id(
    agent_id: &str,
    reports_to: &HashMap<String, Option<String>>,
    org_level_by_id: &HashMap<String, String>,
) -> Option<String> {
    let mut visited = HashSet::new();
    let mut cursor = Some(agent_id.to_string());
    while let Some(current_id) = cursor {
        if !visited.insert(current_id.clone()) {
            return None;
        }

        let level = org_level_by_id.get(&current_id)?;
        if level == "lead" {
            return Some(current_id);
        }
        cursor = reports_to
            .get(&current_id)
            .and_then(|next| next.as_ref().cloned());
    }

    None
}

fn build_org_chart_groups(nodes: &[RuntimeOrgChartNodeItem]) -> Vec<RuntimeOrgChartGroupItem> {
    let node_by_id: HashMap<&str, &RuntimeOrgChartNodeItem> = nodes
        .iter()
        .map(|node| (node.agent_id.as_str(), node))
        .collect();
    let mut grouped: HashMap<String, RuntimeOrgChartGroupItem> = HashMap::new();

    for node in nodes {
        let root_node = node_by_id.get(node.group_id.as_str()).copied();
        let group_name = root_node
            .map(|root| format!("{} Group", root.display_name))
            .unwrap_or_else(|| format!("Group {}", node.group_id));

        let group =
            grouped
                .entry(node.group_id.clone())
                .or_insert_with(|| RuntimeOrgChartGroupItem {
                    group_id: node.group_id.clone(),
                    group_name,
                    root_agent_id: node.group_id.clone(),
                    chief_agent_id: None,
                    lead_agent_ids: Vec::new(),
                    member_agent_ids: Vec::new(),
                    agent_ids: Vec::new(),
                });

        group.agent_ids.push(node.agent_id.clone());
        match node.org_level.as_str() {
            "chief" => {
                if group.chief_agent_id.is_none() {
                    group.chief_agent_id = Some(node.agent_id.clone());
                }
            }
            "lead" => group.lead_agent_ids.push(node.agent_id.clone()),
            _ => group.member_agent_ids.push(node.agent_id.clone()),
        }
    }

    let mut groups: Vec<RuntimeOrgChartGroupItem> = grouped.into_values().collect();
    for group in &mut groups {
        group.agent_ids.sort();
        group.agent_ids.dedup();
        group.lead_agent_ids.sort();
        group.lead_agent_ids.dedup();
        group.member_agent_ids.sort();
        group.member_agent_ids.dedup();
    }
    groups.sort_by(|a, b| {
        a.group_name
            .cmp(&b.group_name)
            .then(a.group_id.cmp(&b.group_id))
    });

    groups
}

fn sorted_agent_refs(agents: &[RuntimeUserAgent]) -> Vec<&RuntimeUserAgent> {
    let mut values: Vec<&RuntimeUserAgent> = agents.iter().collect();
    values.sort_by(|a, b| {
        a.display_name
            .cmp(&b.display_name)
            .then(a.role_name.cmp(&b.role_name))
            .then(a.id.cmp(&b.id))
    });
    values
}

fn find_first_agent<F>(agents: &[RuntimeUserAgent], predicate: F) -> Option<RuntimeUserAgent>
where
    F: Fn(&RuntimeUserAgent) -> bool,
{
    sorted_agent_refs(agents)
        .into_iter()
        .find(|agent| predicate(agent))
        .cloned()
}

fn resolve_stage_executor(
    stage: &str,
    active_task: &WorkTask,
    agents: &[RuntimeUserAgent],
    reports_to: &HashMap<String, Option<String>>,
    org_level_by_id: &HashMap<String, String>,
) -> Result<RuntimeUserAgent, ApplicationError> {
    if agents.is_empty() {
        return Err(ApplicationError::Validation(
            "현재 workdir에 등록된 에이전트가 없습니다.".to_string(),
        ));
    }

    let assignee = resolve_runtime_agent(agents, active_task.assignee.as_str())?;
    let assignee_id = assignee.map(|agent| agent.id.clone());

    if stage == "PLAN" {
        if let Some(agent) = find_first_agent(agents, |agent| {
            agent.org_level == "chief" && agent.role_name.to_lowercase().contains("integration")
        }) {
            return Ok(agent);
        }

        if let Some(agent) = find_first_agent(agents, |agent| {
            agent.org_level == "chief"
                && reports_to
                    .get(&agent.id)
                    .and_then(|value| value.as_deref())
                    .is_none()
        }) {
            return Ok(agent);
        }

        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "chief") {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "lead") {
            return Ok(agent);
        }
    }

    if stage == "WORK" {
        if let Some(agent) = assignee.cloned()
            && (agent.org_level == "member" || agent.org_level == "lead")
        {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "lead") {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "member") {
            return Ok(agent);
        }
        return Err(ApplicationError::Validation(
            "WORK 단계 실행 가능한 lead/member 에이전트가 없습니다. chief는 WORK 자동 실행 대상이 아닙니다."
                .to_string(),
        ));
    }

    if stage == "REVIEW" {
        if let Some(assignee_id) = assignee_id.as_deref()
            && let Some(lead_id) = resolve_team_lead_id(assignee_id, reports_to, org_level_by_id)
            && let Some(agent) = find_first_agent(agents, |candidate| candidate.id == lead_id)
        {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "lead") {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "chief") {
            return Ok(agent);
        }
    }

    if stage == "COMPOUND" {
        if let Some(assignee_id) = assignee_id.as_deref() {
            let group_root_id = resolve_group_root_id(assignee_id, reports_to);
            if let Some(agent) = find_first_agent(agents, |candidate| {
                candidate.id == group_root_id && candidate.org_level == "chief"
            }) {
                return Ok(agent);
            }
        }

        if let Some(agent) = find_first_agent(agents, |agent| {
            agent.org_level == "chief" && agent.role_name.to_lowercase().contains("integration")
        }) {
            return Ok(agent);
        }

        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "chief") {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "lead") {
            return Ok(agent);
        }
    }

    find_first_agent(agents, |_| true).ok_or_else(|| {
        ApplicationError::Validation(format!("stage {} 실행자를 결정하지 못했습니다.", stage))
    })
}

fn resolve_stage_executors(
    stage: &str,
    active_task: &WorkTask,
    agents: &[RuntimeUserAgent],
    reports_to: &HashMap<String, Option<String>>,
    org_level_by_id: &HashMap<String, String>,
) -> Result<Vec<RuntimeUserAgent>, ApplicationError> {
    let primary = resolve_stage_executor(stage, active_task, agents, reports_to, org_level_by_id)?;
    if stage != "WORK" {
        return Ok(vec![primary]);
    }

    let assignee = resolve_runtime_agent(agents, active_task.assignee.as_str())?;
    let assignee_id = assignee
        .map(|agent| agent.id.clone())
        .unwrap_or_else(|| primary.id.clone());
    let group_root_id = resolve_group_root_id(&assignee_id, reports_to);

    let mut selected = Vec::<RuntimeUserAgent>::new();

    if let Some(lead) = find_first_agent(agents, |agent| {
        agent.org_level == "lead" && resolve_group_root_id(&agent.id, reports_to) == group_root_id
    }) {
        selected.push(lead);
    } else if let Some(lead) = find_first_agent(agents, |agent| agent.org_level == "lead") {
        selected.push(lead);
    }

    // lead 유무와 관계없이 같은 chief 그룹에 속한 member를 모두 후보로 삼는다.
    // (lead에게 직접 보고하는 member만 선택하면, chief 직속 member나
    //  다른 계층의 member가 WORK에서 제외되는 문제 방지)
    let mut member_candidates = sorted_agent_refs(agents)
        .into_iter()
        .filter(|agent| agent.org_level == "member")
        .filter(|agent| resolve_group_root_id(&agent.id, reports_to) == group_root_id)
        .cloned()
        .collect::<Vec<_>>();

    if member_candidates.is_empty() {
        member_candidates = sorted_agent_refs(agents)
            .into_iter()
            .filter(|agent| agent.org_level == "member")
            .take(2)
            .cloned()
            .collect::<Vec<_>>();
    } else {
        member_candidates.truncate(2);
    }
    selected.extend(member_candidates);
    if primary.org_level == "lead" || primary.org_level == "member" {
        selected.push(primary);
    }

    let mut deduped = Vec::<RuntimeUserAgent>::new();
    let mut seen = HashSet::<String>::new();
    for agent in selected {
        if seen.insert(agent.id.clone()) {
            deduped.push(agent);
        }
    }

    if deduped.is_empty() {
        return Err(ApplicationError::Validation(
            "WORK 단계 실행자를 결정하지 못했습니다. chief를 제외한 lead/member를 확인해 주세요."
                .to_string(),
        ));
    }

    Ok(deduped)
}

fn infer_runtime_stage(live_state: Option<&Value>) -> Result<String, ApplicationError> {
    let Some(live_state) = live_state else {
        return Ok("PLAN".to_string());
    };

    let status = live_state
        .get("activeTask")
        .and_then(|value| value.get("status"))
        .and_then(Value::as_str)
        .unwrap_or("pending");
    normalize_runtime_stage_from_status(status)
}

fn normalize_runtime_stage_from_status(status: &str) -> Result<String, ApplicationError> {
    let normalized = status.trim().to_lowercase();
    if normalized.is_empty() {
        return Ok("PLAN".to_string());
    }

    match normalized.as_str() {
        "planning" | "draft" | "planned" | "pending" => Ok("PLAN".to_string()),
        "working" | "in-progress" | "work" => Ok("WORK".to_string()),
        "reviewing" | "review" => Ok("REVIEW".to_string()),
        "done" | "completed" | "compound" | "archived" => Ok("COMPOUND".to_string()),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 runtime task status입니다: {}",
            status
        ))),
    }
}

fn allowed_command_org_levels(
    stage: &str,
    operating_mode: &str,
) -> Result<&'static [&'static str], ApplicationError> {
    match stage {
        "PLAN" => Ok(&COMMAND_LEVELS_PLAN),
        "WORK" => Ok(&COMMAND_LEVELS_WORK),
        "REVIEW" => {
            if operating_mode == OPERATING_MODE_SILICON_VALLEY {
                Ok(&COMMAND_LEVELS_REVIEW_SILICON_VALLEY)
            } else {
                Ok(&COMMAND_LEVELS_REVIEW_GOVERNED)
            }
        }
        "COMPOUND" => Ok(&COMMAND_LEVELS_COMPOUND),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 runtime stage입니다: {}",
            stage
        ))),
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

fn normalize_transition_key(value: &str) -> Result<String, ApplicationError> {
    let normalized = normalize_agent_field(value, "transitionKey")?.to_uppercase();
    let compact = normalized
        .split("->")
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();

    if compact.len() != 2 {
        return Err(ApplicationError::Validation(
            "transitionKey는 FROM->TO 형식이어야 합니다.".to_string(),
        ));
    }

    let from_stage = normalize_stage_name(compact[0])?;
    let to_stage = normalize_stage_name(compact[1])?;
    Ok(build_transition_key(&from_stage, &to_stage))
}

fn normalize_operating_mode(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "operatingMode는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        OPERATING_MODE_GOVERNED | OPERATING_MODE_SILICON_VALLEY => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 operatingMode입니다: {} (지원: {})",
            normalized,
            OPERATING_MODES.join("|")
        ))),
    }
}

fn normalize_risk_level(value: Option<String>) -> Result<String, ApplicationError> {
    let Some(value) = value else {
        return Ok(RISK_LEVEL_UNKNOWN.to_string());
    };

    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Ok(RISK_LEVEL_UNKNOWN.to_string());
    }

    match normalized.as_str() {
        RISK_LEVEL_LOW | RISK_LEVEL_HIGH => Ok(normalized),
        RISK_LEVEL_UNKNOWN => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 riskLevel입니다: {} (지원: {}|{}|{})",
            normalized, RISK_LEVEL_LOW, RISK_LEVEL_HIGH, RISK_LEVEL_UNKNOWN
        ))),
    }
}

async fn read_operating_mode_from_config(paths: &RuntimePaths) -> Result<String, ApplicationError> {
    if !paths.config_path.exists() {
        return Ok(OPERATING_MODE_GOVERNED.to_string());
    }

    let raw = fs::read_to_string(&paths.config_path).await?;
    let parsed = serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| json!({}));
    let from_config = parsed
        .get("operatingMode")
        .and_then(|value| value.as_str())
        .unwrap_or(OPERATING_MODE_GOVERNED);

    match normalize_operating_mode(from_config) {
        Ok(value) => Ok(value),
        Err(_) => Ok(OPERATING_MODE_GOVERNED.to_string()),
    }
}

fn fnv1a64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

async fn read_policy_hash_for_paths(paths: &RuntimePaths) -> Result<String, ApplicationError> {
    let target = runtime_guideline_path_for_paths(paths);
    if !target.exists() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 없습니다: {}",
            target.to_string_lossy()
        )));
    }

    let bytes = fs::read(&target).await?;
    if bytes.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 비어 있습니다: {}",
            target.to_string_lossy()
        )));
    }

    Ok(fnv1a64_hex(&bytes))
}

fn runtime_guideline_path_for_paths(paths: &RuntimePaths) -> PathBuf {
    paths.guideline_path.clone()
}

async fn read_runtime_guideline_content(paths: &RuntimePaths) -> Result<String, ApplicationError> {
    let guideline_path = runtime_guideline_path_for_paths(paths);
    if !guideline_path.exists() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 없습니다: {}",
            guideline_path.to_string_lossy()
        )));
    }

    let content = fs::read_to_string(&guideline_path).await?;
    if content.trim().is_empty() {
        return Err(ApplicationError::Validation(format!(
            "지침 SoT 파일이 비어 있습니다: {}",
            guideline_path.to_string_lossy()
        )));
    }

    Ok(content)
}

fn approval_matrix_section_marker(operating_mode: &str) -> &'static str {
    if operating_mode == OPERATING_MODE_SILICON_VALLEY {
        "### 4-2)"
    } else {
        "### 4-1)"
    }
}

fn normalize_markdown_table_cells(line: &str) -> Vec<String> {
    line.split('|')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.trim_matches('`').trim().to_string())
        .collect()
}

fn extract_required_org_levels(raw: &str) -> Vec<String> {
    let normalized = raw.to_lowercase();
    let mut levels = Vec::new();
    for level in ORG_LEVELS {
        if normalized.contains(level) {
            levels.push(level.to_string());
        }
    }
    levels
}

fn parse_matrix_transition(raw: &str) -> Result<(String, String), ApplicationError> {
    let normalized_key = normalize_transition_key(&raw.replace('`', ""))?;
    let mut parts = normalized_key.split("->");
    let Some(from_stage) = parts.next() else {
        return Err(ApplicationError::Validation(
            "전결 매트릭스 전환 파싱에 실패했습니다.".to_string(),
        ));
    };
    let Some(to_stage) = parts.next() else {
        return Err(ApplicationError::Validation(
            "전결 매트릭스 전환 파싱에 실패했습니다.".to_string(),
        ));
    };
    Ok((from_stage.to_string(), to_stage.to_string()))
}

fn parse_approval_rules_from_guideline(
    content: &str,
    operating_mode: &str,
) -> Result<Vec<ApprovalRuleDef>, ApplicationError> {
    let marker = approval_matrix_section_marker(operating_mode);
    let mut in_section = false;
    let mut parsed = Vec::<ApprovalRuleDef>::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("### ") {
            if in_section {
                break;
            }

            in_section = trimmed.contains(marker);
            continue;
        }

        if !in_section || !trimmed.starts_with('|') {
            continue;
        }

        let cells = normalize_markdown_table_cells(trimmed);
        if cells.len() < 2 {
            continue;
        }

        if cells[0].contains("전환")
            || cells.iter().all(|cell| {
                cell.chars()
                    .all(|ch| ch == '-' || ch == ':' || ch.is_whitespace())
            })
        {
            continue;
        }

        let (from_stage, to_stage) = parse_matrix_transition(&cells[0])?;
        let required_org_levels = extract_required_org_levels(&cells[1]);
        if required_org_levels.is_empty() {
            return Err(ApplicationError::Validation(format!(
                "전결 매트릭스 파싱 실패: 필요 orgLevel을 찾지 못했습니다. row={}",
                trimmed
            )));
        }
        let requires_user_approval = cells.iter().any(|cell| cell.contains("사용자"));

        parsed.push(ApprovalRuleDef {
            from_stage,
            to_stage,
            required_org_levels,
            requires_user_approval,
        });
    }

    if parsed.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "전결 매트릭스 섹션을 찾지 못했습니다: mode={}, marker={}",
            operating_mode, marker
        )));
    }

    let mut by_transition = HashMap::<String, ApprovalRuleDef>::new();
    for rule in parsed {
        let key = build_transition_key(&rule.from_stage, &rule.to_stage);
        if by_transition.contains_key(&key) {
            return Err(ApplicationError::Validation(format!(
                "전결 매트릭스에 중복 전환이 있습니다: {}",
                key
            )));
        }
        by_transition.insert(key, rule);
    }

    let mut ordered = Vec::<ApprovalRuleDef>::new();
    for key in APPROVAL_MATRIX_KEYS {
        let Some(rule) = by_transition.remove(key) else {
            return Err(ApplicationError::Validation(format!(
                "전결 매트릭스에 필수 전환이 누락되었습니다: {}",
                key
            )));
        };
        if key == TRANSITION_COMPOUND_TO_CYCLE_END && !rule.requires_user_approval {
            return Err(ApplicationError::Validation(
                "COMPOUND->CYCLE_END 전환에는 사용자 승인 요구가 포함되어야 합니다.".to_string(),
            ));
        }
        ordered.push(rule);
    }

    Ok(ordered)
}

async fn load_approval_rules(
    paths: &RuntimePaths,
    operating_mode: &str,
) -> Result<Vec<ApprovalRuleDef>, ApplicationError> {
    let guideline = read_runtime_guideline_content(paths).await?;
    parse_approval_rules_from_guideline(&guideline, operating_mode)
}

async fn read_runtime_policy_context(
    paths: &RuntimePaths,
) -> Result<(String, String), ApplicationError> {
    let operating_mode = read_operating_mode_from_config(paths).await?;
    let policy_hash = read_policy_hash_for_paths(paths).await?;
    Ok((operating_mode, policy_hash))
}

async fn has_approved_transition(
    paths: &RuntimePaths,
    work_id: &str,
    operating_mode: &str,
    from_stage: &str,
    to_stage: &str,
    policy_hash: &str,
) -> Result<bool, ApplicationError> {
    let transition_key = build_transition_key(from_stage, to_stage);
    let metrics_path = paths.company_dir.join("logs").join("metrics.ndjson");
    if !metrics_path.exists() {
        return Ok(false);
    }

    let raw = fs::read_to_string(&metrics_path).await?;
    for line in raw.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let is_approval = value
            .get("eventType")
            .and_then(Value::as_str)
            .map(|kind| kind == "approval.validated")
            .unwrap_or(false);
        if !is_approval {
            continue;
        }

        let allowed = value
            .get("allowed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !allowed {
            continue;
        }

        let matched_work_id = value
            .get("workId")
            .and_then(Value::as_str)
            .map(|value| value == work_id)
            .unwrap_or(false);
        if !matched_work_id {
            continue;
        }

        let matched_mode = value
            .get("operatingMode")
            .and_then(Value::as_str)
            .map(|value| value == operating_mode)
            .unwrap_or(false);
        if !matched_mode {
            continue;
        }

        let matched_transition = value
            .get("transitionKey")
            .and_then(Value::as_str)
            .map(|value| value == transition_key)
            .unwrap_or(false);
        if !matched_transition {
            continue;
        }

        let matched_policy_hash = value
            .get("policyHash")
            .and_then(Value::as_str)
            .map(|value| value == policy_hash)
            .unwrap_or(false);
        if !matched_policy_hash {
            continue;
        }

        return Ok(true);
    }

    Ok(false)
}

async fn has_user_approved_transition(
    paths: &RuntimePaths,
    work_id: &str,
    operating_mode: &str,
    transition_key: &str,
    policy_hash: &str,
) -> Result<bool, ApplicationError> {
    let metrics_path = paths.company_dir.join("logs").join("metrics.ndjson");
    if !metrics_path.exists() {
        return Ok(false);
    }

    let raw = fs::read_to_string(&metrics_path).await?;
    for line in raw.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let is_user_approval = value
            .get("eventType")
            .and_then(Value::as_str)
            .map(|kind| kind == "approval.user-confirmed")
            .unwrap_or(false);
        if !is_user_approval {
            continue;
        }

        let approved = value
            .get("approved")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !approved {
            continue;
        }

        let matched_work_id = value
            .get("workId")
            .and_then(Value::as_str)
            .map(|value| value == work_id)
            .unwrap_or(false);
        if !matched_work_id {
            continue;
        }

        let matched_mode = value
            .get("operatingMode")
            .and_then(Value::as_str)
            .map(|value| value == operating_mode)
            .unwrap_or(false);
        if !matched_mode {
            continue;
        }

        let matched_transition = value
            .get("transitionKey")
            .and_then(Value::as_str)
            .map(|value| value == transition_key)
            .unwrap_or(false);
        if !matched_transition {
            continue;
        }

        let matched_policy_hash = value
            .get("policyHash")
            .and_then(Value::as_str)
            .map(|value| value == policy_hash)
            .unwrap_or(false);
        if !matched_policy_hash {
            continue;
        }

        return Ok(true);
    }

    Ok(false)
}

async fn trim_ndjson_file(path: &Path, max_entries: usize) -> Result<(), ApplicationError> {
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

async fn append_metrics_event(
    paths: &RuntimePaths,
    event: Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let metrics_path = paths.company_dir.join("logs").join("metrics.ndjson");
    if let Some(parent) = metrics_path.parent() {
        fs::create_dir_all(parent).await?;
    }

    let encoded = serde_json::to_string(&event)?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&metrics_path)
        .await?;
    file.write_all(encoded.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    trim_ndjson_file(&metrics_path, max_entries).await?;
    Ok(())
}

fn directives_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("tasks").join("directives.json")
}

async fn read_directive_records_for_paths(
    paths: &RuntimePaths,
) -> Result<Vec<DirectiveRecord>, ApplicationError> {
    let path = directives_path(paths);
    if !path.exists() {
        return Ok(vec![]);
    }

    let raw = fs::read_to_string(path).await?;
    let parsed = serde_json::from_str::<Vec<DirectiveRecord>>(&raw).unwrap_or_default();
    Ok(parsed)
}

async fn write_directive_records_for_paths(
    paths: &RuntimePaths,
    directives: &[DirectiveRecord],
) -> Result<(), ApplicationError> {
    let path = directives_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(directives)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

async fn write_tasks_with_merge(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    updates: &[WorkTask],
) -> Result<(), ApplicationError> {
    let current = repository.read_tasks(paths).await?;
    if current.is_empty() {
        repository.write_tasks(paths, updates).await?;
        return Ok(());
    }

    let mut update_by_work_id: HashMap<String, WorkTask> = updates
        .iter()
        .map(|task| (task.work_id.clone(), task.clone()))
        .collect();
    let mut merged = Vec::<WorkTask>::with_capacity(current.len().max(updates.len()));

    for task in current {
        if let Some(updated) = update_by_work_id.remove(&task.work_id) {
            merged.push(updated);
        } else {
            merged.push(task);
        }
    }

    for task in updates {
        if let Some(updated) = update_by_work_id.remove(&task.work_id) {
            merged.push(updated);
        }
    }

    repository.write_tasks(paths, &merged).await?;
    Ok(())
}

fn scaling_policy_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("state").join("capacity-policy.json")
}

fn capacity_controller_state_path(paths: &RuntimePaths) -> PathBuf {
    paths
        .company_dir
        .join("state")
        .join("capacity-controller.json")
}

fn scaling_log_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("logs").join("scaling.ndjson")
}

fn default_scaling_policy(operating_mode: &str) -> RuntimeScalingPolicyItem {
    if operating_mode == OPERATING_MODE_SILICON_VALLEY {
        return RuntimeScalingPolicyItem {
            min_members: 1,
            max_members: 8,
            target_throughput_per_member: 2,
            evaluation_interval_sec: 30,
            cooldown_sec: 300,
        };
    }

    RuntimeScalingPolicyItem {
        min_members: 1,
        max_members: 6,
        target_throughput_per_member: 2,
        evaluation_interval_sec: 60,
        cooldown_sec: 600,
    }
}

async fn read_scaling_policy_for_paths(
    paths: &RuntimePaths,
    operating_mode: &str,
) -> Result<RuntimeScalingPolicyItem, ApplicationError> {
    let path = scaling_policy_path(paths);
    if !path.exists() {
        let default = default_scaling_policy(operating_mode);
        write_scaling_policy_for_paths(paths, &default).await?;
        return Ok(default);
    }

    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<RuntimeScalingPolicyItem>(&raw)
        .unwrap_or_else(|_| default_scaling_policy(operating_mode));
    Ok(parsed)
}

async fn write_scaling_policy_for_paths(
    paths: &RuntimePaths,
    policy: &RuntimeScalingPolicyItem,
) -> Result<(), ApplicationError> {
    let path = scaling_policy_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(policy)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

async fn read_capacity_controller_state_for_paths(
    paths: &RuntimePaths,
) -> Result<CapacityControllerStateFile, ApplicationError> {
    let path = capacity_controller_state_path(paths);
    if !path.exists() {
        let default = CapacityControllerStateFile::default();
        write_capacity_controller_state_for_paths(paths, &default).await?;
        return Ok(default);
    }

    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<CapacityControllerStateFile>(&raw)
        .unwrap_or_else(|_| CapacityControllerStateFile::default());
    Ok(parsed)
}

async fn write_capacity_controller_state_for_paths(
    paths: &RuntimePaths,
    state: &CapacityControllerStateFile,
) -> Result<(), ApplicationError> {
    let path = capacity_controller_state_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(state)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

async fn append_scaling_log_event(
    paths: &RuntimePaths,
    event: Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let path = scaling_log_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string(&event)?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await?;
    file.write_all(encoded.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    trim_ndjson_file(&path, max_entries).await?;
    Ok(())
}

fn normalize_priority(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    match normalized.as_str() {
        "low" | "medium" | "high" => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "priority는 low|medium|high 중 하나여야 합니다: {}",
            value
        ))),
    }
}

fn truncate_with_ellipsis(value: &str, max_len: usize) -> String {
    if value.chars().count() <= max_len {
        return value.to_string();
    }
    let keep = max_len.saturating_sub(3);
    let mut truncated = value.chars().take(keep).collect::<String>();
    truncated.push_str("...");
    truncated
}

fn task_state_bucket(status: &str) -> &'static str {
    match status.trim().to_lowercase().as_str() {
        "pending" | "planning" | "draft" | "planned" => "queue",
        "working" | "work" | "in-progress" | "reviewing" | "review" => "in-progress",
        "done" | "completed" | "compound" | "archived" => "done",
        "paused" => "paused",
        _ => "queue",
    }
}

fn is_done_task_status(status: &str) -> bool {
    task_state_bucket(status) == "done"
}

fn is_paused_task_status(status: &str) -> bool {
    status.trim().to_lowercase() == "paused"
}

fn is_runnable_task_status(status: &str) -> bool {
    matches!(
        status.trim().to_lowercase().as_str(),
        "pending"
            | "planning"
            | "draft"
            | "planned"
            | "working"
            | "work"
            | "in-progress"
            | "reviewing"
            | "review"
    )
    // "paused" 는 명시적으로 제외 — 런타임 루프가 건너뜀
}

fn find_next_runnable_task_index(tasks: &[WorkTask], start_index: usize) -> Option<usize> {
    if tasks.is_empty() {
        return None;
    }

    for index in start_index..tasks.len() {
        if is_runnable_task_status(&tasks[index].status) {
            return Some(index);
        }
    }

    let loop_end = start_index.min(tasks.len());
    for index in 0..loop_end {
        if is_runnable_task_status(&tasks[index].status) {
            return Some(index);
        }
    }

    None
}

fn has_open_readjustment_task(tasks: &[WorkTask], source_work_id: &str) -> bool {
    let marker = format!("[READJUST:{}]", source_work_id);
    tasks
        .iter()
        .any(|task| task.title.contains(&marker) && !is_done_task_status(&task.status))
}

fn work_id_timestamp_suffix() -> String {
    Utc::now().format("%Y%m%d-%H%M%S%3f").to_string()
}

fn next_readjustment_work_id(tasks: &[WorkTask], source_work_id: &str) -> String {
    let base = format!("{}-readjust-{}", source_work_id, work_id_timestamp_suffix());
    if !tasks.iter().any(|task| task.work_id == base) {
        return base;
    }

    let mut index = 2usize;
    loop {
        let candidate = format!("{}-{}", base, index);
        if !tasks.iter().any(|task| task.work_id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn build_readjustment_task(source: &WorkTask, new_work_id: String, reason: &str) -> WorkTask {
    let root_reason = truncate_with_ellipsis(reason, 180);
    let marker = format!("[READJUST:{}]", source.work_id);
    let title = truncate_with_ellipsis(&format!("{} {}", marker, source.title), 120);
    let fallback_due_by = (Utc::now() + chrono::Duration::hours(24)).to_rfc3339();

    WorkTask {
        work_id: new_work_id,
        title,
        dod: vec![
            "기존 blocked work를 직접 보정하지 않고 새 task로 재조정한다.".to_string(),
            "프로젝트 소스 코드(.agentCompany/ 밖) 변경과 검증 결과를 남긴다.".to_string(),
            format!("실패 원인 교정: {}", root_reason),
        ],
        assignee: source.assignee.clone(),
        status: "pending".to_string(),
        directive_id: source.directive_id.clone(),
        risk_level: source.risk_level.clone(),
        due_by: source.due_by.clone().or_else(|| Some(fallback_due_by)),
    }
}

fn normalize_task_risk(task: &WorkTask) -> String {
    task.risk_level
        .as_ref()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| value == RISK_LEVEL_LOW || value == RISK_LEVEL_HIGH)
        .unwrap_or_else(|| RISK_LEVEL_UNKNOWN.to_string())
}

fn compute_capacity_group_stats(
    agents: &[RuntimeUserAgent],
    tasks: &[WorkTask],
    draining_members: &[DrainingMemberState],
) -> HashMap<String, CapacityGroupStats> {
    let reports_to_map = build_effective_reports_to_map(agents);
    let mut group_by_agent = HashMap::<String, String>::new();
    let mut groups = HashMap::<String, CapacityGroupStats>::new();

    for agent in agents {
        let group_id = resolve_group_root_id(&agent.id, &reports_to_map);
        group_by_agent.insert(agent.id.clone(), group_id.clone());
        let entry = groups
            .entry(group_id.clone())
            .or_insert(CapacityGroupStats {
                queue_depth: 0,
                in_progress_work_orders: 0,
                risk_high_count: 0,
                weighted_backlog: 0,
                lead_active: false,
                member_active: 0,
                member_draining: 0,
                chief_agent_id: None,
                lead_agent_ids: vec![],
                member_agent_ids: vec![],
            });

        match agent.org_level.as_str() {
            "chief" => {
                if entry.chief_agent_id.is_none() {
                    entry.chief_agent_id = Some(agent.id.clone());
                }
            }
            "lead" => {
                entry.lead_active = true;
                entry.lead_agent_ids.push(agent.id.clone());
            }
            "member" => {
                entry.member_active += 1;
                entry.member_agent_ids.push(agent.id.clone());
            }
            _ => {}
        }
    }

    let resolved_single_group = if groups.len() == 1 {
        groups.keys().next().cloned()
    } else {
        None
    };

    for task in tasks {
        let matched_assignee = resolve_runtime_agent(agents, &task.assignee)
            .ok()
            .flatten()
            .map(|agent| agent.id.clone());
        let group_id = matched_assignee
            .as_ref()
            .and_then(|agent_id| group_by_agent.get(agent_id))
            .cloned()
            .or_else(|| resolved_single_group.clone());
        let Some(group_id) = group_id else {
            continue;
        };
        let Some(group) = groups.get_mut(group_id.as_str()) else {
            continue;
        };

        let state = task_state_bucket(&task.status);
        let risk_level = normalize_task_risk(task);
        if state == "queue" {
            group.queue_depth += 1;
        }
        if state == "in-progress" {
            group.in_progress_work_orders += 1;
        }
        if state != "done" {
            if risk_level == RISK_LEVEL_HIGH {
                group.risk_high_count += 1;
                group.weighted_backlog += 3;
            } else {
                group.weighted_backlog += 1;
            }
        }
    }

    for draining in draining_members {
        if let Some(group) = groups.get_mut(draining.chief_group_id.as_str()) {
            group.member_draining += 1;
        }
    }

    groups
}

fn first_chief_group_id(agents: &[RuntimeUserAgent]) -> Option<String> {
    let reports_to = build_effective_reports_to_map(agents);
    sorted_agent_refs(agents)
        .into_iter()
        .find(|agent| agent.org_level == "chief")
        .map(|agent| resolve_group_root_id(&agent.id, &reports_to))
}

fn build_scaling_status_response(
    workdir: &str,
    chief_group_id: &str,
    stats: Option<&CapacityGroupStats>,
    controller_state: &CapacityControllerStateFile,
    policy: &RuntimeScalingPolicyItem,
) -> RuntimeScalingStatusResponse {
    if let Some(group) = stats {
        let throughput = std::cmp::max(1, policy.target_throughput_per_member as usize);
        let mut desired = ((group.weighted_backlog as f64) / throughput as f64).ceil() as usize;
        desired = desired.max(policy.min_members as usize);
        desired = desired.min(policy.max_members as usize);
        return RuntimeScalingStatusResponse {
            workdir: workdir.to_string(),
            chief_group_id: chief_group_id.to_string(),
            queue_depth: group.queue_depth,
            in_progress_work_orders: group.in_progress_work_orders,
            risk_high_count: group.risk_high_count,
            lead: RuntimeScalingLeadStatus {
                required: group.risk_high_count > 0
                    || group.in_progress_work_orders >= 2
                    || desired > 0
                    || group.member_active > 0,
                active: group.lead_active,
            },
            members: RuntimeScalingMembersStatus {
                desired,
                active: group.member_active,
                draining: group.member_draining,
            },
            controller_state: controller_state.phase.clone(),
            last_evaluated_at: controller_state.last_evaluated_at.clone(),
        };
    }

    RuntimeScalingStatusResponse {
        workdir: workdir.to_string(),
        chief_group_id: chief_group_id.to_string(),
        queue_depth: 0,
        in_progress_work_orders: 0,
        risk_high_count: 0,
        lead: RuntimeScalingLeadStatus {
            required: false,
            active: false,
        },
        members: RuntimeScalingMembersStatus {
            desired: 0,
            active: 0,
            draining: 0,
        },
        controller_state: controller_state.phase.clone(),
        last_evaluated_at: controller_state.last_evaluated_at.clone(),
    }
}

fn build_reconcile_decisions(
    stats: &CapacityGroupStats,
    policy: &RuntimeScalingPolicyItem,
) -> Vec<PlannedScalingDecision> {
    let mut decisions = Vec::<PlannedScalingDecision>::new();
    let throughput = std::cmp::max(1, policy.target_throughput_per_member as usize);
    let mut desired_member_count =
        ((stats.weighted_backlog as f64) / (throughput as f64)).ceil() as usize;
    desired_member_count = desired_member_count.max(policy.min_members as usize);
    desired_member_count = desired_member_count.min(policy.max_members as usize);
    let required_lead = stats.risk_high_count > 0
        || stats.in_progress_work_orders >= 2
        || stats.queue_depth >= 3
        || desired_member_count > 0
        || stats.member_active > 0;
    if required_lead && !stats.lead_active {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_LEAD.to_string(),
            action: ACTION_ACTIVATE.to_string(),
            delta: 1,
            reason: "lead-required-by-load".to_string(),
        });
    }
    if !required_lead
        && stats.lead_active
        && stats.in_progress_work_orders <= 1
        && stats.risk_high_count == 0
    {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_LEAD.to_string(),
            action: ACTION_DEACTIVATE.to_string(),
            delta: 1,
            reason: "lead-idle-deactivate".to_string(),
        });
    }

    if desired_member_count > stats.member_active {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_MEMBER.to_string(),
            action: ACTION_UP.to_string(),
            delta: (desired_member_count - stats.member_active).min(1),
            reason: "weighted-backlog-over-target".to_string(),
        });
    } else if desired_member_count < stats.member_active && stats.risk_high_count == 0 {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_MEMBER.to_string(),
            action: ACTION_DOWN.to_string(),
            delta: (stats.member_active - desired_member_count).min(1),
            reason: "idle-capacity-drain".to_string(),
        });
    }

    decisions
}

fn choose_parent_for_new_member(
    chief_group_id: &str,
    agents: &[RuntimeUserAgent],
) -> Option<String> {
    let reports_to = build_effective_reports_to_map(agents);
    // lead가 있으면 lead에게, 없으면 chief에게 직접 보고하도록 한다.
    // (lead 없는 소규모 팀에서 스케일 아웃이 막히는 문제 방지)
    find_first_agent(agents, |agent| {
        agent.org_level == "lead" && resolve_group_root_id(&agent.id, &reports_to) == chief_group_id
    })
    .or_else(|| find_first_agent(agents, |agent| agent.id == chief_group_id))
    .map(|agent| agent.id.clone())
}

fn resolve_scaling_apply_event_type(applied: &[RuntimeScalingDecisionItem]) -> &'static str {
    if applied.is_empty() {
        return "scaling.evaluated";
    }

    if applied
        .iter()
        .any(|decision| decision.role_type == ROLE_TYPE_LEAD && decision.action == ACTION_ACTIVATE)
    {
        return "lead.activated";
    }
    if applied.iter().any(|decision| {
        decision.role_type == ROLE_TYPE_LEAD && decision.action == ACTION_DEACTIVATE
    }) {
        return "lead.deactivated";
    }
    if applied.iter().any(|decision| decision.action == ACTION_UP) {
        return "scaling.up";
    }
    if applied
        .iter()
        .any(|decision| decision.action == ACTION_DOWN)
    {
        return "scaling.down";
    }
    "scaling.evaluated"
}

#[allow(clippy::too_many_arguments)]
async fn append_auto_approval_events(
    paths: &RuntimePaths,
    workdir: &str,
    directive_id: &str,
    work_id: &str,
    operating_mode: &str,
    risk_level: &str,
    policy_hash: &str,
    chief_agent_id: &str,
    ceo_actor: &str,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let now = Utc::now().to_rfc3339();
    let transitions = [
        ("PLAN", "WORK"),
        ("WORK", "REVIEW"),
        ("REVIEW", "COMPOUND"),
        ("COMPOUND", "CYCLE_END"),
    ];

    for (from_stage, to_stage) in transitions {
        let transition_key = build_transition_key(from_stage, to_stage);
        append_metrics_event(
            paths,
            json!({
                "eventType": "approval.validated",
                "timestamp": now,
                "workdir": workdir,
                "directiveId": directive_id,
                "workId": work_id,
                "operatingMode": operating_mode,
                "riskLevel": risk_level,
                "policyHash": policy_hash,
                "transitionKey": transition_key,
                "fromStage": from_stage,
                "toStage": to_stage,
                "requiredOrgLevels": ["chief"],
                "requiresUserApproval": from_stage == "COMPOUND" && to_stage == "CYCLE_END",
                "allowed": true,
                "approver": {
                    "agentId": chief_agent_id,
                    "displayName": "auto-chief",
                    "orgLevel": "chief",
                    "roleName": "strategy-chief",
                },
                "reason": "directive auto-route approval",
            }),
            max_entries,
        )
        .await?;
    }

    append_metrics_event(
        paths,
        json!({
            "eventType": "approval.user-confirmed",
            "timestamp": Utc::now().to_rfc3339(),
            "workdir": workdir,
            "directiveId": directive_id,
            "workId": work_id,
            "operatingMode": operating_mode,
            "riskLevel": risk_level,
            "policyHash": policy_hash,
            "transitionKey": TRANSITION_COMPOUND_TO_CYCLE_END,
            "approved": true,
            "actor": ceo_actor,
            "note": "directive auto cycle",
        }),
        max_entries,
    )
    .await?;

    Ok(())
}

fn find_approval_rule<'a>(
    rules: &'a [ApprovalRuleDef],
    from_stage: &str,
    to_stage: &str,
) -> Option<&'a ApprovalRuleDef> {
    rules
        .iter()
        .find(|rule| rule.from_stage == from_stage && rule.to_stage == to_stage)
}

fn build_approval_rules(rules: &[ApprovalRuleDef]) -> Vec<RuntimeApprovalRuleItem> {
    rules
        .iter()
        .map(|rule| RuntimeApprovalRuleItem {
            from_stage: rule.from_stage.clone(),
            to_stage: rule.to_stage.clone(),
            transition_key: build_transition_key(&rule.from_stage, &rule.to_stage),
            required_org_levels: rule
                .required_org_levels
                .iter()
                .map(|level| level.to_string())
                .collect(),
            requires_user_approval: rule.requires_user_approval,
        })
        .collect()
}

async fn ensure_mode_change_cycle_boundary(
    repository: &dyn RuntimeRepository,
    paths: &RuntimePaths,
) -> Result<(), ApplicationError> {
    let tasks = repository.read_tasks(paths).await?;
    let non_pending: Vec<String> = tasks
        .iter()
        .filter(|task| !task.status.trim().eq_ignore_ascii_case("pending"))
        .take(5)
        .map(|task| format!("{}({})", task.work_id, task.status))
        .collect();

    if !non_pending.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "모드 전환은 새 사이클 시작 시점에만 가능합니다. pending이 아닌 작업: {}",
            non_pending.join(", ")
        )));
    }

    Ok(())
}

fn resolve_runtime_agent<'a>(
    agents: &'a [RuntimeUserAgent],
    value: &str,
) -> Result<Option<&'a RuntimeUserAgent>, ApplicationError> {
    let needle = value.trim();
    if needle.is_empty() {
        return Ok(None);
    }

    let id_matches: Vec<&RuntimeUserAgent> = agents
        .iter()
        .filter(|agent| agent.id.eq_ignore_ascii_case(needle))
        .collect();
    if id_matches.len() > 1 {
        return Err(ApplicationError::Validation(format!(
            "agent 식별이 모호합니다(id 중복): {}",
            needle
        )));
    }
    if let Some(agent) = id_matches.first() {
        return Ok(Some(*agent));
    }

    let mut alias_matches: Vec<&RuntimeUserAgent> = Vec::new();
    let mut seen_ids: HashSet<&str> = HashSet::new();
    for agent in agents.iter().filter(|agent| {
        agent.role_name.eq_ignore_ascii_case(needle)
            || agent.display_name.eq_ignore_ascii_case(needle)
    }) {
        if seen_ids.insert(agent.id.as_str()) {
            alias_matches.push(agent);
        }
    }

    if alias_matches.is_empty() {
        return Ok(None);
    }
    if alias_matches.len() > 1 {
        let candidates = alias_matches
            .iter()
            .map(|agent| format!("{}({}/{})", agent.id, agent.display_name, agent.role_name))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(ApplicationError::Validation(format!(
            "agent 식별이 모호합니다: {} (candidates: {})",
            needle, candidates
        )));
    }

    Ok(alias_matches.first().copied())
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

fn normalize_optional_string(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

// AGENTS.md 7-2: Chief/Lead/Member별로 검색 도메인과 Top-K가 다르다
fn rag_top_k_for_role(role: &str) -> &'static str {
    match role {
        "chief" => "5",
        "lead" => "3",
        "member" => "2",
        _ => "3",
    }
}

fn normalize_optional_agent_reference(
    value: Option<String>,
    field: &str,
) -> Result<Option<String>, ApplicationError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    Ok(Some(normalize_agent_field(trimmed, field)?))
}

fn can_report_to(org_level: &str, parent_org_level: &str) -> bool {
    match org_level {
        "chief" => false,
        "lead" => parent_org_level == "chief",
        // lead가 없는 소규모 팀에서는 member가 chief에게 직접 보고할 수 있다
        "member" => parent_org_level == "lead" || parent_org_level == "chief",
        _ => false,
    }
}

fn default_parent_for_org_level(
    agents: &[RuntimeUserAgent],
    agent_id: &str,
    org_level: &str,
) -> Option<String> {
    match org_level {
        "lead" => sorted_agent_refs(agents)
            .into_iter()
            .find(|agent| agent.org_level == "chief" && agent.id != agent_id)
            .map(|agent| agent.id.clone()),
        "member" => sorted_agent_refs(agents)
            .into_iter()
            .find(|agent| agent.org_level == "lead" && agent.id != agent_id)
            .map(|agent| agent.id.clone()),
        _ => None,
    }
}

fn to_kebab_case(value: &str) -> String {
    let mut slug = String::new();
    let mut prev_hyphen = false;

    for ch in value.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_hyphen = false;
            continue;
        }

        if !prev_hyphen {
            slug.push('-');
            prev_hyphen = true;
        }
    }

    slug.trim_matches('-').to_string()
}

fn to_kebab_or_hash(value: &str, prefix: &str) -> String {
    let slug = to_kebab_case(value);
    if !slug.is_empty() {
        return slug;
    }

    let hash = fnv1a64_hex(value.as_bytes());
    let short = hash.chars().take(8).collect::<String>();
    format!("{prefix}-{short}")
}

fn persona_doc_relative_path(agent: &RuntimeUserAgent) -> String {
    let slug = to_kebab_or_hash(&agent.display_name, "persona");
    format!(
        "{}/{}/{}.md",
        AGENT_DOCS_DOMAIN, AGENT_DOCS_SUBDOMAIN_PERSONAS, slug
    )
}

fn role_doc_relative_path(agent: &RuntimeUserAgent) -> String {
    let slug = to_kebab_or_hash(&agent.role_name, "role");
    format!(
        "{}/{}/{}.md",
        AGENT_DOCS_DOMAIN, AGENT_DOCS_SUBDOMAIN_ROLES, slug
    )
}

fn render_persona_doc(agent: &RuntimeUserAgent) -> String {
    let default_tone = match agent.org_level.as_str() {
        "chief" => "전략적이고 리스크 중심의 의사결정 커뮤니케이션",
        "lead" => "명확한 위임/조율 중심의 실행 커뮤니케이션",
        _ => "간결하고 결과 중심의 구현 커뮤니케이션",
    };
    let tone = agent
        .tone
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(default_tone);

    let (default_strengths, default_limitations) = match agent.org_level.as_str() {
        "chief" => (
            "방향성 정렬, 우선순위 결정, 리스크 통제",
            "세부 구현은 lead/member 위임 필요",
        ),
        "lead" => (
            "작업 분해, 핸드오프 관리, 팀 조율",
            "최종 정책 승인 권한은 chief 의존",
        ),
        _ => (
            "빠른 실행, 구체적 검증, 이슈 에스컬레이션",
            "전략 결정 및 승인 권한은 상위 조직 의존",
        ),
    };
    let strengths_line = if agent.strengths.is_empty() {
        default_strengths.to_string()
    } else {
        agent.strengths.join(", ")
    };
    let limitations_line = if agent.limitations.is_empty() {
        default_limitations.to_string()
    } else {
        agent.limitations.join(", ")
    };

    let default_kpis =
        "- Task throughput per cycle\n- DoD completion rate\n- Handoff latency reduction";
    let kpis_block = if agent.primary_kpis.is_empty() {
        default_kpis.to_string()
    } else {
        agent
            .primary_kpis
            .iter()
            .map(|kpi| format!("- {kpi}"))
            .collect::<Vec<_>>()
            .join("\n")
    };

    format!(
        "# {display_name}\n\n## Agent Type\n`{agent_type}`\n\n## Display Name\n{display_name}\n\n## Persona Summary\n{persona_summary}\n\n## Tone / Communication Style\n{tone}\n\n## Strengths\n{strengths_line}\n\n## Limitations\n{limitations_line}\n\n## Primary KPIs\n{kpis_block}\n",
        display_name = agent.display_name,
        agent_type = agent.r#type,
        persona_summary = agent.persona_summary,
        tone = tone,
        strengths_line = strengths_line,
        limitations_line = limitations_line,
        kpis_block = kpis_block,
    )
}

fn render_role_doc(agent: &RuntimeUserAgent) -> String {
    let (responsibilities, decision_scope, io_contract, handoff_rules) = match agent
        .org_level
        .as_str()
    {
        "chief" => (
            "CEO 지시를 해석해 PLAN/WORK/REVIEW 흐름으로 위임하고 리스크를 통제한다.",
            "조직 단위 우선순위, 승인 경계, 최종 책임 결정.",
            "Input: CEO directive, runtime policy. Output: 위임 계획, 승인/보류 결정, 최종 리뷰 결과.",
            "Chief -> Lead로 작업을 위임하고, REVIEW/COMPOUND 결과를 CEO에 보고한다.",
        ),
        "lead" => (
            "Chief 지시를 팀 실행 단위로 분해하고 member 실행을 조율한다.",
            "작업 분해, 일정/품질 조정, member 작업 재할당.",
            "Input: Chief directive, task backlog. Output: 실행 계획, 중간 점검, 리뷰 제출.",
            "Lead -> Member로 실행 지시, Member -> Lead 보고를 받아 REVIEW로 넘긴다.",
        ),
        _ => (
            "할당된 작업을 구현하고 증거(DoD)를 남긴다.",
            "구현 방식 선택, 테스트/검증 수행, 이슈 즉시 에스컬레이션.",
            "Input: Lead 작업 지시, DoD. Output: 구현 결과, 검증 로그, 리스크 보고.",
            "Member는 Lead에게만 보고하고, 완료 기준 충족 시 REVIEW 요청한다.",
        ),
    };

    format!(
        "# {role_name}\n\n## Role Name\n{role_name}\n\n## Responsibilities\n{responsibilities}\n\n## Decision Scope\n{decision_scope}\n\n## Input / Output Contract\n{io_contract}\n\n## Handoff Rules\n{handoff_rules}\n\n## Runtime Goal Mapping\n{primary_goal}\n",
        role_name = agent.role_name,
        responsibilities = responsibilities,
        decision_scope = decision_scope,
        io_contract = io_contract,
        handoff_rules = handoff_rules,
        primary_goal = agent.primary_goal,
    )
}

async fn write_text_if_changed(path: &Path, content: &str) -> Result<bool, ApplicationError> {
    if path.exists() {
        let current = fs::read_to_string(path).await?;
        if current == content {
            return Ok(false);
        }
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::write(path, content).await?;
    Ok(true)
}

async fn ensure_index_manifest_entry(
    manifest_path: &Path,
    entry_id: &str,
    subdomain: &str,
    relative_path: &str,
    tags: &[String],
) -> Result<bool, ApplicationError> {
    if !manifest_path.exists() {
        return Ok(false);
    }

    let raw = fs::read_to_string(manifest_path).await?;
    let path_value = format!("knowledge-base/{relative_path}");
    let path_marker = format!("path: \"{path_value}\"");
    if raw.contains(&path_marker) {
        return Ok(false);
    }

    let tags_line = tags
        .iter()
        .map(|tag| format!("\"{}\"", tag))
        .collect::<Vec<_>>()
        .join(", ");
    let entry = format!(
        "  - id: \"{entry_id}\"\n    domain: \"{AGENT_DOCS_DOMAIN}\"\n    subdomain: \"{subdomain}\"\n    path: \"{path_value}\"\n    tags: [{tags_line}]"
    );

    let next = if let Some(index) = raw.find(AGENT_DOCS_MANIFEST_STATS_MARKER) {
        let head = raw[..index].trim_end_matches('\n');
        let tail = &raw[index..];
        format!("{head}\n\n{entry}\n{tail}")
    } else {
        let head = raw.trim_end_matches('\n');
        format!("{head}\n\n{entry}\n")
    };

    fs::write(manifest_path, next).await?;
    Ok(true)
}

async fn sync_agent_knowledge_docs(
    paths: &RuntimePaths,
    agent: &RuntimeUserAgent,
) -> Result<bool, ApplicationError> {
    let docs_root = paths.company_dir.join("knowledge-base");
    let persona_relative = persona_doc_relative_path(agent);
    let role_relative = role_doc_relative_path(agent);
    let persona_path = docs_root.join(&persona_relative);
    let role_path = docs_root.join(&role_relative);

    let mut changed = false;
    changed |= write_text_if_changed(&persona_path, &render_persona_doc(agent)).await?;
    changed |= write_text_if_changed(&role_path, &render_role_doc(agent)).await?;

    let manifest_path = docs_root.join("_rag-config").join("index-manifest.yaml");
    let persona_slug = to_kebab_or_hash(&agent.display_name, "persona");
    let role_slug = to_kebab_or_hash(&agent.role_name, "role");
    let persona_tags = vec![
        "persona".to_string(),
        to_kebab_or_hash(&agent.r#type, "type"),
        agent.org_level.clone(),
        "auto-generated".to_string(),
    ];
    let role_tags = vec![
        "role".to_string(),
        role_slug.clone(),
        agent.org_level.clone(),
        "auto-generated".to_string(),
    ];

    changed |= ensure_index_manifest_entry(
        &manifest_path,
        &format!("persona-{persona_slug}"),
        AGENT_DOCS_SUBDOMAIN_PERSONAS,
        &persona_relative,
        &persona_tags,
    )
    .await?;
    changed |= ensure_index_manifest_entry(
        &manifest_path,
        &format!("role-{role_slug}"),
        AGENT_DOCS_SUBDOMAIN_ROLES,
        &role_relative,
        &role_tags,
    )
    .await?;

    Ok(changed)
}

fn validate_agent_topology(agents: &[RuntimeUserAgent]) -> Result<(), ApplicationError> {
    let by_id: HashMap<&str, &RuntimeUserAgent> = agents
        .iter()
        .map(|agent| (agent.id.as_str(), agent))
        .collect();

    for agent in agents {
        if agent.org_level == "chief" && agent.reports_to.is_some() {
            return Err(ApplicationError::Validation(format!(
                "chief 레벨 에이전트는 reportsTo를 가질 수 없습니다: {}",
                agent.display_name
            )));
        }
        if agent.org_level != "chief" && agent.reports_to.is_none() {
            return Err(ApplicationError::Validation(format!(
                "{}(orgLevel={})는 reportsTo가 필수입니다.",
                agent.display_name, agent.org_level
            )));
        }

        let Some(parent_id) = agent.reports_to.as_deref() else {
            continue;
        };
        if parent_id == agent.id {
            return Err(ApplicationError::Validation(format!(
                "자기 자신을 reportsTo로 지정할 수 없습니다: {}",
                agent.display_name
            )));
        }

        let Some(parent) = by_id.get(parent_id).copied() else {
            return Err(ApplicationError::Validation(format!(
                "reportsTo 대상 에이전트를 찾을 수 없습니다: {}",
                parent_id
            )));
        };

        if !can_report_to(agent.org_level.as_str(), parent.org_level.as_str()) {
            return Err(ApplicationError::Validation(format!(
                "{}(orgLevel={})는 {}(orgLevel={}) 아래에 배치할 수 없습니다.",
                agent.display_name, agent.org_level, parent.display_name, parent.org_level
            )));
        }
    }

    for agent in agents {
        let mut visited = HashSet::new();
        let mut cursor = Some(agent.id.as_str());
        while let Some(current_id) = cursor {
            if !visited.insert(current_id.to_string()) {
                return Err(ApplicationError::Validation(format!(
                    "보고 체인에 순환이 있습니다: {}",
                    agent.display_name
                )));
            }
            cursor = by_id
                .get(current_id)
                .and_then(|current| current.reports_to.as_deref());
        }
    }

    Ok(())
}

fn normalize_message_channel(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "channel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        CHANNEL_PLAN | CHANNEL_WORK | CHANNEL_REVIEW | CHANNEL_RISK => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 channel입니다: {}",
            value
        ))),
    }
}

fn normalize_required_risk_level(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "riskLevel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        RISK_LEVEL_LOW | RISK_LEVEL_HIGH => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 riskLevel입니다: {} (지원: {}|{})",
            value, RISK_LEVEL_LOW, RISK_LEVEL_HIGH
        ))),
    }
}

fn normalize_due_by(value: &str) -> Result<String, ApplicationError> {
    let normalized = normalize_agent_field(value, "dueBy")?;
    let parsed = chrono::DateTime::parse_from_rfc3339(&normalized).map_err(|_| {
        ApplicationError::Validation("dueBy는 RFC3339 UTC 형식이어야 합니다.".to_string())
    })?;

    Ok(parsed.with_timezone(&Utc).to_rfc3339())
}

fn normalize_optional_note(value: Option<String>) -> Result<Option<String>, ApplicationError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 500 {
        return Err(ApplicationError::Validation(
            "note는 최대 500자까지 허용됩니다.".to_string(),
        ));
    }

    Ok(Some(trimmed.to_string()))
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
    find_binary_in_path(binary).is_some()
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
    execution_settings: &RuntimeExecutionSettings,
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

        let mut with_extra = parsed;
        append_provider_extra_args(provider_binary, execution_settings, &mut with_extra)?;
        return Ok(with_extra);
    }

    if provider_binary == "codex" {
        let mut args = vec!["exec".to_string(), trimmed.to_string()];
        append_provider_extra_args(provider_binary, execution_settings, &mut args)?;
        return Ok(args);
    }

    let mut args = vec![trimmed.to_string()];
    append_provider_extra_args(provider_binary, execution_settings, &mut args)?;
    Ok(args)
}

fn provider_extra_args_from_settings<'a>(
    provider_binary: &str,
    settings: &'a RuntimeExecutionSettings,
) -> Option<&'a str> {
    match provider_binary {
        "codex" => Some(settings.codex_extra_args.as_str()),
        "claude" => Some(settings.claude_extra_args.as_str()),
        "gemini" => Some(settings.gemini_extra_args.as_str()),
        _ => None,
    }
}

fn append_provider_extra_args(
    provider_binary: &str,
    settings: &RuntimeExecutionSettings,
    args: &mut Vec<String>,
) -> Result<(), ApplicationError> {
    let Some(raw_extra_args) = provider_extra_args_from_settings(provider_binary, settings) else {
        return Ok(());
    };

    let trimmed = raw_extra_args.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let parsed = shlex::split(trimmed).ok_or_else(|| {
        ApplicationError::Validation(format!(
            "provider extra args 파싱 실패({provider_binary}): 따옴표/공백 구문을 확인해 주세요."
        ))
    })?;

    if parsed.is_empty() {
        return Ok(());
    }

    if provider_binary == "codex" && args.first().is_some_and(|arg| arg == "exec") {
        args.splice(1..1, parsed);
        return Ok(());
    }

    args.splice(0..0, parsed);
    Ok(())
}

fn resolve_cli_timeout_ms(settings: &RuntimeExecutionSettings) -> u64 {
    settings.cli_timeout_ms.max(1_000)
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

fn is_truthy_env_value(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "enabled"
    )
}

fn is_runtime_auto_execute_enabled() -> bool {
    match env::var("AGENT_COMPANY_RUNTIME_AUTO_EXECUTE") {
        Ok(value) => is_truthy_env_value(&value),
        Err(_) => true,
    }
}

fn default_auto_execute_stage(stage: &str) -> bool {
    matches!(stage, "PLAN" | "WORK" | "REVIEW" | "COMPOUND")
}

fn is_stage_selected_by_env(stage: &str, raw_config: &str) -> bool {
    raw_config
        .split(',')
        .map(|token| token.trim().to_uppercase())
        .filter(|token| !token.is_empty())
        .any(|token| token == stage)
}

fn should_auto_execute_stage(stage: &str) -> bool {
    if !is_runtime_auto_execute_enabled() {
        return false;
    }

    let normalized_stage = stage.trim().to_uppercase();
    if normalized_stage.is_empty() {
        return false;
    }

    if let Ok(raw_config) = env::var("AGENT_COMPANY_RUNTIME_AUTO_EXECUTE_STAGES") {
        if raw_config.trim().is_empty() {
            return default_auto_execute_stage(&normalized_stage);
        }
        return is_stage_selected_by_env(&normalized_stage, &raw_config);
    }

    default_auto_execute_stage(&normalized_stage)
}

fn stage_collaboration_instruction(stage: &str) -> &'static str {
    match stage {
        "PLAN" => {
            "Chief가 목표/DoD를 확정하고 Lead에게 실행 계획을 위임한다. 위임 근거와 책임자를 명시한다."
        }
        "WORK" => {
            "Lead가 Member 작업을 조율하고, Member 결과를 통합해 검증 가능한 실행 결과를 남긴다."
        }
        "REVIEW" => {
            "Lead/Chief가 실행 증빙을 교차 검토하고 회귀/리스크를 판단해 승인 또는 추가 작업을 결정한다."
        }
        "COMPOUND" => {
            "Chief가 리뷰 결과를 통합해 CEO 보고용 최종 결과를 확정하고 후속 액션을 정리한다."
        }
        _ => "조직 체계(chief -> lead -> member)를 유지하며 실행/검증/보고를 기록한다.",
    }
}

fn stage_required_outputs(stage: &str) -> &'static str {
    match stage {
        "PLAN" => "- chief-brief.md\n- execution-plan.md",
        "WORK" => "- lead-member-execution.md\n- verification-log.md",
        "REVIEW" => "- review-report.md\n- risk-register.md",
        "COMPOUND" => "- final-integration.md\n- output.md",
        _ => "- output.md",
    }
}

fn normalize_git_status_path(line: &str) -> Option<String> {
    let trimmed = line.trim_end();
    if trimmed.len() < 4 {
        return None;
    }

    let mut candidate = trimmed[3..].trim();
    if candidate.is_empty() {
        return None;
    }

    if let Some((_, renamed_to)) = candidate.rsplit_once(" -> ") {
        candidate = renamed_to.trim();
    }

    let normalized = candidate.trim_matches('"').trim();
    if normalized.is_empty() {
        return None;
    }

    Some(normalized.to_string())
}

async fn read_git_changed_paths(workdir: &Path) -> Option<HashSet<String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("status")
        .arg("--porcelain")
        .arg("--untracked-files=all")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let mut paths = HashSet::new();
    for line in raw.lines() {
        let Some(path) = normalize_git_status_path(line) else {
            continue;
        };
        paths.insert(path);
    }

    Some(paths)
}

fn is_runtime_internal_mutation_path(path: &str) -> bool {
    path.starts_with(".agentCompany/state/")
        || path.starts_with(".agentCompany/logs/")
        || path.starts_with(".agentCompany/tasks/")
}

fn is_work_output_artifact_path(path: &str, work_id: &str) -> bool {
    path.starts_with(&format!(".agentCompany/work/{}/", work_id))
}

fn classify_new_work_changes(
    before: &HashSet<String>,
    after: &HashSet<String>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut source_paths = Vec::new();
    let mut artifact_paths = Vec::new();
    let mut runtime_internal_paths = Vec::new();

    for path in after.difference(before) {
        if is_runtime_internal_mutation_path(path) {
            runtime_internal_paths.push(path.clone());
            continue;
        }

        if is_work_output_artifact_path(path, work_id) {
            artifact_paths.push(path.clone());
            continue;
        }

        if path.starts_with(".agentCompany/") {
            continue;
        }

        source_paths.push(path.clone());
    }

    source_paths.sort();
    artifact_paths.sort();
    runtime_internal_paths.sort();
    (source_paths, artifact_paths, runtime_internal_paths)
}

fn summarize_paths(paths: &[String], max_items: usize) -> String {
    if paths.is_empty() {
        return "-".to_string();
    }

    let shown = paths
        .iter()
        .take(max_items)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if paths.len() <= max_items {
        return shown;
    }

    format!("{shown} ... (+{} more)", paths.len() - max_items)
}

fn stage_history_subdirectory(stage: &str) -> Option<&'static str> {
    match stage {
        "PLAN" => Some("plans"),
        "WORK" | "COMPOUND" => Some("solutions"),
        "REVIEW" => Some("reviews"),
        _ => None,
    }
}

fn yaml_quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

async fn list_output_artifact_files(output_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut pending_dirs = vec![output_dir.to_path_buf()];

    while let Some(current_dir) = pending_dirs.pop() {
        let mut entries = match fs::read_dir(&current_dir).await {
            Ok(value) => value,
            Err(_) => continue,
        };

        loop {
            let next = match entries.next_entry().await {
                Ok(value) => value,
                Err(_) => break,
            };
            let Some(entry) = next else {
                break;
            };
            let path = entry.path();
            let file_type = match entry.file_type().await {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                pending_dirs.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            if let Ok(relative) = path.strip_prefix(output_dir) {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    files.sort();
    files
}

async fn archive_stage_record_to_history(
    workdir: &Path,
    task: &WorkTask,
    stage: &str,
    selected_agents: &[RuntimeUserAgent],
    operating_mode: &str,
    policy_hash: &str,
) -> Result<Option<PathBuf>, ApplicationError> {
    let Some(history_subdir) = stage_history_subdirectory(stage) else {
        return Ok(None);
    };

    let stage_lower = stage.to_lowercase();
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let timestamp_slug = now.format("%Y%m%d-%H%M%S%3f").to_string();
    let history_root = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join(history_subdir);
    fs::create_dir_all(&history_root).await?;

    let file_name = format!("{}-{}-{}.md", timestamp_slug, task.work_id, stage_lower);
    let history_path = history_root.join(file_name);

    let author = if selected_agents.len() == 1 {
        selected_agents[0].id.clone()
    } else if selected_agents.is_empty() {
        "system".to_string()
    } else {
        "multi-agent".to_string()
    };
    let operating_mode_tag = operating_mode.trim().to_lowercase();

    let mut markdown = String::new();
    markdown.push_str("---\n");
    markdown.push_str(&format!("date: {}\n", yaml_quoted(&date)));
    markdown.push_str(&format!("author: {}\n", yaml_quoted(&author)));
    markdown.push_str(&format!("cycle: {}\n", yaml_quoted(stage)));
    markdown.push_str(&format!("goal_id: {}\n", yaml_quoted(&task.work_id)));
    markdown.push_str("status: \"completed\"\n");
    markdown.push_str("tags:\n");
    markdown.push_str("  - \"runtime-auto-archive\"\n");
    markdown.push_str(&format!("  - {}\n", yaml_quoted(&stage_lower)));
    markdown.push_str(&format!("  - {}\n", yaml_quoted(&operating_mode_tag)));
    markdown.push_str("---\n\n");

    markdown.push_str(&format!(
        "# {} {} 기록\n\n",
        task.work_id,
        stage.trim().to_uppercase()
    ));
    markdown.push_str(&format!(
        "- taskTitle: {}\n",
        task.title.replace('\n', " ").trim()
    ));
    markdown.push_str(&format!("- riskLevel: {}\n", normalize_task_risk(task)));
    markdown.push_str(&format!("- operatingMode: {}\n", operating_mode));
    markdown.push_str(&format!("- policyHash: {}\n", policy_hash));
    markdown.push_str(&format!("- archivedAt: {}\n\n", now.to_rfc3339()));

    if selected_agents.is_empty() {
        markdown.push_str("## Agents\n\n- system\n\n");
    } else {
        markdown.push_str("## Agents\n\n");
        for agent in selected_agents {
            markdown.push_str(&format!("- `{}` ({})\n", agent.id, agent.org_level));
        }
        markdown.push('\n');
    }

    let mut wrote_agent_artifacts = false;
    for agent in selected_agents {
        let output_dir = workdir
            .join(".agentCompany")
            .join("work")
            .join(&task.work_id)
            .join(stage_lower.as_str())
            .join(&agent.id);
        if !output_dir.exists() {
            continue;
        }
        wrote_agent_artifacts = true;

        markdown.push_str(&format!("## Artifact `{}`\n\n", agent.id));

        let artifact_files = list_output_artifact_files(&output_dir).await;
        if artifact_files.is_empty() {
            markdown.push_str("- files: (none)\n\n");
        } else {
            markdown.push_str("### Files\n\n");
            for file in artifact_files {
                markdown.push_str(&format!("- `{}`\n", file));
            }
            markdown.push('\n');
        }

        let output_path = output_dir.join("output.md");
        let output_excerpt = match fs::read_to_string(&output_path).await {
            Ok(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(truncate_with_ellipsis(
                        trimmed,
                        HISTORY_OUTPUT_EXCERPT_MAX_CHARS,
                    ))
                }
            }
            Err(_) => None,
        };
        if let Some(text) = output_excerpt {
            markdown.push_str("### output.md (excerpt)\n\n");
            markdown.push_str("```text\n");
            markdown.push_str(&text);
            if !text.ends_with('\n') {
                markdown.push('\n');
            }
            markdown.push_str("```\n\n");
        } else {
            markdown.push_str("### output.md\n\n- not found or empty\n\n");
        }
    }

    if !wrote_agent_artifacts {
        markdown.push_str("## Artifacts\n\n- outputDir artifact not found for this stage.\n");
    }

    fs::write(&history_path, markdown).await?;
    Ok(Some(history_path))
}

/// work_id에 해당하는 모든 history 파일(plans/solutions/reviews)을 수집한다.
async fn collect_history_files_for_work(workdir: &Path, work_id: &str) -> Vec<(String, String)> {
    let history_root = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history");

    let subdirs = ["plans", "solutions", "reviews"];
    let mut result = Vec::new();

    for subdir in &subdirs {
        let dir = history_root.join(subdir);
        if !dir.exists() {
            continue;
        }

        let mut entries = match fs::read_dir(&dir).await {
            Ok(e) => e,
            Err(_) => continue,
        };

        loop {
            let entry = match entries.next_entry().await {
                Ok(Some(e)) => e,
                _ => break,
            };
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !file_name.ends_with(".md") || file_name == "README.md" {
                continue;
            }
            if !file_name.contains(work_id) {
                continue;
            }
            if let Ok(content) = fs::read_to_string(entry.path()).await {
                result.push((file_name, content));
            }
        }
    }

    result.sort_by(|a, b| a.0.cmp(&b.0));
    result
}

/// ANTHROPIC_API_KEY 가 없을 때 사용하는 템플릿 기반 요약본을 생성한다.
fn build_template_summary(
    work_id: &str,
    task_title: &str,
    history_files: &[(String, String)],
) -> String {
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();

    let mut md = String::new();
    md.push_str("---\n");
    md.push_str(&format!("date: \"{}\"\n", date));
    md.push_str(&format!("work_id: \"{}\"\n", work_id));
    md.push_str(&format!("title: {}\n", yaml_quoted(task_title)));
    md.push_str("tags:\n  - cycle-summary\n  - template\n---\n\n");
    md.push_str(&format!("# Cycle Summary: {}\n\n", task_title));
    md.push_str(&format!(
        "**work_id**: `{}`  \n**date**: {}  \n\n",
        work_id, date
    ));

    for (name, content) in history_files {
        md.push_str(&format!("## {}\n\n", name));
        // YAML 헤더(---)를 제거하고 본문만 추출
        let body = if content.starts_with("---") {
            content.splitn(3, "---").nth(2).unwrap_or("").trim()
        } else {
            content.trim()
        };
        let excerpt = if body.len() > 600 { &body[..600] } else { body };
        md.push_str(excerpt);
        md.push_str("\n\n");
    }

    md
}

/// Claude API (claude-haiku-4-5)를 이용해 사이클 요약을 생성한다.
/// ANTHROPIC_API_KEY 환경변수가 필요하며 실패 시 Err를 반환한다.
async fn summarize_with_claude_api(
    api_key: &str,
    combined_content: &str,
    task_title: &str,
    work_id: &str,
) -> Result<String, String> {
    let client = reqwest::Client::new();

    let prompt = format!(
        "다음은 AI 에이전트 사이클(work_id: {work_id})의 PLAN · WORK · REVIEW 기록입니다.\n\
         태스크: {task_title}\n\n\
         ---\n{combined_content}\n---\n\n\
         위 기록을 아래 마크다운 형식으로 간결하게 요약하세요. \
         각 섹션은 1~3문장으로 제한하고 한국어로 작성하세요.\n\n\
         ## 목표\n(무엇을 달성하려 했는가)\n\n\
         ## 결과\n(실제로 달성한 것, 구체적 수치나 파일명 포함)\n\n\
         ## 핵심 결정\n(중요한 기술적·운영적 선택과 이유)\n\n\
         ## 실패/장애물\n(발생한 문제와 해결 방법. 없으면 '없음')\n\n\
         ## 재사용 패턴\n(다음 사이클에 참고할 패턴이나 교훈)"
    );

    let body = serde_json::json!({
        "model": "claude-haiku-4-5-20251001",
        "max_tokens": 1024,
        "messages": [{"role": "user", "content": prompt}]
    });

    let response = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("HTTP 오류: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let preview = &text[..text.len().min(300)];
        return Err(format!("API {status}: {preview}"));
    }

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("응답 파싱 오류: {e}"))?;

    let text = json["content"][0]["text"]
        .as_str()
        .ok_or_else(|| "응답에 text 필드 없음".to_string())?
        .to_string();

    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let markdown = format!(
        "---\ndate: \"{date}\"\nwork_id: \"{work_id}\"\ntitle: {title}\ntags:\n  - cycle-summary\n---\n\n\
         # Cycle Summary: {task_title}\n\n{text}\n",
        title = yaml_quoted(task_title),
    );

    Ok(markdown)
}

/// CYCLE_END 이후 백그라운드에서 호출되어 사이클 요약본을 생성·저장·RAG 재인덱스한다.
async fn generate_cycle_summary(
    workdir: &Path,
    work_id: &str,
    task_title: &str,
    rag_engine_root: Option<&PathBuf>,
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir_string: &str,
    logs: &Arc<RwLock<LogBuffers>>,
    company_dir: &Path,
) {
    let msg = format!("[cycle-summary] {} 요약 생성 중...", work_id);
    push_log_message(push_tx, workdir_string, "stdout", &msg);

    // 1. 해당 work_id의 history 파일 수집
    let history_files = collect_history_files_for_work(workdir, work_id).await;
    if history_files.is_empty() {
        push_log_message(
            push_tx,
            workdir_string,
            "stderr",
            &format!("[cycle-summary] {} history 파일 없음, 요약 건너뜀", work_id),
        );
        return;
    }

    // 2. 내용 합치기 (API 입력 크기 제한)
    const MAX_COMBINED_CHARS: usize = 8_000;
    const MAX_PER_FILE_CHARS: usize = 3_000;
    let mut combined = String::new();
    for (name, content) in &history_files {
        let excerpt = if content.len() > MAX_PER_FILE_CHARS {
            &content[..MAX_PER_FILE_CHARS]
        } else {
            content.as_str()
        };
        combined.push_str(&format!("## {name}\n\n{excerpt}\n\n---\n\n"));
        if combined.len() >= MAX_COMBINED_CHARS {
            break;
        }
    }

    // 3. 요약 생성 (Claude API 또는 템플릿 폴백)
    let summary_content = if let Ok(api_key) = std::env::var("ANTHROPIC_API_KEY") {
        if api_key.trim().is_empty() {
            build_template_summary(work_id, task_title, &history_files)
        } else {
            match summarize_with_claude_api(&api_key, &combined, task_title, work_id).await {
                Ok(content) => {
                    push_log_message(
                        push_tx,
                        workdir_string,
                        "stdout",
                        &format!("[cycle-summary] Claude API 요약 완료: {}", work_id),
                    );
                    content
                }
                Err(err) => {
                    push_log_message(
                        push_tx,
                        workdir_string,
                        "stderr",
                        &format!("[cycle-summary] Claude API 실패, 템플릿 사용: {}", err),
                    );
                    build_template_summary(work_id, task_title, &history_files)
                }
            }
        }
    } else {
        build_template_summary(work_id, task_title, &history_files)
    };

    // 4. summaries/ 에 저장
    let summaries_dir = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join("summaries");

    if let Err(err) = fs::create_dir_all(&summaries_dir).await {
        push_log_message(
            push_tx,
            workdir_string,
            "stderr",
            &format!("[cycle-summary] 디렉터리 생성 실패: {}", err),
        );
        return;
    }

    let timestamp_slug = Utc::now().format("%Y%m%d-%H%M%S%3f").to_string();
    let file_name = format!("{}-{}-summary.md", timestamp_slug, work_id);
    let summary_path = summaries_dir.join(&file_name);

    if let Err(err) = fs::write(&summary_path, &summary_content).await {
        push_log_message(
            push_tx,
            workdir_string,
            "stderr",
            &format!("[cycle-summary] 저장 실패: {}", err),
        );
        return;
    }

    let saved_msg = format!(
        "[cycle-summary] 저장 완료: .agentCompany/knowledge-base/history/summaries/{}",
        file_name
    );
    push_stdout(logs, saved_msg.clone()).await;
    push_log_message(push_tx, workdir_string, "stdout", &saved_msg);

    // 5. RAG 재인덱싱
    match reindex_rag_history_domain(rag_engine_root, workdir, company_dir).await {
        Ok(summary) => {
            let msg = format!("[cycle-summary] RAG 재인덱싱 완료: {}", summary);
            push_stdout(logs, msg.clone()).await;
            push_log_message(push_tx, workdir_string, "stdout", &msg);
        }
        Err(err) => {
            push_log_message(
                push_tx,
                workdir_string,
                "stderr",
                &format!("[cycle-summary] RAG 재인덱싱 실패(비차단): {}", err),
            );
        }
    }
}

fn build_auto_stage_command(
    task: &WorkTask,
    stage: &str,
    agent: &RuntimeUserAgent,
    operating_mode: &str,
    policy_hash: &str,
    output_dir: &str,
) -> String {
    let dod_lines = if task.dod.is_empty() {
        "- 없음".to_string()
    } else {
        task.dod
            .iter()
            .map(|item| format!("- {}", item))
            .collect::<Vec<_>>()
            .join("\n")
    };

    format!(
        "Virtual AI Agent Company 자동 실행 지시.\n\
stage={stage}\n\
workId={work_id}\n\
role={role}\n\
agent={agent_name}\n\
operatingMode={operating_mode}\n\
policyHash={policy_hash}\n\
title={title}\n\
outputDir={output_dir}\n\
DoD:\n\
{dod_lines}\n\
\n\
협업 규칙:\n\
- chief -> lead -> member 보고 체계를 준수하세요.\n\
- {collaboration_instruction}\n\
\n\
권장 산출물(현재 stage 기준):\n\
{required_outputs}\n\
\n\
지시:\n\
1) 현재 workdir에서 실제 파일 수정/생성을 통해 제목과 DoD를 충족하세요.\n\
2) 필요한 검증 명령을 실행하고 실패 시 원인을 수정하세요.\n\
3) 산출물 문서(계획서·리뷰 보고서·통합 결과 등)는 outputDir에 저장하세요.\n\
4) .agentCompany/state, .agentCompany/logs, .agentCompany/tasks 파일을 직접 보정하지 마세요.\n\
5) WORK 완료 근거는 아래 중 하나를 반드시 충족하세요.\n\
   - 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경\n\
   - 코드 변경이 불필요한 과업이면 outputDir 하위 산출물 파일 1개 이상 변경\n\
6) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 변경 요약\n\
- 변경 파일 목록\n\
- 실행/검증 명령과 결과\n\
- 남은 리스크",
        work_id = task.work_id,
        role = agent.role_name,
        agent_name = agent.display_name,
        title = task.title,
        output_dir = output_dir,
        collaboration_instruction = stage_collaboration_instruction(stage),
        required_outputs = stage_required_outputs(stage),
    )
}

struct ExecuteAgentCommandArgs {
    push_tx: broadcast::Sender<WsPushEvent>,
    workdir: PathBuf,
    stream_agent: String,
    command_label: String,
    provider_binary: String,
    request_id: String,
    cli_args: Vec<String>,
    timeout_ms: u64,
    cancel_rx: oneshot::Receiver<String>,
    execution_state: Arc<Mutex<RuntimeExecutionState>>,
    /// CLI stdout을 저장할 파일 경로 (None이면 저장 안 함)
    stdout_capture_path: Option<PathBuf>,
}

#[cfg(unix)]
fn signal_name(signal: i32) -> &'static str {
    match signal {
        2 => "SIGINT",
        9 => "SIGKILL",
        15 => "SIGTERM",
        _ => "UNKNOWN",
    }
}

fn format_exit_status_detail(status: &std::process::ExitStatus) -> String {
    if let Some(code) = status.code() {
        return format!("exitCode={code}");
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return format!("signal={}({})", signal, signal_name(signal));
        }
    }

    "terminated-without-exit-code".to_string()
}

async fn execute_agent_command(args: ExecuteAgentCommandArgs) -> CommandExecutionOutcome {
    let ExecuteAgentCommandArgs {
        push_tx,
        workdir,
        stream_agent,
        command_label,
        provider_binary,
        request_id,
        cli_args,
        timeout_ms,
        mut cancel_rx,
        execution_state,
        stdout_capture_path,
    } = args;
    let workdir_string = workdir.to_string_lossy().to_string();
    let rendered_command = format!("{} {}", provider_binary, cli_args.join(" "));
    let started_at = Utc::now();
    let started_at_rfc3339 = started_at.to_rfc3339();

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
            return CommandExecutionOutcome::failed(format!("실행 실패: {}", error));
        }
    };
    let pid_display = child
        .id()
        .map(|pid| pid.to_string())
        .unwrap_or_else(|| "-".to_string());
    let started_monotonic = std::time::Instant::now();
    push_agent_stream_message(
        &push_tx,
        &workdir_string,
        &stream_agent,
        &request_id,
        "system",
        format!(
            "프로세스 시작: label={} requestId={} pid={} timeoutMs={} startedAt={}",
            command_label, request_id, pid_display, timeout_ms, started_at_rfc3339
        ),
    );

    let mut stdout_task = None;
    if let Some(stdout) = child.stdout.take() {
        let push_tx_clone = push_tx.clone();
        let workdir_clone = workdir_string.clone();
        let stream_agent_clone = stream_agent.clone();
        let request_id_clone = request_id.clone();
        // stdout_capture_path가 있으면 UI 스트림과 동시에 파일로도 저장한다.
        // 파일은 .agentCompany/work/{work_id}/{stage}/{agent_id}/output.md 경로이며
        // 서버 재시작 후에도 스테이지 산출물을 파일로 조회할 수 있다.
        stdout_task = Some(tokio::spawn(async move {
            use tokio::io::AsyncWriteExt as _;
            let mut capture_file = if let Some(ref path) = stdout_capture_path {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .await
                    .ok()
            } else {
                None
            };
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
                            line.clone(),
                        );
                        // 산출물 파일에도 한 줄씩 append
                        if let Some(ref mut f) = capture_file {
                            let _ = f.write_all(line.as_bytes()).await;
                            let _ = f.write_all(b"\n").await;
                        }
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

    let outcome = tokio::select! {
        cancel_reason = &mut cancel_rx => {
            let (cancel_source, reason) = match cancel_reason {
                Ok(value) => ("explicit-signal", value),
                Err(_) => ("channel-closed", "CANCEL_CHANNEL_CLOSED".to_string()),
            };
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
            let duration_ms = started_monotonic.elapsed().as_millis();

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
                format!(
                    "실행 취소: label={} requestId={} pid={} source={} reason={} durationMs={}",
                    command_label, request_id, pid_display, cancel_source, reason, duration_ms
                ),
            );
            CommandExecutionOutcome::failed(format!(
                "실행 취소: {} (source={}, requestId={}, pid={}, durationMs={})",
                reason, cancel_source, request_id, pid_display, duration_ms
            ))
        }
        wait_result = tokio::time::timeout(Duration::from_millis(timeout_ms), child.wait()) => {
            match wait_result {
                Ok(Ok(status)) => {
                    let duration_ms = started_monotonic.elapsed().as_millis();
                    let ended_at_rfc3339 = Utc::now().to_rfc3339();
                    let status_detail = format_exit_status_detail(&status);
                    let status_message = format!(
                        "실행 종료: label={} requestId={} pid={} {} durationMs={} startedAt={} endedAt={}",
                        command_label, request_id, pid_display, status_detail, duration_ms, started_at_rfc3339, ended_at_rfc3339
                    );
                    push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "system",
                        status_message,
                    );
                    if status.success() {
                        CommandExecutionOutcome::Succeeded
                    } else {
                        warn!(
                            "command non-zero exit: label={}, request_id={}, pid={}, status_detail={}",
                            command_label, request_id, pid_display, status_detail
                        );
                        CommandExecutionOutcome::failed(format!(
                            "실행 종료: non-zero exit ({}, requestId={}, pid={}, durationMs={})",
                            status_detail, request_id, pid_display, duration_ms
                        ))
                    }
                }
                Ok(Err(error)) => {
                    let duration_ms = started_monotonic.elapsed().as_millis();
                    push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "stderr",
                        format!("프로세스 종료 대기 실패: {}", error),
                    );
                    CommandExecutionOutcome::failed(format!(
                        "프로세스 종료 대기 실패: {} (requestId={}, pid={}, durationMs={})",
                        error, request_id, pid_display, duration_ms
                    ))
                }
                Err(_) => {
                    let duration_ms = started_monotonic.elapsed().as_millis();
                    let kill_result = child.kill().await;
                    let wait_after_kill = child.wait().await;
                    let post_kill = match wait_after_kill {
                        Ok(status) => format_exit_status_detail(&status),
                        Err(error) => format!("wait-error: {}", error),
                    };
                    push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "stderr",
                        format!(
                            "실행 시간 초과: {}ms (label={}, requestId={}, pid={}, durationMs={}, killResult={}, postKill={})",
                            timeout_ms,
                            command_label,
                            request_id,
                            pid_display,
                            duration_ms,
                            if kill_result.is_ok() { "ok" } else { "err" },
                            post_kill
                        ),
                    );
                    CommandExecutionOutcome::failed(format!(
                        "실행 시간 초과: {}ms (requestId={}, pid={}, durationMs={}, postKill={})",
                        timeout_ms, request_id, pid_display, duration_ms, post_kill
                    ))
                }
            }
        }
    };

    if let Some(task) = stdout_task {
        let _ = task.await;
    }
    if let Some(task) = stderr_task {
        let _ = task.await;
    }

    remove_active_command(&execution_state, &request_id).await;
    outcome
}

async fn execute_auto_stage_command(
    push_tx: &broadcast::Sender<WsPushEvent>,
    execution_state: &Arc<Mutex<RuntimeExecutionState>>,
    workdir: &Path,
    active_task: &WorkTask,
    stage: &str,
    selected_agent: &RuntimeUserAgent,
    operating_mode: &str,
    policy_hash: &str,
    execution_settings: &RuntimeExecutionSettings,
    enforce_work_change: bool,
) -> CommandExecutionOutcome {
    let workdir_path = workdir.to_path_buf();
    let workdir_string = workdir_path.to_string_lossy().to_string();
    let request_id = format!("auto-{}", uuid::Uuid::new_v4());

    let provider_binary = match resolve_provider_binary(&selected_agent.r#type) {
        Ok(value) => value,
        Err(error) => {
            push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                &request_id,
                "stderr",
                format!("자동 실행 provider 결정 실패: {}", error),
            );
            return CommandExecutionOutcome::failed(format!(
                "자동 실행 provider 결정 실패: {}",
                error
            ));
        }
    };

    if !is_binary_installed(&provider_binary) {
        push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &request_id,
            "stderr",
            format!(
                "자동 실행 건너뜀: `{}` CLI가 설치되어 있지 않습니다.",
                provider_binary
            ),
        );
        return CommandExecutionOutcome::failed(format!(
            "자동 실행 불가: `{}` CLI가 설치되어 있지 않습니다.",
            provider_binary
        ));
    }

    // 이번 스테이지 산출물을 저장할 디렉터리를 미리 생성한다.
    // 에이전트는 outputDir 경로를 받아 문서·보고서·아티팩트를 이곳에 기록한다.
    let work_output_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(&active_task.work_id)
        .join(stage.to_lowercase())
        .join(&selected_agent.id);
    let _ = tokio::fs::create_dir_all(&work_output_dir).await;
    let output_dir_str = work_output_dir.to_string_lossy().to_string();

    let raw_command = build_auto_stage_command(
        active_task,
        stage,
        selected_agent,
        operating_mode,
        policy_hash,
        &output_dir_str,
    );
    let command_with_language = apply_language_instruction(&raw_command, Some("한국어"));
    let cli_args =
        match resolve_cli_args(&provider_binary, &command_with_language, execution_settings) {
            Ok(value) => value,
            Err(error) => {
                push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    &request_id,
                    "stderr",
                    format!("자동 실행 명령 생성 실패: {}", error),
                );
                return CommandExecutionOutcome::failed(format!(
                    "자동 실행 명령 생성 실패: {}",
                    error
                ));
            }
        };

    let timeout_ms = resolve_cli_timeout_ms(execution_settings);
    let (cancel_tx, cancel_rx) = oneshot::channel::<String>();
    let pre_worktree_changed_paths = if stage == "WORK" && enforce_work_change {
        read_git_changed_paths(&workdir_path).await
    } else {
        None
    };

    {
        let mut state = execution_state.lock().await;
        state.active_commands.insert(
            request_id.clone(),
            ActiveCommand {
                workdir: workdir_path.clone(),
                agent: selected_agent.id.clone(),
                cancel_tx: Some(cancel_tx),
            },
        );
    }

    // CLI stdout을 UI 스트림과 함께 work_output_dir/output.md 파일에도 저장한다.
    // 병렬 실행 충돌을 피하기 위해 stage/agent-id 단위 경로로 분리한다.
    let stdout_capture_path = Some(work_output_dir.join("output.md"));

    let outcome = execute_agent_command(ExecuteAgentCommandArgs {
        push_tx: push_tx.clone(),
        workdir: workdir_path.clone(),
        stream_agent: selected_agent.id.clone(),
        command_label: format!("auto-stage:{}:{}", stage, active_task.work_id),
        provider_binary,
        request_id,
        cli_args,
        timeout_ms,
        cancel_rx,
        execution_state: execution_state.clone(),
        stdout_capture_path,
    })
    .await;

    if stage != "WORK" || !outcome.is_success() || !enforce_work_change {
        return outcome;
    }

    let Some(before_paths) = pre_worktree_changed_paths else {
        push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "system",
            "WORK 소스 변경 검증을 건너뜀: git 상태를 읽지 못했습니다.",
        );
        return outcome;
    };

    let Some(after_paths) = read_git_changed_paths(&workdir_path).await else {
        push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "system",
            "WORK 소스 변경 검증을 건너뜀: 실행 후 git 상태를 읽지 못했습니다.",
        );
        return outcome;
    };

    let (new_source_paths, new_artifact_paths, new_runtime_internal_paths) =
        classify_new_work_changes(&before_paths, &after_paths, &active_task.work_id);
    if new_source_paths.is_empty() && new_artifact_paths.is_empty() {
        let runtime_summary = summarize_paths(&new_runtime_internal_paths, 6);
        push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "stderr",
            format!(
                "WORK 결과 반려: 프로젝트 소스 변경(.agentCompany/ 밖) 또는 outputDir 산출물 변경이 감지되지 않았습니다. \
신규 내부 상태 변경: {}",
                runtime_summary
            ),
        );
        return CommandExecutionOutcome::failed(
            "유효한 WORK 결과 변경(소스 또는 산출물)이 감지되지 않았습니다.".to_string(),
        );
    }

    if new_source_paths.is_empty() {
        push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "system",
            format!(
                "WORK 비코드 결과 확인: output artifact changes={}",
                summarize_paths(&new_artifact_paths, 8)
            ),
        );
        return outcome;
    }

    push_agent_stream_message(
        push_tx,
        &workdir_string,
        &selected_agent.id,
        "work-change-verifier",
        "system",
        format!(
            "WORK 소스 변경 확인: {}",
            summarize_paths(&new_source_paths, 8)
        ),
    );

    outcome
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

fn normalize_runtime_execution_settings(
    mut settings: RuntimeExecutionSettings,
) -> RuntimeExecutionSettings {
    settings.cli_timeout_ms = settings.cli_timeout_ms.max(1_000);
    settings.codex_extra_args = settings.codex_extra_args.trim().to_string();
    settings.claude_extra_args = settings.claude_extra_args.trim().to_string();
    settings.gemini_extra_args = settings.gemini_extra_args.trim().to_string();
    settings
}

fn merge_runtime_execution_settings(
    current: RuntimeExecutionSettings,
    patch: Option<RuntimeExecutionSettingsRequest>,
) -> RuntimeExecutionSettings {
    let Some(patch) = patch else {
        return current;
    };

    let mut next = current;
    if let Some(value) = patch.cli_timeout_ms {
        next.cli_timeout_ms = value;
    }
    if let Some(value) = patch.directive_auto_approve {
        next.directive_auto_approve = value;
    }
    if let Some(value) = patch.codex_extra_args {
        next.codex_extra_args = value;
    }
    if let Some(value) = patch.claude_extra_args {
        next.claude_extra_args = value;
    }
    if let Some(value) = patch.gemini_extra_args {
        next.gemini_extra_args = value;
    }

    normalize_runtime_execution_settings(next)
}

fn to_runtime_execution_settings_response(
    settings: &RuntimeExecutionSettings,
) -> RuntimeExecutionSettingsResponse {
    RuntimeExecutionSettingsResponse {
        cli_timeout_ms: settings.cli_timeout_ms,
        directive_auto_approve: settings.directive_auto_approve,
        codex_extra_args: settings.codex_extra_args.clone(),
        claude_extra_args: settings.claude_extra_args.clone(),
        gemini_extra_args: settings.gemini_extra_args.clone(),
    }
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

    let execution = normalize_runtime_execution_settings(settings.execution);

    RuntimeUserSettings {
        workdir,
        workdirs,
        execution,
    }
}

fn runtime_workdir_key(workdir: &Path) -> String {
    workdir.to_string_lossy().to_string()
}

fn empty_runtime_snapshot() -> RuntimeSnapshot {
    RuntimeSnapshot {
        workdir: None,
        initialized: false,
        is_running: false,
        runtime_state: None,
        live_state: None,
        events: vec![],
        stdout: vec![],
        stderr: vec![],
        tasks: vec![],
    }
}

struct RuntimeLoopArgs {
    repository: Arc<dyn RuntimeRepository>,
    llm: Arc<dyn LlmPort>,
    push_tx: broadcast::Sender<WsPushEvent>,
    execution_state: Arc<Mutex<RuntimeExecutionState>>,
    paths: RuntimePaths,
    workdir: PathBuf,
    logs: Arc<RwLock<LogBuffers>>,
    config: RuntimeConfig,
    guideline_content: String,
    tasks: Vec<WorkTask>,
    stop_rx: oneshot::Receiver<String>,
}

fn normalize_stage_for_rag(stage: &str) -> Option<&'static str> {
    match stage {
        "PLAN" => Some("plan"),
        "WORK" => Some("work"),
        "REVIEW" => Some("review"),
        "COMPOUND" => Some("compound"),
        _ => None,
    }
}

fn build_rag_query_for_stage(task: &WorkTask, role: &str, stage: &str) -> String {
    let dod = task
        .dod
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let base = format!("{role} {stage} {} {dod}", task.title);
    truncate_with_ellipsis(base.trim(), 300)
}

async fn search_rag_context_excerpt(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
    stage: &str,
    role: &str,
    task: &WorkTask,
) -> Option<String> {
    let rag_stage = normalize_stage_for_rag(stage)?;
    let rag_engine_root = rag_engine_root?;
    let cli_path = rag_engine_root.join("cli.py");
    if !cli_path.exists() {
        return None;
    }
    let uv_binary = resolve_uv_binary_runtime()?;

    let query = build_rag_query_for_stage(task, role, stage);
    if query.is_empty() {
        return None;
    }

    let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
    let rag_docs_root = company_dir.join("knowledge-base");
    let output = Command::new(uv_binary)
        .arg("run")
        .arg("--project")
        .arg(rag_engine_root.to_string_lossy().to_string())
        .arg("--extra")
        .arg("local")
        .arg(cli_path.to_string_lossy().to_string())
        .arg("search")
        .arg(query)
        .arg("--role")
        .arg(role)
        .arg("--stage")
        .arg(rag_stage)
        .arg("--top-k")
        .arg(rag_top_k_for_role(role))
        .env(
            "RAG_ENGINE_DATA_DIR",
            rag_data_dir.to_string_lossy().to_string(),
        )
        .env(
            "RAG_ENGINE_KB_ROOT",
            rag_docs_root.to_string_lossy().to_string(),
        )
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let normalized = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| !line.starts_with("검색:"))
        .filter(|line| !line.starts_with("역할:"))
        .filter(|line| !line.starts_with("단계:"))
        .filter(|line| !line.starts_with("도메인:"))
        .collect::<Vec<_>>()
        .join("\n");
    if normalized.is_empty() || normalized.contains("결과 없음") {
        return None;
    }

    Some(truncate_with_ellipsis(&normalized, RAG_CONTEXT_MAX_CHARS))
}

async fn reindex_rag_history_domain(
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
) -> Result<String, String> {
    let resolved_root = rag_engine_root
        .cloned()
        .or_else(discover_rag_engine_root_runtime)
        .ok_or_else(|| {
            "rag-engine root unresolved (set AGENT_COMPANY_RAG_ENGINE_ROOT or install ~/.agentCompany/rag-engine/<version>)"
                .to_string()
        })?;
    let cli_path = resolved_root.join("cli.py");
    if !cli_path.exists() {
        return Err(format!(
            "rag-engine cli.py not found: {}",
            cli_path.to_string_lossy()
        ));
    }

    let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
    let rag_docs_root = company_dir.join("knowledge-base");
    if !rag_docs_root.exists() {
        return Err(format!(
            "kb root not found for reindex: {}",
            rag_docs_root.to_string_lossy()
        ));
    }
    let uv_binary = resolve_uv_binary_runtime().ok_or_else(|| {
        "uv binary unresolved (set AGENT_COMPANY_UV_BIN or install uv in PATH)".to_string()
    })?;
    let output = Command::new(uv_binary)
        .arg("run")
        .arg("--project")
        .arg(resolved_root.to_string_lossy().to_string())
        .arg("--extra")
        .arg("local")
        .arg(cli_path.to_string_lossy().to_string())
        .arg("ingest")
        .arg("--domain")
        .arg("history")
        .env(
            "RAG_ENGINE_DATA_DIR",
            rag_data_dir.to_string_lossy().to_string(),
        )
        .env(
            "RAG_ENGINE_KB_ROOT",
            rag_docs_root.to_string_lossy().to_string(),
        )
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|err| format!("uv run ingest failed: {}", err))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let status = format_exit_status_detail(&output.status);
        let detail = if stderr.is_empty() {
            status
        } else {
            format!(
                "{status}, stderr={}",
                truncate_with_ellipsis(stderr.as_str(), 400)
            )
        };
        return Err(detail);
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let summary = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rev()
        .find(|line| line.contains("인덱싱 완료") || line.contains("Dry-run 완료"))
        .unwrap_or("history domain reindex completed")
        .to_string();
    Ok(summary)
}

async fn build_llm_guideline_excerpt_with_rag(
    base_guideline: &str,
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
    stage: &str,
    role: &str,
    task: &WorkTask,
    cache: &mut HashMap<String, String>,
) -> String {
    let cache_key = format!("{}::{stage}::{role}", task.work_id);
    if let Some(cached) = cache.get(&cache_key) {
        return cached.clone();
    }

    let base = base_guideline.to_string();
    let Some(rag_excerpt) =
        search_rag_context_excerpt(rag_engine_root, workdir, company_dir, stage, role, task).await
    else {
        cache.insert(cache_key, base.clone());
        return base;
    };

    let merged = format!("{base_guideline}\n\n## Runtime RAG Context\n{rag_excerpt}");
    let final_excerpt = truncate_with_ellipsis(&merged, LLM_GUIDELINE_MAX_CHARS);
    cache.insert(cache_key, final_excerpt.clone());
    final_excerpt
}

fn extract_rag_hint_line(rag_excerpt: &str) -> Option<String> {
    let preferred = rag_excerpt
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .find(|line| {
            !line.starts_with("RRF:")
                && !line.starts_with('[')
                && !line
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit())
        })
        .or_else(|| {
            rag_excerpt
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
        })?;

    let normalized = preferred
        .trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.' || ch == ' ')
        .trim();
    if normalized.is_empty() {
        return None;
    }

    Some(truncate_with_ellipsis(normalized, 120))
}

async fn build_template_stage_message_with_rag(
    base_message: &str,
    rag_engine_root: Option<&PathBuf>,
    workdir: &Path,
    company_dir: &Path,
    stage: &str,
    role: &str,
    task: &WorkTask,
    cache: &mut HashMap<String, String>,
) -> (String, bool) {
    let cache_key = format!("template-rag::{}::{stage}::{role}", task.work_id);
    if let Some(cached) = cache.get(&cache_key) {
        return (cached.clone(), cached != base_message);
    }

    let Some(rag_excerpt) =
        search_rag_context_excerpt(rag_engine_root, workdir, company_dir, stage, role, task).await
    else {
        let base = base_message.to_string();
        cache.insert(cache_key, base.clone());
        return (base, false);
    };

    let Some(hint) = extract_rag_hint_line(&rag_excerpt) else {
        let base = base_message.to_string();
        cache.insert(cache_key, base.clone());
        return (base, false);
    };

    let merged = truncate_with_ellipsis(&format!("{base_message} | RAG 힌트: {hint}"), 240);
    cache.insert(cache_key, merged.clone());
    (merged, true)
}

async fn run_runtime_loop(args: RuntimeLoopArgs) {
    let mut tasks = args.tasks;

    let mut runtime_state = RuntimeStateFile {
        status: "running".to_string(),
        updated_at: Utc::now().to_rfc3339(),
        active_workdir: args.workdir.to_string_lossy().to_string(),
        started_at: Some(Utc::now().to_rfc3339()),
        guideline_path: Some(
            runtime_guideline_path_for_paths(&args.paths)
                .to_string_lossy()
                .to_string(),
        ),
        processed_events: Some(0),
        pid: Some(std::process::id()),
        stage_message_generation_enabled: Some(args.llm.is_enabled()),
        stage_message_model: Some(args.llm.model_name()),
        role_prompt_version: Some(ROLE_PROMPT_VERSION.to_string()),
        stopped_at: None,
        reason: None,
    };

    let mut task_index = 0usize;
    let mut stage_index = 0usize;
    let mut recent_events: Vec<RuntimeEvent> = Vec::new();
    let mut last_blocked_transition: Option<String> = None;
    let mut last_policy_hash: Option<String> = None;
    let mut policy_reapproval_work_id: Option<String> = None;
    let mut rag_context_cache = HashMap::<String, String>::new();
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
            runtime_guideline_path_for_paths(&args.paths).to_string_lossy()
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        format!(
            "[agent-company] mode: {}",
            if STAGES.iter().any(|stage| should_auto_execute_stage(stage)) {
                if args.llm.is_enabled() {
                    format!("llm:{}+auto-cli", args.llm.model_name())
                } else {
                    "auto-cli".to_string()
                }
            } else if args.llm.is_enabled() {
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
                let (operating_mode, policy_hash) = match read_runtime_policy_context(&args.paths).await
                {
                    Ok(value) => {
                        if last_blocked_transition.as_deref() == Some("SYSTEM::POLICY_CONTEXT") {
                            last_blocked_transition = None;
                        }
                        value
                    }
                    Err(err) => {
                        let blocked_key = "SYSTEM::POLICY_CONTEXT";
                        let error_line = format!("policy context read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);

                        if last_blocked_transition.as_deref() != Some(blocked_key) {
                            let fallback_mode = read_operating_mode_from_config(&args.paths)
                                .await
                                .unwrap_or_else(|_| OPERATING_MODE_GOVERNED.to_string());
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: "-".to_string(),
                                operating_mode: fallback_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: "invalid".to_string(),
                                title: None,
                                message: format!("policy context unavailable: {}", err),
                                source: Some("policy-context".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: None,
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "policy.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }

                        last_blocked_transition = Some(blocked_key.to_string());
                        continue;
                    }
                };
                if let Some(previous_policy_hash) = last_policy_hash.clone()
                    && previous_policy_hash != policy_hash
                {
                    let tracked_work_id = tasks
                        .get(task_index)
                        .map(|task| task.work_id.clone())
                        .or_else(|| tasks.first().map(|task| task.work_id.clone()));
                    let tracked_work_id = tracked_work_id.unwrap_or_else(|| "-".to_string());
                    policy_reapproval_work_id = Some(tracked_work_id.clone());
                    last_blocked_transition = None;
                    if let Err(err) = append_metrics_event(
                        &args.paths,
                        json!({
                            "eventType": "policy.changed",
                            "timestamp": now.clone(),
                            "workdir": workdir_string.clone(),
                            "workId": tracked_work_id,
                            "operatingMode": operating_mode.clone(),
                            "previousPolicyHash": previous_policy_hash,
                            "policyHash": policy_hash.clone(),
                            "requiresReapproval": true,
                        }),
                        args.config.metrics_max_entries,
                    )
                    .await
                    {
                        error!("failed to append policy.changed metric event: {}", err);
                    }
                }
                last_policy_hash = Some(policy_hash.clone());
                let approval_rules = match load_approval_rules(&args.paths, &operating_mode).await {
                    Ok(value) => {
                        if last_blocked_transition.as_deref() == Some("SYSTEM::APPROVAL_RULES") {
                            last_blocked_transition = None;
                        }
                        value
                    }
                    Err(err) => {
                        let blocked_key = "SYSTEM::APPROVAL_RULES";
                        let error_line = format!("approval rules read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);

                        if last_blocked_transition.as_deref() != Some(blocked_key) {
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: "-".to_string(),
                                operating_mode: operating_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: policy_hash.clone(),
                                title: None,
                                message: format!("approval matrix unavailable: {}", err),
                                source: Some("approval-matrix".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: None,
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "policy.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                    "blockedType": "approval-matrix",
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }
                        last_blocked_transition = Some(blocked_key.to_string());
                        continue;
                    }
                };

                if let Ok(latest_tasks) = args.repository.read_tasks(&args.paths).await {
                    tasks = latest_tasks;
                    if task_index >= tasks.len() {
                        task_index = find_next_runnable_task_index(&tasks, 0).unwrap_or(tasks.len());
                        stage_index = 0;
                    } else if stage_index == 0
                        && tasks
                            .get(task_index)
                            .is_some_and(|task| is_done_task_status(&task.status))
                    {
                        task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                            .unwrap_or(tasks.len());
                    }
                }

                let Some(active_task) = tasks.get_mut(task_index) else {
                    let idle_event = RuntimeEvent {
                        timestamp: now.clone(),
                        level: "info".to_string(),
                        stage: "IDLE".to_string(),
                        agent: "chief-integration".to_string(),
                        workdir: workdir_string.clone(),
                        work_id: "-".to_string(),
                        operating_mode: operating_mode.clone(),
                        risk_level: RISK_LEVEL_UNKNOWN.to_string(),
                        policy_hash: policy_hash.clone(),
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

                if let Some(reapproval_work_id) = policy_reapproval_work_id.clone() {
                    let transition_key = build_transition_key("PLAN", "WORK");
                    let reapproval_key =
                        format!("{}::{}::POLICY_REAPPROVAL", reapproval_work_id, transition_key);
                    let approved = match has_approved_transition(
                        &args.paths,
                        &reapproval_work_id,
                        &operating_mode,
                        "PLAN",
                        "WORK",
                        &policy_hash,
                    )
                    .await
                    {
                        Ok(value) => value,
                        Err(err) => {
                            let error_line = format!(
                                "policy reapproval check error ({}): {}",
                                transition_key, err
                            );
                            push_stderr(&args.logs, error_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                            continue;
                        }
                    };
                    if !approved {
                        if last_blocked_transition.as_deref() != Some(reapproval_key.as_str()) {
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: reapproval_work_id.clone(),
                                operating_mode: operating_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: policy_hash.clone(),
                                title: Some(active_task.title.clone()),
                                message: format!(
                                    "policy hash changed. transition {} must be re-approved before continuing.",
                                    transition_key
                                ),
                                source: Some("policy-reapproval".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: Some(active_task.clone()),
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "approval.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "transitionKey": transition_key,
                                    "fromStage": "PLAN",
                                    "toStage": "WORK",
                                    "blockedType": "policy-changed-reapproval",
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }
                        last_blocked_transition = Some(reapproval_key);
                        continue;
                    }
                    policy_reapproval_work_id = None;
                    if last_blocked_transition
                        .as_deref()
                        .is_some_and(|value| value.ends_with("::POLICY_REAPPROVAL"))
                    {
                        last_blocked_transition = None;
                    }
                }

                let stage = STAGES[stage_index];
                let waiting_cycle_end_approval =
                    stage_index >= STAGES.len() - 1 && active_task.status == "done";
                if waiting_cycle_end_approval {
                    let from_stage = STAGES[STAGES.len() - 1];
                    let to_stage = "CYCLE_END";
                    if find_approval_rule(&approval_rules, from_stage, to_stage).is_some() {
                        let transition_key = build_transition_key(from_stage, to_stage);
                        let blocked_key = format!("{}::{}", active_task.work_id, transition_key);
                        let approved = match has_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            from_stage,
                            to_stage,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line =
                                    format!("approval check error ({}): {}", transition_key, err);
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                                continue;
                            }
                        };

                        if !approved {
                            if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "approval required for transition {}. validate approval first.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args
                                    .repository
                                    .write_runtime_state(&args.paths, &runtime_state)
                                    .await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(blocked_key);
                            continue;
                        }

                        let user_blocked_key =
                            format!("{}::{}::USER_FINAL", active_task.work_id, transition_key);
                        let user_approved = match has_user_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            &transition_key,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line = format!(
                                    "user approval check error ({}): {}",
                                    transition_key, err
                                );
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                                continue;
                            }
                        };
                        if !user_approved {
                            if last_blocked_transition.as_deref() != Some(user_blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "user final approval required for transition {}.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate-user".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args
                                    .repository
                                    .write_runtime_state(&args.paths, &runtime_state)
                                    .await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                        "blockedType": "user-final-approval",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(user_blocked_key);
                            continue;
                        }

                        last_blocked_transition = None;
                    }

                    // CYCLE_END 완료 — 백그라운드에서 사이클 요약본 생성
                    {
                        let summary_work_id = active_task.work_id.clone();
                        let summary_title = active_task.title.clone();
                        let summary_workdir = args.workdir.clone();
                        let summary_company_dir = args.paths.company_dir.clone();
                        let summary_rag_root = args.config.rag_engine_root.clone();
                        let summary_push_tx = args.push_tx.clone();
                        let summary_workdir_string = workdir_string.clone();
                        let summary_logs = args.logs.clone();
                        tokio::spawn(async move {
                            generate_cycle_summary(
                                &summary_workdir,
                                &summary_work_id,
                                &summary_title,
                                summary_rag_root.as_ref(),
                                &summary_push_tx,
                                &summary_workdir_string,
                                &summary_logs,
                                &summary_company_dir,
                            )
                            .await;
                        });
                    }

                    let _ = active_task;
                    stage_index = 0;
                    task_index =
                        find_next_runnable_task_index(&tasks, task_index + 1).unwrap_or(tasks.len());
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                    push_snapshot(
                        &args.push_tx,
                        &workdir_string,
                        &args.repository,
                        &args.paths,
                        &args.logs,
                        true,
                    )
                    .await;
                    continue;
                }

                if stage_index > 0 {
                    let from_stage = STAGES[stage_index - 1];
                    if find_approval_rule(&approval_rules, from_stage, stage).is_some() {
                        let transition_key = build_transition_key(from_stage, stage);
                        let blocked_key = format!("{}::{}", active_task.work_id, transition_key);
                        let approved = match has_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            from_stage,
                            stage,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line = format!(
                                    "approval check error ({}): {}",
                                    transition_key, err
                                );
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                                continue;
                            }
                        };

                        if !approved {
                            if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "approval required for transition {}. validate approval first.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": stage,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(blocked_key);
                            continue;
                        }

                        last_blocked_transition = None;
                    }
                }

                let settings = match args.repository.read_user_agents().await {
                    Ok(value) => value,
                    Err(err) => {
                        let error_line = format!("agent roster read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        continue;
                    }
                };
                let agents = settings
                    .workdirs
                    .get(workdir_string.as_str())
                    .cloned()
                    .unwrap_or_default();
                if agents.is_empty() {
                    let blocked_key = "SYSTEM::AGENT_ROUTING";
                    if last_blocked_transition.as_deref() != Some(blocked_key) {
                        let blocked_event = RuntimeEvent {
                            timestamp: now.clone(),
                            level: "warning".to_string(),
                            stage: "BLOCKED".to_string(),
                            agent: "policy-gate".to_string(),
                            workdir: workdir_string.clone(),
                            work_id: active_task.work_id.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: RISK_LEVEL_HIGH.to_string(),
                            policy_hash: policy_hash.clone(),
                            title: Some(active_task.title.clone()),
                            message:
                                "no registered agents found for this workdir. register agents first."
                                    .to_string(),
                            source: Some("agent-routing".to_string()),
                        };

                        if let Some(processed) = runtime_state.processed_events.as_mut() {
                            *processed += 1;
                        }
                        runtime_state.updated_at = now.clone();

                        recent_events.insert(0, blocked_event.clone());
                        recent_events.truncate(20);

                        let live_state = LiveStateFile {
                            active_task: Some(active_task.clone()),
                            last_event: Some(blocked_event.clone()),
                            recent_events: recent_events.clone(),
                        };

                        let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                        let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                        let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                        let _ = append_metrics_event(
                            &args.paths,
                            json!({
                                "eventType": "agent-routing.blocked",
                                "timestamp": blocked_event.timestamp,
                                "workdir": blocked_event.workdir,
                                "workId": blocked_event.work_id,
                                "operatingMode": blocked_event.operating_mode,
                                "riskLevel": blocked_event.risk_level,
                                "policyHash": blocked_event.policy_hash,
                                "stage": stage,
                                "reason": blocked_event.message,
                            }),
                            args.config.metrics_max_entries,
                        )
                        .await;

                        let log_line = format!(
                            "[{}] [{}] {}",
                            blocked_event.timestamp, blocked_event.agent, blocked_event.message
                        );
                        push_stdout(&args.logs, log_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                        push_snapshot(
                            &args.push_tx,
                            &workdir_string,
                            &args.repository,
                            &args.paths,
                            &args.logs,
                            true,
                        )
                        .await;
                    }
                    last_blocked_transition = Some(blocked_key.to_string());
                    continue;
                }
                let reports_to_map = build_effective_reports_to_map(&agents);
                let org_level_by_id: HashMap<String, String> = agents
                    .iter()
                    .map(|agent| (agent.id.clone(), agent.org_level.clone()))
                    .collect();
                let selected_agents = match resolve_stage_executors(
                    stage,
                    active_task,
                    &agents,
                    &reports_to_map,
                    &org_level_by_id,
                ) {
                    Ok(value) => value,
                    Err(err) => {
                        let error_line = format!("stage resolve error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        continue;
                    }
                };
                let execution_settings = match args.repository.read_user_settings().await {
                    Ok(value) => normalize_runtime_user_settings(value).execution,
                    Err(err) => {
                        let error_line = format!(
                            "execution settings read error (fallback to default): {}",
                            err
                        );
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        RuntimeExecutionSettings::default()
                    }
                };

                transition_task_status(active_task, stage);
                let auto_exec_context = if should_auto_execute_stage(stage) {
                    Some((
                        active_task.clone(),
                        selected_agents.clone(),
                        stage.to_string(),
                        operating_mode.clone(),
                        policy_hash.clone(),
                    ))
                } else {
                    None
                };

                for selected_agent in &selected_agents {
                    let agent = selected_agent.id.clone();
                    let role = selected_agent.org_level.clone();
                    let mut message = default_stage_message(active_task, stage);
                    let mut source = Some("template".to_string());

                    if args.llm.is_enabled() {
                        let dod_summary = active_task.dod.join(", ");
                        let guideline_excerpt = build_llm_guideline_excerpt_with_rag(
                            &args.guideline_content,
                            args.config.rag_engine_root.as_ref(),
                            &args.workdir,
                            &args.paths.company_dir,
                            stage,
                            &role,
                            active_task,
                            &mut rag_context_cache,
                        )
                        .await;
                        let llm_input = LlmGenerationInput {
                            guideline_excerpt,
                            stage: stage.to_string(),
                            agent: agent.clone(),
                            role: role.clone(),
                            workdir: workdir_string.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: RISK_LEVEL_UNKNOWN.to_string(),
                            policy_hash: policy_hash.clone(),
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
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                            }
                        }
                    } else {
                        let (template_with_rag, used_rag) = build_template_stage_message_with_rag(
                            &message,
                            args.config.rag_engine_root.as_ref(),
                            &args.workdir,
                            &args.paths.company_dir,
                            stage,
                            &role,
                            active_task,
                            &mut rag_context_cache,
                        )
                        .await;
                        message = template_with_rag;
                        if used_rag {
                            source = Some("template+rag".to_string());
                        }
                    }

                    let event = RuntimeEvent {
                        timestamp: now.clone(),
                        level: stage_level(stage).to_string(),
                        stage: stage.to_string(),
                        agent: agent.clone(),
                        workdir: workdir_string.clone(),
                        work_id: active_task.work_id.clone(),
                        operating_mode: operating_mode.clone(),
                        risk_level: normalize_task_risk(active_task),
                        policy_hash: policy_hash.clone(),
                        title: Some(active_task.title.clone()),
                        message,
                        source,
                    };

                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                        *processed += 1;
                    }
                    runtime_state.updated_at = now.clone();

                    recent_events.insert(0, event.clone());
                    recent_events.truncate(20);

                    let live_state = LiveStateFile {
                        active_task: Some(active_task.clone()),
                        last_event: Some(event.clone()),
                        recent_events: recent_events.clone(),
                    };

                    let _ = args.repository.append_event(&args.paths, &event).await;
                    let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                    let _ = args.repository.write_live_state(&args.paths, &live_state).await;

                    let log_line =
                        format!("[{}] [{}] {}", event.timestamp, event.agent, event.message);
                    push_stdout(&args.logs, log_line.clone()).await;
                    push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                    push_snapshot(
                        &args.push_tx,
                        &workdir_string,
                        &args.repository,
                        &args.paths,
                        &args.logs,
                        true,
                    )
                    .await;
                }
                if let Some((
                    task_snapshot,
                    selected_agents_snapshot,
                    stage_snapshot,
                    operating_mode_snapshot,
                    policy_hash_snapshot,
                )) = auto_exec_context
                {
                    let stage_execution_key = stage_snapshot.trim().to_uppercase();
                    let blocked_key = format!(
                        "{}::{}_EXECUTION",
                        active_task.work_id, stage_execution_key
                    );
                    let mut failed_agent_id: Option<String> = None;
                    let mut failed_reason: Option<String> = None;

                    if stage_execution_key == "WORK" && selected_agents_snapshot.len() > 1 {
                        let pre_worktree_changed_paths = read_git_changed_paths(&args.workdir).await;
                        let mut join_set = JoinSet::new();

                        for selected_agent_snapshot in selected_agents_snapshot.clone() {
                            let push_tx = args.push_tx.clone();
                            let execution_state = args.execution_state.clone();
                            let workdir = args.workdir.clone();
                            let task = task_snapshot.clone();
                            let stage_value = stage_snapshot.clone();
                            let operating_mode_value = operating_mode_snapshot.clone();
                            let policy_hash_value = policy_hash_snapshot.clone();
                            let execution_settings_value = execution_settings.clone();

                            join_set.spawn(async move {
                                let outcome = execute_auto_stage_command(
                                    &push_tx,
                                    &execution_state,
                                    &workdir,
                                    &task,
                                    &stage_value,
                                    &selected_agent_snapshot,
                                    &operating_mode_value,
                                    &policy_hash_value,
                                    &execution_settings_value,
                                    false,
                                )
                                .await;
                                (selected_agent_snapshot.id.clone(), outcome)
                            });
                        }

                        while let Some(joined) = join_set.join_next().await {
                            match joined {
                                Ok((agent_id, outcome)) => {
                                    if !outcome.is_success() && failed_reason.is_none() {
                                        failed_agent_id = Some(agent_id);
                                        failed_reason = Some(
                                            outcome
                                                .message()
                                                .unwrap_or("원인을 확인할 수 없습니다.")
                                                .to_string(),
                                        );
                                    }
                                }
                                Err(err) => {
                                    if failed_reason.is_none() {
                                        failed_reason = Some(format!(
                                            "병렬 자동 실행 태스크 조인 실패: {}",
                                            err
                                        ));
                                    }
                                }
                            }
                        }

                        if failed_reason.is_none() {
                            if let (Some(before_paths), Some(after_paths)) = (
                                pre_worktree_changed_paths,
                                read_git_changed_paths(&args.workdir).await,
                            ) {
                                let (
                                    new_source_paths,
                                    new_artifact_paths,
                                    new_runtime_internal_paths,
                                ) = classify_new_work_changes(
                                    &before_paths,
                                    &after_paths,
                                    &active_task.work_id,
                                );

                                if new_source_paths.is_empty() && new_artifact_paths.is_empty() {
                                    let runtime_summary = summarize_paths(&new_runtime_internal_paths, 6);
                                    failed_agent_id = selected_agents_snapshot
                                        .first()
                                        .map(|agent| agent.id.clone());
                                    failed_reason = Some(format!(
                                        "프로젝트 소스 변경(.agentCompany/ 밖) 또는 outputDir 산출물 변경이 감지되지 않았습니다. 신규 내부 상태 변경: {}",
                                        runtime_summary
                                    ));
                                } else if new_source_paths.is_empty() {
                                    let summary =
                                        summarize_paths(&new_artifact_paths, 8);
                                    for agent in &selected_agents_snapshot {
                                        push_agent_stream_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            &agent.id,
                                            "work-change-verifier",
                                            "system",
                                            format!(
                                                "WORK 비코드 결과 확인(병렬): output artifact changes={}",
                                                summary
                                            ),
                                        );
                                    }
                                } else {
                                    let summary = summarize_paths(&new_source_paths, 8);
                                    for agent in &selected_agents_snapshot {
                                        push_agent_stream_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            &agent.id,
                                            "work-change-verifier",
                                            "system",
                                            format!("WORK 소스 변경 확인(병렬): {}", summary),
                                        );
                                    }
                                }
                            } else {
                                for agent in &selected_agents_snapshot {
                                    push_agent_stream_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        &agent.id,
                                        "work-change-verifier",
                                        "system",
                                        "WORK 소스 변경 검증을 건너뜀(병렬): git 상태를 읽지 못했습니다.",
                                    );
                                }
                            }
                        }
                    } else if let Some(selected_agent_snapshot) =
                        selected_agents_snapshot.first().cloned()
                    {
                        let auto_outcome = execute_auto_stage_command(
                            &args.push_tx,
                            &args.execution_state,
                            &args.workdir,
                            &task_snapshot,
                            &stage_snapshot,
                            &selected_agent_snapshot,
                            &operating_mode_snapshot,
                            &policy_hash_snapshot,
                            &execution_settings,
                            true,
                        )
                        .await;
                        if !auto_outcome.is_success() {
                            failed_agent_id = Some(selected_agent_snapshot.id.clone());
                            failed_reason = Some(
                                auto_outcome
                                    .message()
                                    .unwrap_or("원인을 확인할 수 없습니다.")
                                    .to_string(),
                            );
                        }
                    }

                if let Some(reason) = failed_reason.as_deref() {
                        active_task.status = "blocked".to_string();
                        let active_task_snapshot = active_task.clone();
                        let active_work_id = active_task_snapshot.work_id.clone();
                        let active_title = active_task_snapshot.title.clone();
                        let active_risk_level = normalize_task_risk(&active_task_snapshot);
                        let mut readjust_task: Option<WorkTask> = None;

                        if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                            let failed_agent = failed_agent_id
                                .clone()
                                .or_else(|| {
                                    selected_agents_snapshot
                                        .first()
                                        .map(|agent| agent.id.clone())
                                })
                                .unwrap_or_else(|| "unknown-agent".to_string());
                            let blocked_event = RuntimeEvent {
                                timestamp: Utc::now().to_rfc3339(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: failed_agent,
                                workdir: workdir_string.clone(),
                                work_id: active_work_id.clone(),
                                operating_mode: operating_mode_snapshot.clone(),
                                risk_level: active_risk_level.clone(),
                                policy_hash: policy_hash_snapshot.clone(),
                                title: Some(active_title.clone()),
                                message: format!("{} 자동 실행 실패: {}", stage_execution_key, reason),
                                source: Some("auto-cli".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = blocked_event.timestamp.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let blocked_live_state = LiveStateFile {
                                active_task: Some(active_task_snapshot.clone()),
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args
                                .repository
                                .write_live_state(&args.paths, &blocked_live_state)
                                .await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "stage.execution.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                    "blockedType": "stage-cli-failure",
                                    "stage": stage_execution_key.clone(),
                                    "agent": blocked_event.agent,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let blocked_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, blocked_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &blocked_line);

                            if stage_execution_key == "WORK"
                                && !has_open_readjustment_task(&tasks, &active_work_id)
                            {
                                let new_work_id =
                                    next_readjustment_work_id(&tasks, &active_work_id);
                                let readjust = build_readjustment_task(
                                    &active_task_snapshot,
                                    new_work_id.clone(),
                                    reason,
                                );
                                tasks.push(readjust.clone());
                                readjust_task = Some(readjust.clone());

                                let readjust_event = RuntimeEvent {
                                    timestamp: Utc::now().to_rfc3339(),
                                    level: "info".to_string(),
                                    stage: "PLAN".to_string(),
                                    agent: "chief-integration".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: readjust.work_id.clone(),
                                    operating_mode: operating_mode_snapshot.clone(),
                                    risk_level: normalize_task_risk(&readjust),
                                    policy_hash: policy_hash_snapshot.clone(),
                                    title: Some(readjust.title.clone()),
                                    message: format!(
                                        "기존 work {} 직접 보정 금지. 재조정을 위한 새 task {} 생성",
                                        active_work_id, readjust.work_id
                                    ),
                                    source: Some("readjustment-task".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = readjust_event.timestamp.clone();

                                recent_events.insert(0, readjust_event.clone());
                                recent_events.truncate(20);

                                let readjust_live_state = LiveStateFile {
                                    active_task: Some(readjust.clone()),
                                    last_event: Some(readjust_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &readjust_event).await;
                                let _ = args
                                    .repository
                                    .write_runtime_state(&args.paths, &runtime_state)
                                    .await;
                                let _ = args
                                    .repository
                                    .write_live_state(&args.paths, &readjust_live_state)
                                    .await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "task.readjustment.created",
                                        "timestamp": readjust_event.timestamp,
                                        "workdir": readjust_event.workdir,
                                        "fromWorkId": active_work_id,
                                        "workId": readjust_event.work_id,
                                        "directiveId": readjust.directive_id,
                                        "operatingMode": readjust_event.operating_mode,
                                        "riskLevel": readjust_event.risk_level,
                                        "policyHash": readjust_event.policy_hash,
                                        "reason": reason,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let readjust_line = format!(
                                    "[{}] [{}] {}",
                                    readjust_event.timestamp, readjust_event.agent, readjust_event.message
                                );
                                push_stdout(&args.logs, readjust_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &readjust_line,
                                );
                            }
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }

                        last_blocked_transition = Some(blocked_key);
                        if let Some(new_task) = readjust_task {
                            if let Some(index) = tasks
                                .iter()
                                .position(|task| task.work_id == new_task.work_id)
                            {
                                task_index = index;
                                stage_index = 0;
                            }
                        } else {
                            stage_index = 0;
                            task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                                .unwrap_or(tasks.len());
                        }
                        let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                        continue;
                    }

                    let blocked_suffix = format!("::{}_EXECUTION", stage_execution_key);
                    if last_blocked_transition
                        .as_deref()
                        .is_some_and(|value| value.ends_with(blocked_suffix.as_str()))
                    {
                        last_blocked_transition = None;
                    }
                }

                match archive_stage_record_to_history(
                    &args.workdir,
                    active_task,
                    stage,
                    &selected_agents,
                    &operating_mode,
                    &policy_hash,
                )
                .await
                {
                    Ok(Some(history_path)) => {
                        let relative_path = history_path
                            .strip_prefix(&args.workdir)
                            .unwrap_or(history_path.as_path())
                            .to_string_lossy()
                            .to_string();
                        let line = format!(
                            "[{}] [history-archive] {} {} -> {}",
                            Utc::now().to_rfc3339(),
                            active_task.work_id,
                            stage,
                            relative_path
                        );
                        push_stdout(&args.logs, line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &line);

                        match reindex_rag_history_domain(
                            args.config.rag_engine_root.as_ref(),
                            &args.workdir,
                            &args.paths.company_dir,
                        )
                        .await
                        {
                            Ok(summary) => {
                                let msg = format!(
                                    "[{}] [history-reindex] {}",
                                    Utc::now().to_rfc3339(),
                                    summary
                                );
                                push_stdout(&args.logs, msg.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &msg);
                            }
                            Err(err) => {
                                let msg = format!(
                                    "[history-reindex] history 도메인 재인덱싱 실패(비차단): {}",
                                    err
                                );
                                push_stderr(&args.logs, msg.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stderr", &msg);
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let line = format!(
                            "history archive write failed (workId={}, stage={}): {}",
                            active_task.work_id, stage, err
                        );
                        push_stderr(&args.logs, line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &line);
                    }
                }

                if stage_index < STAGES.len() - 1 {
                    stage_index += 1;
                }
                let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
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
    let tasks = repository.read_tasks(paths).await.unwrap_or_default();

    let snapshot = RuntimeSnapshot {
        workdir: Some(workdir.to_string()),
        initialized: repository.workspace_exists(Path::new(workdir)).await,
        is_running,
        runtime_state,
        live_state,
        events,
        stdout: log_values.stdout_vec(),
        stderr: log_values.stderr_vec(),
        tasks,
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
