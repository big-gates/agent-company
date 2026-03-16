//! Data migration from legacy single-workspace format to the new multi-project
//! department-based structure.
//!
//! Legacy layout:
//! ```text
//! ~/.agentCompany/
//! ├── settings.json   { workdir, directiveAutoApprove, ... }
//! └── agents.json     { workdirs: { "/path": { agents: [...] } } }
//! ```
//!
//! New layout:
//! ```text
//! ~/.agentCompany/
//! ├── config.json             { version: 2, migrated_at }
//! └── projects/{id}/
//!     ├── project.json
//!     └── departments/{id}/
//!         ├── department.json
//!         └── agents/{id}.json
//! ```

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tracing::info;
use uuid::Uuid;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, project_store::ProjectStore,
};
use crate::domain::project::entities::*;

// ---------------------------------------------------------------------------
// Legacy data structures
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacySettings {
    #[serde(default)]
    workdir: Option<String>,
    #[serde(default)]
    directive_auto_approve: Option<bool>,
    #[serde(default)]
    claude_extra_args: Option<String>,
    #[serde(default)]
    gemini_extra_args: Option<String>,
    #[serde(default)]
    codex_extra_args: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LegacyAgentsFile {
    #[serde(default)]
    workdirs: std::collections::HashMap<String, LegacyWorkdirAgents>,
}

/// The workdir value can be either `[...agents]` (array directly)
/// or `{ "agents": [...] }` (wrapped object). Support both.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum LegacyWorkdirAgents {
    Array(Vec<LegacyAgent>),
    Object {
        #[serde(default)]
        agents: Vec<LegacyAgent>,
    },
}

