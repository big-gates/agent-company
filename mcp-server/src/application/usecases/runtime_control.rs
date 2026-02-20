use std::{
    collections::{HashMap, HashSet, VecDeque},
    env,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chrono::Utc;
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::{Mutex, RwLock, broadcast, oneshot},
    task::JoinHandle,
};
use tracing::{error, warn};

use crate::{
    application::{
        dto::{
            envelope::build_envelope,
            runtime::{
                ProviderStatusItem, RuntimeAgentGuidelineRoleItem, RuntimeAgentGuidelinesResponse,
                RuntimeAgentMessageResponse, RuntimeAgentStreamPayload, RuntimeApprovalRuleItem,
                RuntimeApprovalValidateApprover, RuntimeApprovalValidateResponse,
                RuntimeCommandResponse, RuntimeErrorPayload, RuntimeLogPayload,
                RuntimeMetricsResponse, RuntimeOperatingModeResponse, RuntimeOrgChartGroupItem,
                RuntimeOrgChartNodeItem, RuntimeOrgChartResponse, RuntimeProvidersResponse,
                RuntimeSettingsResponse, RuntimeSnapshot, RuntimeUserApprovalResponse,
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
        self.reconcile_always_on_runtimes(&normalized.workdirs)
            .await;

        Ok(RuntimeSettingsResponse {
            workdir: normalized.workdir,
            workdirs: normalized.workdirs,
            settings_path: settings_path.to_string_lossy().to_string(),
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
        } = input;
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_org_level = normalize_org_level(&org_level)?;
        let normalized_reports_to = normalize_optional_agent_reference(reports_to, "reportsTo")?;

        let agent = RuntimeUserAgent {
            id: uuid::Uuid::new_v4().to_string(),
            r#type: normalize_agent_type(&agent_type)?,
            display_name: normalize_agent_field(&display_name, "displayName")?,
            persona_summary: normalize_agent_field(&persona_summary, "personaSummary")?,
            org_level: normalized_org_level,
            role_name: normalize_agent_field(&role_name, "roleName")?,
            primary_goal: normalize_agent_field(&primary_goal, "primaryGoal")?,
            reports_to: normalized_reports_to,
            created_at: Utc::now().to_rfc3339(),
        };

        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(key).or_default();
        let mut next_bucket = bucket.clone();
        next_bucket.retain(|item| item.id != agent.id);
        next_bucket.insert(0, agent.clone());
        validate_agent_topology(&next_bucket)?;
        *bucket = next_bucket;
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
            reports_to,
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
        if let Some(value) = reports_to {
            bucket[index].reports_to = normalize_optional_agent_reference(value, "reportsTo")?;
        }
        if bucket[index].org_level == "chief" {
            bucket[index].reports_to = None;
        }

        validate_agent_topology(bucket)?;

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

        let Some(index) = bucket.iter().position(|item| item.id == normalized_id) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };
        let removed = bucket.remove(index);
        let parent_level_by_id: HashMap<String, String> = bucket
            .iter()
            .map(|agent| (agent.id.clone(), agent.org_level.clone()))
            .collect();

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
            child.reports_to = inherited_parent;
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
        Ok(())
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
        reset: bool,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let normalized_key = runtime_workdir_key(&normalized);
        if reset {
            let _ = self.stop(Some(normalized_key.clone())).await?;
        }

        self.repository
            .init_workspace(normalized.clone(), reset)
            .await?;
        self.start(normalized_key).await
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
            llm_enabled: Some(self.llm.is_enabled()),
            llm_model: Some(self.llm.model_name()),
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
        let loop_paths = paths.clone();
        let loop_workdir = normalized.clone();
        let loop_config = self.config.clone();
        let loop_logs = logs.clone();

        let join_handle = tokio::spawn(async move {
            run_runtime_loop(RuntimeLoopArgs {
                repository: loop_repo,
                llm: loop_llm,
                push_tx: loop_push_tx,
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
            let active = {
                let mut state = self.state.lock().await;
                state
                    .active_runtimes
                    .retain(|_, runtime| !runtime.join_handle.is_finished());
                let active = state.active_runtimes.remove(&requested_key);
                if active.is_some() {
                    state.active_commands.retain(|_, command| {
                        runtime_workdir_key(&command.workdir) != requested_key
                    });
                }
                if state.last_active_workdir.as_deref() == Some(requested_key.as_str()) {
                    state.last_active_workdir = state
                        .active_runtimes
                        .iter()
                        .find(|(_, runtime)| !runtime.join_handle.is_finished())
                        .map(|(workdir, _)| workdir.clone());
                }
                active
            };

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

        let (targets, response_target, runtimes_to_stop) = {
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
            state.active_commands.retain(|_, command| {
                let command_workdir_key = runtime_workdir_key(&command.workdir);
                !target_set.contains(&command_workdir_key)
            });
            state.last_active_workdir = state
                .active_runtimes
                .iter()
                .find(|(_, runtime)| !runtime.join_handle.is_finished())
                .map(|(workdir, _)| workdir.clone());

            (running_keys, response_target, runtimes)
        };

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
            .send("USER_CANCEL".to_string())
            .map_err(|_| ApplicationError::Validation("이미 종료된 명령입니다.".to_string()))?;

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
            "member" => lead_fallback
                .clone()
                .filter(|id| id != &agent.id)
                .or_else(|| chief_fallback.clone().filter(|id| id != &agent.id)),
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
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "member") {
            return Ok(agent);
        }
        if let Some(agent) = find_first_agent(agents, |agent| agent.org_level == "lead") {
            return Ok(agent);
        }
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
    paths.company_dir.join("docs").join("AGENTS.md")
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
        "member" => parent_org_level == "lead" || parent_org_level == "chief",
        _ => false,
    }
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
    }
}

struct RuntimeLoopArgs {
    repository: Arc<dyn RuntimeRepository>,
    llm: Arc<dyn LlmPort>,
    push_tx: broadcast::Sender<WsPushEvent>,
    paths: RuntimePaths,
    workdir: PathBuf,
    logs: Arc<RwLock<LogBuffers>>,
    config: RuntimeConfig,
    guideline_content: String,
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
        guideline_path: Some(
            runtime_guideline_path_for_paths(&args.paths)
                .to_string_lossy()
                .to_string(),
        ),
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
    let mut last_blocked_transition: Option<String> = None;
    let mut last_policy_hash: Option<String> = None;
    let mut policy_reapproval_work_id: Option<String> = None;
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

                    let _ = active_task;
                    stage_index = 0;
                    task_index += 1;
                    if task_index >= tasks.len() {
                        task_index = 0;
                        for task in &mut tasks {
                            task.status = "pending".to_string();
                        }
                    }
                    let _ = args.repository.write_tasks(&args.paths, &tasks).await;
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
                let selected_agent = match resolve_stage_executor(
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
                let agent = selected_agent.id.clone();

                transition_task_status(active_task, stage);

                let mut message = default_stage_message(active_task, stage);
                let mut source = Some("template".to_string());

                if args.llm.is_enabled() {
                    let role = selected_agent.org_level.clone();
                    let dod_summary = active_task.dod.join(", ");
                    let llm_input = LlmGenerationInput {
                        guideline_excerpt: args.guideline_content.clone(),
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
                            push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        }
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
                    risk_level: RISK_LEVEL_UNKNOWN.to_string(),
                    policy_hash: policy_hash.clone(),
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
                let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                let _ = args.repository.write_live_state(&args.paths, &live_state).await;

                let log_line = format!("[{}] [{}] {}", event.timestamp, event.agent, event.message);
                push_stdout(&args.logs, log_line.clone()).await;
                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, true).await;

                if stage_index < STAGES.len() - 1 {
                    stage_index += 1;
                }
                let _ = args.repository.write_tasks(&args.paths, &tasks).await;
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
