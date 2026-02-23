use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    application::errors::ApplicationError,
    domain::runtime::entities::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
};

fn default_org_level() -> String {
    String::new()
}

fn default_cli_timeout_ms() -> u64 {
    3_600_000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeExecutionSettings {
    #[serde(default = "default_cli_timeout_ms")]
    pub cli_timeout_ms: u64,
    #[serde(default)]
    pub directive_auto_approve: bool,
    #[serde(default)]
    pub codex_extra_args: String,
    #[serde(default)]
    pub claude_extra_args: String,
    #[serde(default)]
    pub gemini_extra_args: String,
}

impl Default for RuntimeExecutionSettings {
    fn default() -> Self {
        Self {
            cli_timeout_ms: default_cli_timeout_ms(),
            directive_auto_approve: false,
            codex_extra_args: String::new(),
            claude_extra_args: String::new(),
            gemini_extra_args: String::new(),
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

#[async_trait]
pub trait RuntimeRepository: Send + Sync {
    async fn init_workspace(&self, workdir: PathBuf, reset: bool) -> Result<(), ApplicationError>;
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
