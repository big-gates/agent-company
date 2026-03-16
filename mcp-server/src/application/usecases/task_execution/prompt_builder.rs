use std::path::PathBuf;

use crate::domain::project::entities::{Agent, AgentType, Department};
use crate::domain::project::episode::{AgentMemory, InsightType, LearningInsight};
use crate::domain::project::shared_context::SharedContext;
use crate::domain::project::task::Task;

// ---------------------------------------------------------------------------
// Comms context types
// ---------------------------------------------------------------------------

/// Information about the comms system injected into the agent's system prompt.
pub(crate) struct CommsInfo {
    /// Absolute path to this department's comms node directory.
    pub comms_node_path: PathBuf,
    /// Names of other departments the agent can target.
    pub other_dept_names: Vec<String>,
}

/// Comms messages from other departments injected into the task prompt.
pub(crate) struct CommsContext {
    /// (source_dept_name, title, content) from other departments' share/ dirs.
    pub shares: Vec<(String, String, String)>,
    /// (source_dept_name, title, content) from this department's received/ dir.
    pub received: Vec<(String, String, String)>,
}

// ---------------------------------------------------------------------------
// System prompt
// ---------------------------------------------------------------------------

/// Build a system prompt that tells the agent who it is, what department it
/// belongs to, and the basic operating rules.
pub(crate) fn build_system_prompt(
    agent: &Agent,
    dept: &Department,
    project_name: &str,
    comms_info: Option<&CommsInfo>,
    memory: Option<&AgentMemory>,
    autonomy_level: u8,
    insights: &[LearningInsight],
) -> String {
    let capabilities = if agent.role.capabilities.is_empty() {
        String::from("(none specified)")
    } else {
        agent.role.capabilities.join(", ")
    };

    let tech_stack = if dept.settings.tech_stack.is_empty() {
        String::from("(none specified)")
    } else {
        dept.settings.tech_stack.join(", ")
    };

    let mut prompt = format!(
        "You are {name}, a {role} in the {dept} department of project \"{project}\".\n\
         \n\
         Role: {description}\n\
         Capabilities: {capabilities}\n\
         Working directory: {workdir}\n\
         Tech stack: {tech_stack}\n\
         \n\
         Rules:\n\
         - Focus on the assigned task. Do not work outside the scope.\n\
         - Run verification commands after making changes.\n\
         - Report what files you changed and what you did.",
        name = agent.name,
        role = agent.role.name,
        dept = dept.name,
        project = project_name,
        description = agent.role.description,
        capabilities = capabilities,
        workdir = dept.workdir.display(),
        tech_stack = tech_stack,
    );

    if let Some(custom) = &agent.settings.custom_system_prompt {
        prompt.push_str("\n\n");
        prompt.push_str(custom);
    }

    // Learned context from agent memory
    if let Some(mem) = memory {
        prompt.push_str("\n\n## Your learned context\n");
        if !mem.familiar_files.is_empty() {
            let files = mem
                .familiar_files
                .iter()
                .take(10)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            prompt.push_str(&format!("Familiar files: {}\n", files));
        }
        if !mem.conventions.is_empty() {
            let patterns = mem
                .conventions
                .iter()
                .take(5)
                .map(|c| format!("{}: {}", c.pattern, c.description))
                .collect::<Vec<_>>()
                .join("; ");
            prompt.push_str(&format!("Conventions: {}\n", patterns));
        }
        if !mem.preferred_approaches.is_empty() {
            let approaches = mem
                .preferred_approaches
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            prompt.push_str(&format!("Preferred approaches: {}\n", approaches));
        }
    }

    // Autonomy level guidance
    let autonomy_guidance = match autonomy_level {
        0 | 1 => "Ask for clarification before making significant changes.",
        2 => "Make routine decisions autonomously. Flag high-impact changes.",
        3 => "Execute autonomously. Document decisions for post-hoc review.",
        _ => "Full autonomy. Optimize for speed and quality.",
    };
    prompt.push_str(&format!(
        "\n\n## Autonomy level: {}\n{}",
        autonomy_level, autonomy_guidance,
    ));

    // Learning insights
    if !insights.is_empty() {
        prompt.push_str("\n\n## Learning insights\n");
        for insight in insights.iter().take(5) {
            let prefix = match insight.insight_type {
                InsightType::FailurePattern => "WARNING",
                InsightType::FileHotspot => "NOTE",
                InsightType::DurationAnomaly => "NOTE",
                InsightType::CrossDepartmentCorrelation => "CROSS-DEPT",
                InsightType::SuccessPattern => "OK",
            };
            prompt.push_str(&format!("- {}: {}\n", prefix, insight.description));
        }
    }

    // Comms instructions
    if let Some(info) = comms_info {
        let dept_list = if info.other_dept_names.is_empty() {
            "(none)".to_string()
        } else {
            info.other_dept_names.join(", ")
        };
        prompt.push_str(&format!(
            "\n\n\
             ## Inter-department communication\n\
             \n\
             You can communicate with other departments by writing markdown files.\n\
             \n\
             Write files to: {path}/\n\
             - share/   → Share information with other departments\n\
             - propose/ → Propose changes that need other departments to act\n\
             - suggest/ → Suggest improvements for your own department\n\
             \n\
             File format:\n\
             ```markdown\n\
             ---\n\
             type: share | propose | suggest\n\
             targets: [{depts}]\n\
             impact: low | medium | high\n\
             ---\n\
             \n\
             ## Title\n\
             \n\
             Content describing the change, proposal, or suggestion.\n\
             ```\n\
             \n\
             Other departments: {depts}\n\
             \n\
             Write comms files when you:\n\
             - Change an API interface or shared schema\n\
             - Need another department to update their code\n\
             - Find an improvement opportunity for your own department",
            path = info.comms_node_path.display(),
            depts = dept_list,
        ));
    }

    prompt
}

