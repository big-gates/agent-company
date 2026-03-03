use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    application::errors::ApplicationError,
    domain::runtime::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
};

fn default_org_level() -> String {
    String::new()
}

fn default_cli_timeout_ms() -> u64 {
    3_600_000
}

fn default_base_branch() -> String {
    "main".to_string()
}

fn default_auto_plan_model_scaling() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeExecutionSettings {
    #[serde(default = "default_cli_timeout_ms")]
    pub cli_timeout_ms: u64,
    #[serde(default = "default_base_branch")]
    pub base_branch: String,
    #[serde(default)]
    pub directive_auto_approve: bool,
    #[serde(default)]
    pub codex_extra_args: String,
    #[serde(default)]
    pub claude_extra_args: String,
    #[serde(default)]
    pub gemini_extra_args: String,
    /// Phase 52: PLAN 단계 전용 모델 override (claude 전용).
    /// 예: "claude-opus-4-6" → PLAN 단계에서만 --model claude-opus-4-6 플래그를 주입한다.
    /// None 또는 빈 문자열이면 기본 모델을 사용한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_model_override: Option<String>,
    /// Phase 56: 복잡도 기반 자동 모델 선택 (claude 전용).
    /// true이면 task complexity >= 30 인 PLAN 단계에서 자동으로 claude-opus-4-6을 사용한다.
    /// plan_model_override가 설정된 경우 그것이 우선된다.
    #[serde(default = "default_auto_plan_model_scaling")]
    pub auto_plan_model_scaling: bool,
    /// Phase R1-R3: 추론 프로바이더 ("claude" | "gemini" | "codex").
    /// 추론 사전 분석 및 semantic 품질 평가에 사용할 프로바이더를 지정한다.
    /// 실행 우선순위: binary(CLI) → API key → keyword fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_provider: Option<String>,
    /// Phase R1-R3: 추론 모델 이름 (예: "claude-opus-4-6", "claude-sonnet-4-6").
    /// API 모드에서만 사용되며, CLI 모드에서는 무시된다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_model: Option<String>,
    /// Phase R1-R3: Extended thinking 토큰 예산 (API 모드 전용).
    /// 기본값: 8000. 높을수록 더 깊은 추론이 가능하지만 비용이 증가한다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_thinking_budget: Option<u32>,
}