impl LegacyWorkdirAgents {
    fn agents(self) -> Vec<LegacyAgent> {
        match self {
            Self::Array(v) => v,
            Self::Object { agents } => agents,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyAgent {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default, alias = "type")]
    agent_type: Option<String>,
    #[serde(default)]
    org_level: Option<String>,
    #[serde(default)]
    role_name: Option<String>,
    #[serde(default)]
    model_override: Option<String>,
}

// ---------------------------------------------------------------------------
// Migration config marker
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
pub struct MigrationConfig {
    pub version: u32,
    pub migrated_at: Option<String>,
}

impl Default for MigrationConfig {
    fn default() -> Self {
        Self {
            version: 1,
            migrated_at: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Migration result
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct MigrationResult {
    pub projects_created: u32,
    pub departments_created: u32,
    pub agents_migrated: u32,
    pub skipped_reason: Option<String>,
}

// ---------------------------------------------------------------------------
// Public migration entry point
// ---------------------------------------------------------------------------

/// Check if migration is needed and perform it if so.
///
/// Returns `Ok(None)` if no legacy data exists or already migrated.
/// Returns `Ok(Some(result))` with migration stats on success.
pub async fn migrate_legacy_data(base_dir: &Path) -> Result<Option<MigrationResult>> {
    // Check if already migrated (version >= 2)
    let config_path = base_dir.join("config.json");
    if config_path.exists() {
        let raw = tokio::fs::read_to_string(&config_path).await?;
        if let Ok(config) = serde_json::from_str::<MigrationConfig>(&raw) {
            if config.version >= 2 {
                info!("data already migrated (version {})", config.version);
                return Ok(None);
            }
        }
    }

    // Check for legacy data
    let settings_path = base_dir.join("settings.json");
    let agents_path = base_dir.join("agents.json");

    if !settings_path.exists() && !agents_path.exists() {
        info!("no legacy data found, skipping migration");
        // Write config so we don't check again
        write_migration_config(base_dir, 2).await?;
        return Ok(None);
    }

    info!("legacy data detected, starting migration");
    let result = perform_migration(base_dir, &settings_path, &agents_path).await?;

    // Write migration config
    write_migration_config(base_dir, 2).await?;

    info!(
        projects = result.projects_created,
        departments = result.departments_created,
        agents = result.agents_migrated,
        "migration completed"
    );
    Ok(Some(result))
}

/// Check migration status without performing migration.
pub async fn check_migration_status(base_dir: &Path) -> MigrationStatus {
    let config_path = base_dir.join("config.json");
    if config_path.exists() {
        if let Ok(raw) = tokio::fs::read_to_string(&config_path).await {
            if let Ok(config) = serde_json::from_str::<MigrationConfig>(&raw) {
                if config.version >= 2 {
                    return MigrationStatus::Migrated {
                        version: config.version,
                        migrated_at: config.migrated_at,
                    };
                }
            }
        }
    }

    let settings_path = base_dir.join("settings.json");
    let agents_path = base_dir.join("agents.json");

    if settings_path.exists() || agents_path.exists() {
        MigrationStatus::LegacyDataFound
    } else {
        MigrationStatus::Clean
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum MigrationStatus {
    Clean,
    LegacyDataFound,
    Migrated {
        version: u32,
        migrated_at: Option<String>,
    },
}

// ---------------------------------------------------------------------------
// Internal implementation
// ---------------------------------------------------------------------------

async fn perform_migration(
    base_dir: &Path,
    settings_path: &Path,
    agents_path: &Path,
) -> Result<MigrationResult> {
    let project_store = ProjectStore::new(base_dir.to_path_buf());
    let dept_store = DepartmentStore::new(base_dir.to_path_buf());
    let agent_store = AgentStore::new(base_dir.to_path_buf());

    // 1. Read legacy settings
    let legacy_settings = if settings_path.exists() {
        let raw = tokio::fs::read_to_string(settings_path).await?;
        serde_json::from_str::<LegacySettings>(&raw)
            .context("failed to parse legacy settings.json")?
    } else {
        LegacySettings {
            workdir: None,
            directive_auto_approve: None,
            claude_extra_args: None,
            gemini_extra_args: None,
            codex_extra_args: None,
        }
    };

    // 2. Read legacy agents
    let mut legacy_agents_file = if agents_path.exists() {
        let raw = tokio::fs::read_to_string(agents_path).await?;
        serde_json::from_str::<LegacyAgentsFile>(&raw)
            .context("failed to parse legacy agents.json")?
    } else {
        LegacyAgentsFile {
            workdirs: std::collections::HashMap::new(),
        }
    };

    let now = Utc::now();
    let mut projects_created: u32 = 0;
    let mut departments_created: u32 = 0;
    let mut agents_migrated: u32 = 0;

    // 3. Create a project per unique workdir (or a single default project)
    let workdirs: Vec<String> = if legacy_agents_file.workdirs.is_empty() {
        // Fallback: use the workdir from settings
        legacy_settings.workdir.map(|w| vec![w]).unwrap_or_default()
    } else {
        legacy_agents_file.workdirs.keys().cloned().collect()
    };

    if workdirs.is_empty() {
        return Ok(MigrationResult {
            projects_created: 0,
            departments_created: 0,
            agents_migrated: 0,
            skipped_reason: Some("no workdirs found in legacy data".into()),
        });
    }

    // Create one project for all workdirs (or one per workdir if multiple)
    let project_name = if workdirs.len() == 1 {
        // Derive name from workdir
        let workdir = &workdirs[0];
        Path::new(workdir)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Migrated Project")
            .to_string()
    } else {
        "Migrated Project".to_string()
    };

    let project = Project {
        id: Uuid::new_v4().to_string(),
        name: project_name,
        description: Some("Auto-migrated from legacy single-workspace format".into()),
        created_at: now,
        updated_at: now,
        settings: ProjectSettings {
            auto_approve_proposals: legacy_settings.directive_auto_approve.unwrap_or(false),
            ..Default::default()
        },
    };

    project_store.ensure_dirs(&project.id).await?;
    project_store.save_project(&project).await?;
    projects_created += 1;

    // 4. Create a department per workdir
    for workdir_str in &workdirs {
        let workdir_path = PathBuf::from(workdir_str);

        // Infer category from directory name
        let dir_name = workdir_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("main");
        let category = infer_category(dir_name);

        let dept = Department {
            id: Uuid::new_v4().to_string(),
            project_id: project.id.clone(),
            name: dir_name.to_string(),
            description: Some(format!("Migrated from workdir: {workdir_str}")),
            category,
            workdir: workdir_path.clone(),
            created_at: now,
            updated_at: now,
            settings: DepartmentSettings::default(),
        };

        dept_store.ensure_dirs(&project.id, &dept.id).await?;
        dept_store.save_department(&dept).await?;
        departments_created += 1;

        // 5. Migrate agents for this workdir
        if let Some(workdir_agents) = legacy_agents_file.workdirs.remove(workdir_str) {
            for legacy_agent in &workdir_agents.agents() {
                let agent_type = legacy_agent
                    .agent_type
                    .as_deref()
                    .unwrap_or("claude")
                    .parse::<AgentType>()
                    .unwrap_or(AgentType::Claude);

                let role_name = legacy_agent
                    .role_name
                    .clone()
                    .or_else(|| {
                        legacy_agent
                            .org_level
                            .as_ref()
                            .map(|level| match level.as_str() {
                                "chief" => "strategy-lead".to_string(),
                                "lead" => "tech-lead".to_string(),
                                "member" => "developer".to_string(),
                                other => other.to_string(),
                            })
                    })
                    .unwrap_or_else(|| "developer".to_string());

                let agent_name = legacy_agent
                    .display_name
                    .clone()
                    .unwrap_or_else(|| format!("{} Agent", agent_type));

                let extra_cli_args = match agent_type {
                    AgentType::Claude => legacy_settings.claude_extra_args.clone(),
                    AgentType::Gemini => legacy_settings.gemini_extra_args.clone(),
                    AgentType::Codex => legacy_settings.codex_extra_args.clone(),
                };

                let agent = Agent {
                    id: Uuid::new_v4().to_string(),
                    department_id: dept.id.clone(),
                    project_id: project.id.clone(),
                    name: agent_name,
                    agent_type,
                    role: AgentRole {
                        name: role_name,
                        description: String::new(),
                        capabilities: vec![],
                    },
                    model_override: legacy_agent.model_override.clone(),
                    is_active: true,
                    created_at: now,
                    settings: AgentSettings {
                        extra_cli_args,
                        ..Default::default()
                    },
                };

                agent_store.save_agent(&agent).await?;
                agents_migrated += 1;
            }
        }
    }

    Ok(MigrationResult {
        projects_created,
        departments_created,
        agents_migrated,
        skipped_reason: None,
    })
}

fn infer_category(dir_name: &str) -> DepartmentCategory {
    let lower = dir_name.to_ascii_lowercase();
    match lower.as_str() {
        s if s.contains("backend") || s.contains("server") || s.contains("api") => {
            DepartmentCategory::Backend
        }
        s if s.contains("frontend") || s.contains("web") || s.contains("ui") => {
            DepartmentCategory::Frontend
        }
        s if s.contains("mobile") || s.contains("android") || s.contains("ios") => {
            DepartmentCategory::Mobile
        }
        s if s.contains("ml")
            || s.contains("machine")
            || s.contains("ai")
            || s.contains("data") =>
        {
            DepartmentCategory::Ml
        }
        s if s.contains("devops") || s.contains("infra") || s.contains("deploy") => {
            DepartmentCategory::DevOps
        }
        s if s.contains("qa") || s.contains("test") || s.contains("quality") => {
            DepartmentCategory::Qa
        }
        s if s.contains("design") => DepartmentCategory::Design,
        s if s.contains("finance") || s.contains("accounting") => DepartmentCategory::Finance,
        s if s.contains("business") || s.contains("sales") => DepartmentCategory::Business,
        s if s.contains("marketing") => DepartmentCategory::Marketing,
        _ => DepartmentCategory::Custom("general".to_string()),
    }
}

async fn write_migration_config(base_dir: &Path, version: u32) -> Result<()> {
    let config = MigrationConfig {
        version,
        migrated_at: Some(Utc::now().to_rfc3339()),
    };
    let config_path = base_dir.join("config.json");
    let json = serde_json::to_string_pretty(&config)?;
    tokio::fs::write(&config_path, json).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_category_from_dir_names() {
        assert_eq!(infer_category("backend"), DepartmentCategory::Backend);
        assert_eq!(infer_category("mcp-server"), DepartmentCategory::Backend);
        assert_eq!(infer_category("web"), DepartmentCategory::Frontend);
        assert_eq!(infer_category("frontend-app"), DepartmentCategory::Frontend);
        assert_eq!(infer_category("android"), DepartmentCategory::Mobile);
        assert_eq!(infer_category("ml-pipeline"), DepartmentCategory::Ml);
        assert_eq!(infer_category("devops"), DepartmentCategory::DevOps);
        assert_eq!(infer_category("qa-tests"), DepartmentCategory::Qa);
        assert_eq!(
            infer_category("my-project"),
            DepartmentCategory::Custom("general".into())
        );
    }

    #[tokio::test]
    async fn migrate_with_no_legacy_data() {
        let tmp = tempfile::tempdir().unwrap();
        let result = migrate_legacy_data(tmp.path()).await.unwrap();
        assert!(result.is_none());

        // Config should be written
        let config_path = tmp.path().join("config.json");
        assert!(config_path.exists());
    }

    #[tokio::test]
    async fn migrate_creates_project_from_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();

        // Create a workdir for migration
        let workdir = tmp.path().join("test-workspace");
        tokio::fs::create_dir_all(&workdir).await.unwrap();

        // Write legacy settings
        let settings = serde_json::json!({
            "workdir": workdir.to_str().unwrap(),
            "directiveAutoApprove": true,
            "claudeExtraArgs": "-p --dangerously-skip-permissions"
        });
        tokio::fs::write(
            base.join("settings.json"),
            serde_json::to_string_pretty(&settings).unwrap(),
        )
        .await
        .unwrap();

        // Write legacy agents
        let agents = serde_json::json!({
            "workdirs": {
                workdir.to_str().unwrap(): {
                    "agents": [
                        {
                            "displayName": "Strategy Chief",
                            "agentType": "claude",
                            "orgLevel": "chief"
                        },
                        {
                            "displayName": "Claude Worker",
                            "agentType": "claude",
                            "orgLevel": "member"
                        }
                    ]
                }
            }
        });
        tokio::fs::write(
            base.join("agents.json"),
            serde_json::to_string_pretty(&agents).unwrap(),
        )
        .await
        .unwrap();

        let result = migrate_legacy_data(base).await.unwrap().unwrap();
        assert_eq!(result.projects_created, 1);
        assert_eq!(result.departments_created, 1);
        assert_eq!(result.agents_migrated, 2);

        // Verify project was created
        let project_store = ProjectStore::new(base.to_path_buf());
        let projects = project_store.list_projects().await.unwrap();
        assert_eq!(projects.len(), 1);
        assert!(projects[0].settings.auto_approve_proposals);

        // Verify agents
        let dept_store = DepartmentStore::new(base.to_path_buf());
        let departments = dept_store.list_departments(&projects[0].id).await.unwrap();
        assert_eq!(departments.len(), 1);

        let agent_store = AgentStore::new(base.to_path_buf());
        let agents = agent_store
            .list_agents(&projects[0].id, &departments[0].id)
            .await
            .unwrap();
        assert_eq!(agents.len(), 2);
    }

    #[tokio::test]
    async fn migrate_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();

        // Write legacy settings
        let settings = serde_json::json!({ "workdir": "/tmp/workspace" });
        tokio::fs::write(
            base.join("settings.json"),
            serde_json::to_string_pretty(&settings).unwrap(),
        )
        .await
        .unwrap();

        // First migration — skipped because workdir doesn't exist in agents.json
        // and the settings workdir doesn't have agents
        let _result1 = migrate_legacy_data(base).await.unwrap();
        // Second call should detect v2 and skip
        let result2 = migrate_legacy_data(base).await.unwrap();
        assert!(result2.is_none());
    }

    #[tokio::test]
    async fn check_migration_status_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let status = check_migration_status(tmp.path()).await;
        assert!(matches!(status, MigrationStatus::Clean));
    }

    #[tokio::test]
    async fn check_migration_status_legacy() {
        let tmp = tempfile::tempdir().unwrap();
        tokio::fs::write(tmp.path().join("settings.json"), "{}")
            .await
            .unwrap();
        let status = check_migration_status(tmp.path()).await;
        assert!(matches!(status, MigrationStatus::LegacyDataFound));
    }
}