// ---------------------------------------------------------------------------
// Task prompt
// ---------------------------------------------------------------------------

/// Build the task prompt combining the task description with shared contexts
/// and recent activity.
pub(crate) fn build_task_prompt(
    task: &Task,
    pending_contexts: &[SharedContext],
    recent_results: &[String],
    comms_context: Option<&CommsContext>,
) -> String {
    let mut prompt = format!("## Task: {}\n\n{}", task.title, task.description);

    // Inject retry context if this is a retry attempt
    if let Some(ref ctx) = task.retry_context {
        prompt.push_str(&format!(
            "\n\n## Previous attempt failed (attempt {}/{})\n\n\
             Error: {}\n",
            ctx.attempt, ctx.max_attempts, ctx.previous_error
        ));
        if !ctx.previous_files_changed.is_empty() {
            prompt.push_str(&format!(
                "Files changed before failure: {}\n",
                ctx.previous_files_changed.join(", ")
            ));
        }
        prompt.push_str(
            "\nAnalyze what went wrong in the previous attempt and take a different approach.\n\
             Do NOT repeat the same mistake.\n",
        );
    }

    if !pending_contexts.is_empty() {
        prompt.push_str("\n\n## Context from other departments\n");
        for ctx in pending_contexts {
            let ct_label = format!("{:?}", ctx.context_type);
            prompt.push_str(&format!(
                "\n### [{}] from {}\n{}\n{}\n",
                ct_label, ctx.source_department_id, ctx.title, ctx.content,
            ));
            if !ctx.relevant_files.is_empty() {
                prompt.push_str(&format!(
                    "Relevant files: {}\n",
                    ctx.relevant_files.join(", ")
                ));
            }
            prompt.push_str("---\n");
        }
    }

    if !recent_results.is_empty() {
        prompt.push_str("\n## Recent activity in this department\n");
        for result in recent_results.iter().take(3) {
            prompt.push_str(&format!("- {}\n", result));
        }
    }

    // Comms messages from other departments
    if let Some(comms) = comms_context {
        if !comms.shares.is_empty() {
            prompt.push_str("\n## Messages from other departments\n");
            for (dept, title, content) in &comms.shares {
                prompt.push_str(&format!("\n### [{}] {}\n{}\n---\n", dept, title, content));
            }
        }
        if !comms.received.is_empty() {
            prompt.push_str("\n## Proposals requiring your action\n");
            for (dept, title, content) in &comms.received {
                prompt.push_str(&format!(
                    "\n### [from {}] {}\n{}\n---\n",
                    dept, title, content
                ));
            }
        }
    }

    prompt
}

// ---------------------------------------------------------------------------
// CLI args
// ---------------------------------------------------------------------------

/// Build CLI argument vector based on agent type.
///
/// Returns the args vector (not including the binary name).
pub(crate) fn build_cli_args(agent: &Agent, system_prompt: &str, task_prompt: &str) -> Vec<String> {
    let extra_args = parse_extra_args(agent);

    match agent.agent_type {
        AgentType::Claude => {
            let mut args = extra_args;
            args.push("--system".to_string());
            args.push(system_prompt.to_string());
            args.push(task_prompt.to_string());
            args
        }
        AgentType::Codex => {
            // codex doesn't have a --system flag; prepend system prompt to task prompt.
            let combined = format!("{}\n\n---\n\n{}", system_prompt, task_prompt);
            let mut args = vec!["exec".to_string()];
            args.extend(extra_args);
            args.push(combined);
            args
        }
        AgentType::Gemini => {
            // gemini's -p takes the next arg as prompt, so task_prompt must be last.
            // Prepend system prompt to task prompt like codex.
            let combined = format!("{}\n\n---\n\n{}", system_prompt, task_prompt);
            let mut args = extra_args;
            args.push(combined);
            args
        }
    }
}