impl Default for RuntimeExecutionSettings {
    fn default() -> Self {
        Self {
            cli_timeout_ms: default_cli_timeout_ms(),
            base_branch: default_base_branch(),
            // PLAN→WORK→REVIEW→COMPOUND 전 스테이지 승인 이벤트를 자동 생성해
            // 수동 개입 없이 한 사이클이 완주되도록 한다.
            directive_auto_approve: true,
            // -s danger-full-access : 샌드박스 확인 프롬프트 없이 파일 읽기/쓰기를
            //   허용한다. stdin=/dev/null 환경에서 인터랙티브 승인이 불가하므로 필수.
            codex_extra_args: "-s danger-full-access".to_string(),
            // -p                       : TUI 없이 결과만 출력하는 비대화형 모드
            // --dangerously-skip-permissions : stdin=/dev/null 환경에서 권한 요청
            //   프롬프트를 건너뛴다 (자동 에이전트 실행 컨텍스트에서 필수)
            claude_extra_args: "-p --dangerously-skip-permissions".to_string(),
            // -y : YOLO 모드 — 모든 도구 액션을 자동 승인
            // -p : 비대화형 헤드리스 모드. 반드시 마지막에 위치해야 하며
            //      바로 다음 인자를 프롬프트 값으로 받는다 (gemini -y -p <prompt>)
            gemini_extra_args: "-y -p".to_string(),
            plan_model_override: None,
            auto_plan_model_scaling: false,
            reasoning_provider: None,
            reasoning_model: None,
            reasoning_thinking_budget: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RuntimePaths {
    pub workdir: PathBuf,
    pub company_dir: PathBuf,
    pub guideline_path: PathBuf,
    pub config_path: PathBuf,
    pub tasks_path: PathBuf,
    pub events_path: PathBuf,
    pub runtime_state_path: PathBuf,
    pub live_state_path: PathBuf,
    /// WORK 단계 전체 출력(stdout+stderr)을 실시간으로 기록하는 파일.
    /// WORK 단계 시작 시 초기화(truncate)되며, "터미널 열기" 기능이 이 파일을 읽는다.
    pub latest_log_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserSettings {
    pub workdir: Option<String>,
    #[serde(default)]
    pub workdirs: Vec<String>,
    #[serde(default)]
    pub execution: RuntimeExecutionSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserAgent {
    pub id: String,
    pub r#type: String,
    pub display_name: String,
    pub persona_summary: String,
    #[serde(default = "default_org_level")]
    pub org_level: String,
    pub role_name: String,
    pub primary_goal: String,
    #[serde(default)]
    pub reports_to: Option<String>,
    pub created_at: String,
    // AGENTS.md Section 4 — persona minimum fields
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strengths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub primary_kpis: Vec<String>,
    /// Phase 59: Per-agent model override.
    /// For claude: if None, auto-select by org_level (chief→opus, lead→sonnet, member→haiku).
    /// For codex/gemini: if Some, inject --model flag; if None, use CLI default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
    /// Domain specialization: "development", "marketing", "business", "data", "content".
    /// Used to inject domain-specific system prompt instructions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserLayoutPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserLayoutSize {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserLayout {
    #[serde(default)]
    pub positions: BTreeMap<String, RuntimeUserLayoutPoint>,
    #[serde(default)]
    pub sizes: BTreeMap<String, RuntimeUserLayoutSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserAgents {
    #[serde(default)]
    pub workdirs: BTreeMap<String, Vec<RuntimeUserAgent>>,
    #[serde(default)]
    pub layouts: BTreeMap<String, RuntimeUserLayout>,
}

#[derive(Debug, Clone)]
pub struct LlmGenerationInput {
    pub guideline_excerpt: String,
    pub stage: String,
    pub agent: String,
    pub role: String,
    pub workdir: String,
    pub operating_mode: String,
    pub risk_level: String,
    pub policy_hash: String,
    pub stage_intent: String,
    pub work_id: String,
    pub title: String,
    pub dod_summary: String,
    pub role_prompt: String,
    pub role_prompt_version: String,
}

/// 워크스페이스 초기화 모드
#[derive(Debug, Clone, PartialEq)]
pub enum ResetMode {
    /// 최초 init 또는 단순 재시작 — 아무것도 삭제하지 않는다
    None,
    /// 소프트 리셋 — knowledge-base/history/ 와 rag-engine-data/ 를 보존하고
    /// 바이너리 템플릿(knowledge-base 기본 파일, rag-agent-core, AGENTS.md 등)만 갱신한다
    Soft,
    /// 하드 리셋 — .agentCompany/ 전체를 삭제하고 완전히 재생성한다
    Hard,
}

#[async_trait]
pub trait RuntimeRepository: Send + Sync {
    async fn init_workspace(
        &self,
        workdir: PathBuf,
        reset: ResetMode,
    ) -> Result<(), ApplicationError>;
    /// 런타임 템플릿(knowledge-base, rag-agent-core, AGENTS.md) 버전/지문을 검사해
    /// 현재 바이너리와 불일치하면 데이터 유지 모드(ResetMode::None)로 자동 동기화한다.
    /// 반환값: 실제 동기화가 수행되면 true, 이미 최신이면 false.
    async fn sync_workspace_templates_if_needed(
        &self,
        workdir: PathBuf,
    ) -> Result<bool, ApplicationError>;
    async fn workspace_exists(&self, workdir: &Path) -> bool;
    async fn read_tasks(&self, paths: &RuntimePaths) -> Result<Vec<WorkTask>, ApplicationError>;
    async fn write_tasks(
        &self,
        paths: &RuntimePaths,
        tasks: &[WorkTask],
    ) -> Result<(), ApplicationError>;
    async fn append_event(
        &self,
        paths: &RuntimePaths,
        event: &RuntimeEvent,
    ) -> Result<(), ApplicationError>;
    async fn write_runtime_state(
        &self,
        paths: &RuntimePaths,
        state: &RuntimeStateFile,
    ) -> Result<(), ApplicationError>;
    async fn write_live_state(
        &self,
        paths: &RuntimePaths,
        state: &LiveStateFile,
    ) -> Result<(), ApplicationError>;
    async fn read_runtime_state_value(
        &self,
        paths: &RuntimePaths,
    ) -> Result<Option<Value>, ApplicationError>;
    async fn read_live_state_value(
        &self,
        paths: &RuntimePaths,
    ) -> Result<Option<Value>, ApplicationError>;
    async fn read_events_tail(
        &self,
        paths: &RuntimePaths,
        limit: usize,
    ) -> Result<Vec<RuntimeEvent>, ApplicationError>;
    async fn read_user_settings(&self) -> Result<RuntimeUserSettings, ApplicationError>;
    async fn write_user_settings(
        &self,
        settings: &RuntimeUserSettings,
    ) -> Result<(), ApplicationError>;
    fn user_settings_path(&self) -> Result<PathBuf, ApplicationError>;
    async fn read_user_agents(&self) -> Result<RuntimeUserAgents, ApplicationError>;
    async fn write_user_agents(&self, agents: &RuntimeUserAgents) -> Result<(), ApplicationError>;
    fn resolve_paths(&self, workdir: PathBuf) -> RuntimePaths;
}

#[async_trait]
pub trait LlmPort: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn model_name(&self) -> String;
    async fn generate_stage_message(
        &self,
        input: LlmGenerationInput,
    ) -> Result<Option<String>, ApplicationError>;
}
