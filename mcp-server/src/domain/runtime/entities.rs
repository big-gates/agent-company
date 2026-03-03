use serde::{Deserialize, Serialize};

fn default_workdir() -> String {
    String::new()
}

fn default_operating_mode() -> String {
    "adaptive".to_string()
}

fn default_risk_level() -> String {
    "unknown".to_string()
}

fn default_policy_hash() -> String {
    "unknown".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkTask {
    pub work_id: String,
    pub title: String,
    pub dod: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verification_commands: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub non_goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_execution_mode: Option<String>,
    pub assignee: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directive_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_by: Option<String>,
    /// Execution mode determined by complexity: "solo", "standard", "full"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvent {
    pub timestamp: String,
    pub level: String,
    pub stage: String,
    pub agent: String,
    #[serde(default = "default_workdir")]
    pub workdir: String,
    pub work_id: String,
    #[serde(default = "default_operating_mode")]
    pub operating_mode: String,
    #[serde(default = "default_risk_level")]
    pub risk_level: String,
    #[serde(default = "default_policy_hash")]
    pub policy_hash: String,
    pub title: Option<String>,
    pub message: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStateFile {
    pub status: String,
    pub updated_at: String,
    pub active_workdir: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guideline_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processed_events: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "llmEnabled")]
    pub stage_message_generation_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", alias = "llmModel")]
    pub stage_message_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_prompt_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveStateFile {
    pub active_task: Option<WorkTask>,
    pub last_event: Option<RuntimeEvent>,
    pub recent_events: Vec<RuntimeEvent>,
}
