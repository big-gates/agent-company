use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::Deserialize;
use tokio::process::Command;

use crate::adapters::outbound::persistence::project_store::ProjectStore;
use crate::domain::project::entities::*;

// ---------------------------------------------------------------------------
// Orchestrator types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct OrchestratorResult {
    pub tasks: Vec<OrchestratorTaskPlan>,
    pub reasoning: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrchestratorTaskPlan {
    pub department_id: String,
    pub title: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depends_on_index: Option<usize>,
}

// ---------------------------------------------------------------------------
// OrchestratorService
// ---------------------------------------------------------------------------

/// Handles chat→task decomposition, AI-based orchestration, and intent matching.
pub struct OrchestratorService {
    base_dir: PathBuf,
}

impl OrchestratorService {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn project_store(&self) -> ProjectStore {
        ProjectStore::new(self.base_dir.clone())
    }

    /// Get the orchestrator configuration for a project.
    pub async fn get_orchestrator_config(&self, project_id: &str) -> Result<OrchestratorConfig> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;
        Ok(project.settings.orchestrator)
    }

    /// Update the orchestrator configuration for a project.
    pub async fn update_orchestrator_config(
        &self,
        project_id: &str,
        enabled: Option<bool>,
        agent_type: Option<&str>,
        model_override: Option<&str>,
    ) -> Result<OrchestratorConfig> {
        let store = self.project_store();
        let mut project = store
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;

        if let Some(e) = enabled {
            project.settings.orchestrator.enabled = e;
        }
        if let Some(at) = agent_type {
            project.settings.orchestrator.agent_type =
                at.parse::<AgentType>().map_err(|e| anyhow::anyhow!(e))?;
        }
        if let Some(m) = model_override {
            project.settings.orchestrator.model_override = if m.is_empty() {
                None
            } else {
                Some(m.to_string())
            };
        }

        project.updated_at = Utc::now();
        store.save_project(&project).await?;

        Ok(project.settings.orchestrator)
    }

    /// Use an AI agent to analyze user intent and produce a structured routing plan.
    pub async fn orchestrate_with_ai(
        &self,
        message: &str,
        departments: &[Department],
        agent_type: &AgentType,
        model_override: Option<&str>,
    ) -> Result<OrchestratorResult> {
        let dept_list: String = departments
            .iter()
            .map(|d| {
                let desc = d.description.as_deref().unwrap_or("(no description)");
                format!(
                    "- id: \"{}\", name: \"{}\", category: \"{}\", description: \"{}\"",
                    d.id, d.name, d.category, desc
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        let prompt = format!(
            r#"You are an orchestrator for a virtual AI company. Analyze the user's request and decide which departments should handle it. Break the request into specific sub-tasks per department.

Available departments:
{dept_list}

User request: "{message}"

Respond ONLY with valid JSON (no markdown, no explanation outside JSON):
{{
  "tasks": [
    {{
      "department_id": "<department id from the list>",
      "title": "<concise task title>",
      "description": "<detailed task description for the assigned agent>",
      "depends_on_index": null
    }}
  ],
  "reasoning": "<brief explanation of your routing decision>"
}}

Rules:
- Only use department IDs from the list above.
- Create 1 task per relevant department (not all departments, only those needed).
- Task titles should be concise (under 80 chars).
- Task descriptions should be actionable and specific.
- If the request is ambiguous, route to the most likely department.
- If tasks have a sequential dependency (e.g. "first do X, then Y"), set depends_on_index to the 0-based index of the prerequisite task in the tasks array. Leave null for independent tasks."#,
        );

        let binary = match agent_type {
            AgentType::Claude => "claude",
            AgentType::Codex => "codex",
            AgentType::Gemini => "gemini",
        };

        let mut args: Vec<String> = vec!["-p".to_string()];

        if let Some(model) = model_override {
            args.push("--model".to_string());
            args.push(model.to_string());
        }

        args.push(prompt);

        let output = Command::new(binary)
            .args(&args)
            .output()
            .await
            .with_context(|| format!("Failed to run orchestrator binary: {binary}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        if !output.status.success() {
            bail!(
                "Orchestrator ({binary}) failed with status {}: stderr={}",
                output.status,
                stderr.chars().take(300).collect::<String>()
            );
        }

        let json_str = extract_json_from_response(&stdout).with_context(|| {
            format!(
                "No valid JSON found in orchestrator response: {}",
                stdout.chars().take(200).collect::<String>()
            )
        })?;

        let result: OrchestratorResult = serde_json::from_str(&json_str).with_context(|| {
            format!(
                "Failed to parse orchestrator JSON: {}",
                json_str.chars().take(200).collect::<String>()
            )
        })?;

        Ok(result)
    }

    /// Match departments by intent using keyword matching (fallback when AI orchestrator is disabled/fails).
    pub fn match_departments_by_intent<'a>(
        &self,
        message: &str,
        departments: &'a [Department],
    ) -> Vec<&'a Department> {
        let lower = message.to_ascii_lowercase();
        let mut matched: Vec<&Department> = Vec::new();

        for dept in departments {
            let cat = dept.category.to_string().to_ascii_lowercase();
            let name_lower = dept.name.to_ascii_lowercase();
            if lower.contains(&cat) || lower.contains(&name_lower) {
                matched.push(dept);
            }
        }

        // Check tech stack keywords
        if matched.is_empty() {
            for dept in departments {
                for tech in &dept.settings.tech_stack {
                    if lower.contains(&tech.to_ascii_lowercase()) {
                        matched.push(dept);
                        break;
                    }
                }
            }
        }

        // Fallback: just return first department if nothing matched
        if matched.is_empty() {
            if let Some(first) = departments.first() {
                matched.push(first);
            }
        }

        matched
    }

    /// Infer task category from title and description.
    pub fn infer_task_category(title: &str, description: &str) -> Option<String> {
        let text = format!("{} {}", title, description).to_ascii_lowercase();
        let categories = [
            (
                "bug",
                &["bug", "fix", "error", "crash", "broken", "issue"][..],
            ),
            ("feature", &["feature", "add", "implement", "create", "new"]),
            (
                "refactor",
                &["refactor", "cleanup", "reorganize", "restructure"],
            ),
            ("test", &["test", "spec", "coverage", "assert"]),
            ("docs", &["document", "readme", "doc", "guide", "comment"]),
            (
                "devops",
                &["deploy", "ci", "cd", "pipeline", "docker", "kubernetes"],
            ),
            (
                "security",
                &[
                    "security",
                    "auth",
                    "permission",
                    "vulnerability",
                    "xss",
                    "sql injection",
                ],
            ),
            (
                "performance",
                &["performance", "optimize", "speed", "cache", "slow"],
            ),
            (
                "ui",
                &["ui", "ux", "design", "layout", "style", "css", "component"],
            ),
            ("api", &["api", "endpoint", "rest", "graphql", "webhook"]),
            // E-4: Finance domain categories
            (
                "finance",
                &[
                    "budget",
                    "accounting",
                    "invoice",
                    "revenue",
                    "expense",
                    "audit",
                    "financial",
                    "balance sheet",
                ],
            ),
            (
                "legal",
                &[
                    "contract",
                    "compliance",
                    "regulation",
                    "legal",
                    "policy",
                    "terms",
                ],
            ),
        ];
        for (cat, keywords) in &categories {
            if keywords.iter().any(|kw| text.contains(kw)) {
                return Some(cat.to_string());
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Helper functions
// ---------------------------------------------------------------------------

/// Extract JSON object from a string that may contain markdown code fences.
pub fn extract_json_from_response(text: &str) -> Option<String> {
    let trimmed = text.trim();

    if trimmed.starts_with('{') {
        if let Some(end) = find_matching_brace(trimmed) {
            return Some(trimmed[..=end].to_string());
        }
    }

    if let Some(start) = trimmed.find("```json") {
        let after = &trimmed[start + 7..];
        if let Some(end) = after.find("```") {
            let json_str = after[..end].trim();
            return Some(json_str.to_string());
        }
    }
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        let after = if let Some(nl) = after.find('\n') {
            &after[nl + 1..]
        } else {
            after
        };
        if let Some(end) = after.find("```") {
            let json_str = after[..end].trim();
            if json_str.starts_with('{') {
                return Some(json_str.to_string());
            }
        }
    }

    let first_brace = trimmed.find('{')?;
    let last_brace = trimmed.rfind('}')?;
    if first_brace < last_brace {
        Some(trimmed[first_brace..=last_brace].to_string())
    } else {
        None
    }
}

fn find_matching_brace(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape_next = false;
    for (i, ch) in s.char_indices() {
        if escape_next {
            escape_next = false;
            continue;
        }
        if ch == '\\' && in_string {
            escape_next = true;
            continue;
        }
        if ch == '"' {
            in_string = !in_string;
            continue;
        }
        if in_string {
            continue;
        }
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_json_direct() {
        let input = r#"{"tasks": [], "reasoning": "test"}"#;
        let result = extract_json_from_response(input);
        assert!(result.is_some());
    }

    #[test]
    fn extract_json_from_code_fence() {
        let input = "```json\n{\"tasks\": []}\n```";
        let result = extract_json_from_response(input);
        assert!(result.is_some());
    }

    #[test]
    fn infer_category_bug() {
        assert_eq!(
            OrchestratorService::infer_task_category("Fix login bug", "The login page crashes"),
            Some("bug".to_string())
        );
    }

    #[test]
    fn infer_category_finance() {
        assert_eq!(
            OrchestratorService::infer_task_category(
                "Review budget",
                "Check the accounting numbers"
            ),
            Some("finance".to_string())
        );
    }
}
