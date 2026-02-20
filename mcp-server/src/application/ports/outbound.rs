use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    application::errors::ApplicationError,
    domain::runtime::entities::{LiveStateFile, RuntimeEvent, RuntimeStateFile, WorkTask},
};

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

#[derive(Debug, Clone)]
pub struct InitWorkspaceResult {
    pub paths: RuntimePaths,
    pub guideline_excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserSettings {
    pub workdir: Option<String>,
    #[serde(default)]
    pub workdirs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct LlmGenerationInput {
    pub guideline_excerpt: String,
    pub stage: String,
    pub agent: String,
    pub role: String,
    pub stage_intent: String,
    pub work_id: String,
    pub title: String,
    pub dod_summary: String,
    pub role_prompt: String,
    pub role_prompt_version: String,
}

#[async_trait]
pub trait RuntimeRepository: Send + Sync {
    async fn init_workspace(
        &self,
        workdir: PathBuf,
        reset: bool,
    ) -> Result<InitWorkspaceResult, ApplicationError>;
    async fn workspace_exists(&self, workdir: &Path) -> bool;
    async fn read_tasks(&self, paths: &RuntimePaths) -> Result<Vec<WorkTask>, ApplicationError>;
    async fn write_tasks(&self, paths: &RuntimePaths, tasks: &[WorkTask]) -> Result<(), ApplicationError>;
    async fn append_event(&self, paths: &RuntimePaths, event: &RuntimeEvent) -> Result<(), ApplicationError>;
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
    async fn read_live_state_value(&self, paths: &RuntimePaths) -> Result<Option<Value>, ApplicationError>;
    async fn read_events_tail(
        &self,
        paths: &RuntimePaths,
        limit: usize,
    ) -> Result<Vec<RuntimeEvent>, ApplicationError>;
    async fn read_user_settings(&self) -> Result<RuntimeUserSettings, ApplicationError>;
    async fn write_user_settings(&self, settings: &RuntimeUserSettings) -> Result<(), ApplicationError>;
    fn user_settings_path(&self) -> Result<PathBuf, ApplicationError>;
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
