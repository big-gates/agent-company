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

    // E-3: Domain-aware prompt additions
    {
        let domain = &dept.settings.domain_config;
        if domain.domain_type != "development" {
            prompt.push_str(&format!("\n\nDomain: {}\n", domain.domain_type));
        }
        if let Some(ref addendum) = domain.system_prompt_addendum {
            prompt.push_str(addendum);
            prompt.push('\n');
        }
        if !domain.tool_definitions.is_empty() {
            prompt.push_str("\nAvailable domain tools:\n");
            for tool in &domain.tool_definitions {
                prompt.push_str(&format!("- {}: {}\n", tool.name, tool.description));
            }
        }
        if !domain.knowledge_domains.is_empty() {
            prompt.push_str(&format!(
                "\nKnowledge domains: {}\n",
                domain.knowledge_domains.join(", ")
            ));
        }
    }

    // E-5: Prompt evolution — inject targeted guidance from failure pattern insights
    {
        let failure_insights: Vec<_> = insights
            .iter()
            .filter(|i| matches!(i.insight_type, InsightType::FailurePattern))
            .take(3)
            .collect();
        if !failure_insights.is_empty() {
            prompt.push_str("\n\n## Known failure patterns (learn from these)\n");
            for insight in &failure_insights {
                prompt.push_str(&format!("- {}\n", insight.description));
            }
        }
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

    // Question protocol
    prompt.push_str(
        "\n\n## Asking clarification questions\n\
         If you need clarification from the user before proceeding, output:\n\
         [QUESTION]: <your question here>\n\
         Then list each option on its own line:\n\
         [OPTION]: <option description>\n\
         [OPTION]: <option description>\n\
         Then stop working and wait. Do NOT continue working after asking a question.\n\
         Only ask a question when you truly cannot proceed without user input.\n",
    );

    // Learning insights (deduplicated against conventions)
    if !insights.is_empty() {
        let filtered = deduplicate_insights(insights, memory);
        if !filtered.is_empty() {
            prompt.push_str("\n\n## Learning insights\n");
            for insight in filtered.iter().take(5) {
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
    insights: &[LearningInsight],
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
        // Inject learning-based retry strategy hints
        if let Some(ref strategy) = ctx.retry_strategy {
            prompt.push_str(&format!(
                "\n## Retry Strategy Guidance\n{}\n",
                strategy.approach_hint
            ));
            if !strategy.relevant_insights.is_empty() {
                prompt.push_str("Relevant insights from past tasks:\n");
                for insight in &strategy.relevant_insights {
                    prompt.push_str(&format!("- {}\n", insight));
                }
            }
            if strategy.suggest_model_change {
                prompt.push_str("\nNote: Consider requesting a model change if available.\n");
            }
        }
        prompt.push_str(
            "\nAnalyze what went wrong in the previous attempt and take a different approach.\n\
             Do NOT repeat the same mistake.\n",
        );
        // Inject relevant insights for retry
        let retry_insights: Vec<_> = insights
            .iter()
            .filter(|i| {
                ctx.previous_files_changed
                    .iter()
                    .any(|f| i.description.contains(f))
            })
            .take(3)
            .collect();
        if !retry_insights.is_empty() {
            prompt.push_str("\n## Relevant warnings for this retry\n");
            for insight in &retry_insights {
                prompt.push_str(&format!("- {}\n", insight.description));
            }
        }
    }

    // Inject relevant insights (keyword-matched, non-retry path)
    if task.retry_context.is_none() && !insights.is_empty() {
        let task_keywords = extract_keywords(&task.title, &task.description);
        let relevant: Vec<_> = insights
            .iter()
            .filter(|i| score_relevance(&task_keywords, &i.description) > 0)
            .take(3)
            .collect();
        if !relevant.is_empty() {
            prompt.push_str("\n\n## Relevant warnings\n");
            for insight in &relevant {
                prompt.push_str(&format!("- {}\n", insight.description));
            }
        }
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

/// Build a continuation prompt that resumes a task after the user responds
/// to an agent's question. Includes the full interaction history.
pub(crate) fn build_continuation_prompt(task: &Task, user_response: &str) -> String {
    let mut prompt = format!(
        "## Continuing task: {}\n\n{}\n",
        task.title, task.description
    );

    prompt.push_str("\n## Previous interaction history\n");
    for (i, interaction) in task.interactions.iter().enumerate() {
        prompt.push_str(&format!("\n### Interaction {}\n", i + 1));

        // Summarize previous work (truncate if very long)
        let work_summary = if interaction.agent_output_before_question.len() > 2000 {
            let s = &interaction.agent_output_before_question;
            format!("{}...(truncated)", &s[s.len() - 2000..])
        } else {
            interaction.agent_output_before_question.clone()
        };
        if !work_summary.is_empty() {
            prompt.push_str(&format!("Your previous work:\n{}\n\n", work_summary));
        }

        prompt.push_str(&format!("Your question: {}\n", interaction.question));
        if let Some(ref resp) = interaction.response {
            prompt.push_str(&format!("User response: {}\n", resp));
        }
    }

    prompt.push_str(&format!(
        "\n## Latest user response\n{}\n\n\
         ## Instructions\n\
         Continue working on the task from where you left off.\n\
         The user has answered your question above. Use their response to proceed.\n\
         Do NOT re-ask the same question.\n",
        user_response
    ));

    prompt
}

// ---------------------------------------------------------------------------
// CLI args
// ---------------------------------------------------------------------------

/// Build CLI argument vector based on agent type.
///
/// Returns the args vector (not including the binary name).
pub(crate) fn build_cli_args(
    agent: &Agent,
    system_prompt: &str,
    task_prompt: &str,
    model_override: Option<&str>,
) -> Vec<String> {
    let extra_args = parse_extra_args(agent);

    let mut args = match agent.agent_type {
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
    };

    // Inject model override if provided
    if let Some(model) = model_override {
        match agent.agent_type {
            AgentType::Claude => {
                // Insert --model <model> before the task prompt (last element)
                let task = args.pop().unwrap_or_default();
                args.push("--model".to_string());
                args.push(model.to_string());
                args.push(task);
            }
            AgentType::Codex => {
                // Insert --model <model> before the combined prompt (last element)
                let combined = args.pop().unwrap_or_default();
                args.push("--model".to_string());
                args.push(model.to_string());
                args.push(combined);
            }
            AgentType::Gemini => {
                // Insert --model <model> before the combined prompt (last element)
                let combined = args.pop().unwrap_or_default();
                args.push("--model".to_string());
                args.push(model.to_string());
                args.push(combined);
            }
        }
    }

    args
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

/// Select model override based on task category and project model routing rules.
pub(crate) fn resolve_model_for_task(
    agent: &Agent,
    task_category: Option<&str>,
    model_routing: &std::collections::HashMap<
        String,
        crate::domain::project::entities::ModelRoutingRule,
    >,
) -> Option<String> {
    // If there's an agent-level override, it takes priority
    if agent.model_override.is_some() {
        return agent.model_override.clone();
    }
    // Try category-based routing
    if let Some(cat) = task_category {
        if let Some(rule) = model_routing.get(cat) {
            return Some(rule.preferred_model.clone());
        }
    }
    None
}

/// Map agent type to the CLI binary name.
pub(crate) fn agent_type_to_binary(agent_type: &AgentType) -> &'static str {
    match agent_type {
        AgentType::Claude => "claude",
        AgentType::Codex => "codex",
        AgentType::Gemini => "gemini",
    }
}

/// Filter out insights that are already covered by conventions in agent memory.
fn deduplicate_insights<'a>(
    insights: &'a [LearningInsight],
    memory: Option<&AgentMemory>,
) -> Vec<&'a LearningInsight> {
    let conventions = match memory {
        Some(m) => &m.conventions,
        None => return insights.iter().collect(),
    };
    insights
        .iter()
        .filter(|i| {
            !conventions
                .iter()
                .any(|c| i.description.contains(&c.pattern))
        })
        .collect()
}

/// Extract keywords from task title and description for relevance matching.
fn extract_keywords(title: &str, description: &str) -> Vec<String> {
    let stop_words = [
        "the", "a", "an", "is", "are", "was", "were", "be", "been", "being", "have", "has", "had",
        "do", "does", "did", "will", "would", "could", "should", "may", "might", "shall", "can",
        "need", "must", "and", "or", "but", "if", "then", "else", "when", "at", "by", "for",
        "with", "about", "to", "from", "in", "on", "of", "that", "this", "it", "not", "no", "so",
        "up", "out", "just",
    ];
    let combined = format!("{} {}", title, description);
    combined
        .split_whitespace()
        .map(|w| {
            w.to_lowercase()
                .replace(|c: char| !c.is_alphanumeric() && c != '_' && c != '.', "")
        })
        .filter(|w| w.len() >= 3 && !stop_words.contains(&w.as_str()))
        .collect()
}

/// Score how relevant an insight is to a set of keywords.
fn score_relevance(keywords: &[String], description: &str) -> u32 {
    let desc_lower = description.to_lowercase();
    keywords
        .iter()
        .filter(|kw| desc_lower.contains(kw.as_str()))
        .count() as u32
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
    use crate::domain::project::episode::{AgentMemory, Convention, InsightType, LearningInsight};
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
                enable_code_search: false,
                budget_config: None,
                model_routing: std::collections::HashMap::new(),
                domain_config: Default::default(),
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
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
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
        let prompt = build_task_prompt(&task, &[], &[], None, &[]);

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
        let prompt = build_task_prompt(&task, &[ctx], &recent, None, &[]);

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
        let prompt = build_task_prompt(&task, &[], &recent, None, &[]);

        assert!(prompt.contains("Result 0"));
        assert!(prompt.contains("Result 2"));
        assert!(!prompt.contains("Result 3"));
    }

    // ── CLI args ───────────────────────────────────────────────────────

    #[test]
    fn cli_args_claude_default() {
        let agent = make_agent(AgentType::Claude, None);
        let args = build_cli_args(&agent, "sys", "task", None);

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
        let args = build_cli_args(&agent, "sys", "task", None);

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
        let args = build_cli_args(&agent, "sys", "task", None);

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
        let args = build_cli_args(&agent, "sys", "task", None);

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

    // ── insight deduplication & keyword extraction ────────────────────

    #[test]
    fn deduplicate_insights_removes_convention_covered() {
        let insights = vec![LearningInsight {
            id: "i1".into(),
            project_id: "proj-001".into(),
            department_id: "dept-001".into(),
            insight_type: InsightType::FailurePattern,
            description: "File 'src/buggy.rs' appeared in 2 failed tasks".into(),
            evidence_count: 2,
            created_at: Utc::now(),
        }];
        let memory = AgentMemory {
            agent_id: "a1".into(),
            project_id: "proj-001".into(),
            department_id: "dept-001".into(),
            conventions: vec![Convention {
                pattern: "src/buggy.rs".into(),
                description: "Frequently fails".into(),
                frequency: 2,
            }],
            ..Default::default()
        };
        let filtered = deduplicate_insights(&insights, Some(&memory));
        assert!(filtered.is_empty());
    }

    #[test]
    fn extract_keywords_filters_short_and_stop_words() {
        let keywords = extract_keywords("Fix the API", "Update to handle errors in auth module");
        assert!(keywords.contains(&"fix".to_string()));
        assert!(keywords.contains(&"api".to_string()));
        assert!(keywords.contains(&"update".to_string()));
        assert!(keywords.contains(&"handle".to_string()));
        assert!(keywords.contains(&"errors".to_string()));
        assert!(keywords.contains(&"auth".to_string()));
        assert!(keywords.contains(&"module".to_string()));
        assert!(!keywords.contains(&"the".to_string()));
        assert!(!keywords.contains(&"to".to_string()));
        assert!(!keywords.contains(&"in".to_string()));
    }
}

// ---------------------------------------------------------------------------
// Code context (placeholder)
// ---------------------------------------------------------------------------

/// Build a code context section from RAG search results.
/// Currently a placeholder — will be connected to rag-engine's code index.
/// Build a code context section from RAG search results.
/// Calls rag-engine CLI to search for relevant code chunks.
pub async fn build_code_context_section(
    task_description: &str,
    enable_code_search: bool,
) -> String {
    if !enable_code_search || task_description.trim().is_empty() {
        return String::new();
    }

    let mut sections = String::new();

    // Try to call rag-engine CLI for code search
    let result = tokio::process::Command::new("uv")
        .args([
            "run",
            "--project",
            "rag-engine",
            "rag-engine/cli.py",
            "search",
            task_description,
            "--domain",
            "code",
            "--top-k",
            "3",
        ])
        .output()
        .await;

    match result {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if !stdout.trim().is_empty() {
                sections.push_str(&format!("\n\n## Relevant Code Context\n{}", stdout.trim()));
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::debug!(stderr = %stderr, "rag-engine code search returned non-zero");
        }
        Err(e) => {
            tracing::debug!(error = %e, "failed to run rag-engine code search");
        }
    }

    // Load test-source mapping if available
    let test_map_section = load_test_mapping_section(task_description).await;
    if !test_map_section.is_empty() {
        sections.push_str(&test_map_section);
    }

    sections
}

/// Load test_source_map.json and find related test files for source files
/// mentioned in the task description.
async fn load_test_mapping_section(task_description: &str) -> String {
    // Look for test_source_map.json in common locations
    let map_paths = [
        "rag-engine/test_source_map.json",
        ".agentCompany/test_source_map.json",
    ];

    let mut map_content = None;
    for path in &map_paths {
        if let Ok(content) = tokio::fs::read_to_string(path).await {
            map_content = Some(content);
            break;
        }
    }

    let content = match map_content {
        Some(c) => c,
        None => return String::new(),
    };

    // Parse as { "source_file": ["test_file1", "test_file2"], ... }
    let map: std::collections::HashMap<String, Vec<String>> = match serde_json::from_str(&content) {
        Ok(m) => m,
        Err(_) => return String::new(),
    };

    // Find source files mentioned in the task description
    let desc_lower = task_description.to_lowercase();
    let mut related_tests: Vec<String> = Vec::new();

    for (source, tests) in &map {
        // Check if the source file is mentioned in the task description
        let source_lower = source.to_lowercase();
        let source_filename = source.rsplit('/').next().unwrap_or(source);
        let source_stem = source_filename
            .rsplit_once('.')
            .map(|(s, _)| s)
            .unwrap_or(source_filename);

        if desc_lower.contains(&source_lower)
            || desc_lower.contains(&source_filename.to_lowercase())
            || (source_stem.len() >= 4 && desc_lower.contains(&source_stem.to_lowercase()))
        {
            for test in tests {
                if !related_tests.contains(test) {
                    related_tests.push(test.clone());
                }
            }
        }
    }

    if related_tests.is_empty() {
        return String::new();
    }

    // Limit to 10 test files
    related_tests.truncate(10);
    format!(
        "\n\n## Related Test Files\nThe following test files are associated with source files mentioned in this task:\n{}",
        related_tests
            .iter()
            .map(|t| format!("- {t}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}