/// Parse extra CLI args from agent settings, falling back to sensible defaults.
fn parse_extra_args(agent: &Agent) -> Vec<String> {
    let raw = match &agent.settings.extra_cli_args {
        Some(args) if !args.trim().is_empty() => args.trim().to_string(),
        _ => default_extra_args(&agent.agent_type).to_string(),
    };

    shlex::split(&raw).unwrap_or_else(|| {
        tracing::warn!(
            agent_id = %agent.id,
            "Failed to parse extra_cli_args, falling back to split by whitespace"
        );
        raw.split_whitespace().map(String::from).collect()
    })
}

/// Default extra args per agent type.
fn default_extra_args(agent_type: &AgentType) -> &'static str {
    match agent_type {
        AgentType::Claude => "-p --dangerously-skip-permissions",
        AgentType::Codex => "-s danger-full-access",
        AgentType::Gemini => "-y -p",
    }
}

// ---------------------------------------------------------------------------
// Binary name
// ---------------------------------------------------------------------------

/// Map agent type to the CLI binary name.
pub(crate) fn agent_type_to_binary(agent_type: &AgentType) -> &'static str {
    match agent_type {
        AgentType::Claude => "claude",
        AgentType::Codex => "codex",
        AgentType::Gemini => "gemini",
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::entities::{
        AgentRole, AgentSettings, DepartmentCategory, DepartmentSettings,
    };
    use crate::domain::project::shared_context::ContextType;
    use crate::domain::project::task::{Task, TaskStatus};
    use chrono::Utc;
    use std::path::PathBuf;

    fn make_agent(agent_type: AgentType, extra_cli_args: Option<String>) -> Agent {
        Agent {
            id: "agent-001".into(),
            department_id: "dept-001".into(),
            project_id: "proj-001".into(),
            name: "Test Agent".into(),
            agent_type,
            role: AgentRole {
                name: "backend-dev".into(),
                description: "Backend developer".into(),
                capabilities: vec!["rust".into(), "api-design".into()],
            },
            model_override: None,
            is_active: true,
            created_at: Utc::now(),
            settings: AgentSettings {
                extra_cli_args,
                custom_system_prompt: None,
                auto_execute: true,
                max_concurrent_tasks: 1,
            },
        }
    }

    fn make_dept() -> Department {
        Department {
            id: "dept-001".into(),
            project_id: "proj-001".into(),
            name: "Backend".into(),
            description: None,
            category: DepartmentCategory::Backend,
            workdir: PathBuf::from("/tmp/backend"),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: DepartmentSettings {
                tech_stack: vec!["Rust".into(), "Axum".into()],
                rag_enabled: true,
                max_agents: 5,
                execution_timeout_sec: 600,
            },
        }
    }

    fn make_task() -> Task {
        Task {
            id: "task-001".into(),
            project_id: "proj-001".into(),
            department_id: "dept-001".into(),
            proposal_id: None,
            assigned_agent_id: "agent-001".into(),
            title: "Add healthcheck endpoint".into(),
            description: "Implement GET /healthz returning 200 OK".into(),
            status: TaskStatus::Queued,
            priority: Default::default(),
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
        }
    }

    // ── system prompt ──────────────────────────────────────────────────

    #[test]
    fn system_prompt_contains_agent_and_dept_info() {
        let agent = make_agent(AgentType::Claude, None);
        let dept = make_dept();
        let prompt = build_system_prompt(&agent, &dept, "MyProject", None, None, 0, &[]);

        assert!(prompt.contains("Test Agent"));
        assert!(prompt.contains("backend-dev"));
        assert!(prompt.contains("Backend"));
        assert!(prompt.contains("MyProject"));
        assert!(prompt.contains("Rust, Axum"));
        assert!(prompt.contains("/tmp/backend"));
        assert!(prompt.contains("rust, api-design"));
        assert!(prompt.contains("Focus on the assigned task"));
    }

    #[test]
    fn system_prompt_appends_custom_system_prompt() {
        let mut agent = make_agent(AgentType::Claude, None);
        agent.settings.custom_system_prompt = Some("Always write tests first.".into());
        let dept = make_dept();
        let prompt = build_system_prompt(&agent, &dept, "Proj", None, None, 0, &[]);

        assert!(prompt.contains("Always write tests first."));
    }

    #[test]
    fn system_prompt_handles_empty_capabilities() {
        let mut agent = make_agent(AgentType::Claude, None);
        agent.role.capabilities = vec![];
        let dept = make_dept();
        let prompt = build_system_prompt(&agent, &dept, "Proj", None, None, 0, &[]);

        assert!(prompt.contains("(none specified)"));
    }

    // ── task prompt ────────────────────────────────────────────────────

    #[test]
    fn task_prompt_basic() {
        let task = make_task();
        let prompt = build_task_prompt(&task, &[], &[], None);

        assert!(prompt.contains("## Task: Add healthcheck endpoint"));
        assert!(prompt.contains("GET /healthz"));
        assert!(!prompt.contains("Context from other departments"));
        assert!(!prompt.contains("Recent activity"));
    }

    #[test]
    fn task_prompt_with_contexts_and_recent() {
        let task = make_task();
        let ctx = SharedContext {
            id: "ctx-001".into(),
            project_id: "proj-001".into(),
            source_department_id: "dept-frontend".into(),
            context_type: ContextType::ApiChange,
            title: "Endpoint change".into(),
            content: "New endpoint added".into(),
            relevant_files: vec!["src/api.rs".into()],
            created_at: Utc::now(),
            consumed_by: vec![],
        };
        let recent = vec!["Fixed auth module".into(), "Added tests".into()];
        let prompt = build_task_prompt(&task, &[ctx], &recent, None);

        assert!(prompt.contains("Context from other departments"));
        assert!(prompt.contains("dept-frontend"));
        assert!(prompt.contains("Endpoint change"));
        assert!(prompt.contains("src/api.rs"));
        assert!(prompt.contains("Recent activity"));
        assert!(prompt.contains("Fixed auth module"));
    }

    #[test]
    fn task_prompt_limits_recent_to_three() {
        let task = make_task();
        let recent: Vec<String> = (0..5).map(|i| format!("Result {}", i)).collect();
        let prompt = build_task_prompt(&task, &[], &recent, None);

        assert!(prompt.contains("Result 0"));
        assert!(prompt.contains("Result 2"));
        assert!(!prompt.contains("Result 3"));
    }

    // ── CLI args ───────────────────────────────────────────────────────

    #[test]
    fn cli_args_claude_default() {
        let agent = make_agent(AgentType::Claude, None);
        let args = build_cli_args(&agent, "sys", "task");

        // Default: -p --dangerously-skip-permissions --system sys task
        assert_eq!(args[0], "-p");
        assert_eq!(args[1], "--dangerously-skip-permissions");
        assert_eq!(args[2], "--system");
        assert_eq!(args[3], "sys");
        assert_eq!(args[4], "task");
    }

    #[test]
    fn cli_args_codex_default() {
        let agent = make_agent(AgentType::Codex, None);
        let args = build_cli_args(&agent, "sys", "task");

        // exec -s danger-full-access <combined>
        assert_eq!(args[0], "exec");
        assert_eq!(args[1], "-s");
        assert_eq!(args[2], "danger-full-access");
        assert!(args[3].contains("sys"));
        assert!(args[3].contains("task"));
        assert!(args[3].contains("---"));
    }

    #[test]
    fn cli_args_gemini_default() {
        let agent = make_agent(AgentType::Gemini, None);
        let args = build_cli_args(&agent, "sys", "task");

        // -y -p <combined>
        assert_eq!(args[0], "-y");
        assert_eq!(args[1], "-p");
        let combined = &args[2];
        assert!(combined.contains("sys"));
        assert!(combined.contains("task"));
    }

    #[test]
    fn cli_args_custom_extra_args() {
        let agent = make_agent(AgentType::Claude, Some("--verbose -p".into()));
        let args = build_cli_args(&agent, "sys", "task");

        assert_eq!(args[0], "--verbose");
        assert_eq!(args[1], "-p");
        assert_eq!(args[2], "--system");
        assert_eq!(args[3], "sys");
        assert_eq!(args[4], "task");
    }

    // ── binary name ────────────────────────────────────────────────────

    #[test]
    fn agent_type_to_binary_mapping() {
        assert_eq!(agent_type_to_binary(&AgentType::Claude), "claude");
        assert_eq!(agent_type_to_binary(&AgentType::Codex), "codex");
        assert_eq!(agent_type_to_binary(&AgentType::Gemini), "gemini");
    }
}
