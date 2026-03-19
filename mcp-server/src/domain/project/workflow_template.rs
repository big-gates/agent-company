use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::project::task::TaskPriority;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowTemplate {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub description: String,
    pub steps: Vec<TemplateStep>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Variable names extracted from `{{var}}` patterns in step titles/descriptions.
    #[serde(default)]
    pub variables: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateStep {
    /// Title pattern, e.g. "Deploy {{target}} service"
    pub title_pattern: String,
    /// Description pattern with `{{var}}` placeholders.
    pub description_pattern: String,
    pub department_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default)]
    pub priority: TaskPriority,
    /// Index of the previous step this step depends on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depends_on_step: Option<usize>,
}

/// Extract unique `{{var}}` variable names from a text pattern.
pub fn extract_variables(text: &str) -> Vec<String> {
    let mut vars = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut start = 0;
    while let Some(open) = text[start..].find("{{") {
        let abs_open = start + open + 2;
        if let Some(close) = text[abs_open..].find("}}") {
            let var_name = text[abs_open..abs_open + close].trim().to_string();
            if !var_name.is_empty() && seen.insert(var_name.clone()) {
                vars.push(var_name);
            }
            start = abs_open + close + 2;
        } else {
            break;
        }
    }
    vars
}

/// Replace `{{key}}` placeholders with corresponding values from the map.
pub fn substitute_variables(
    pattern: &str,
    vars: &std::collections::HashMap<String, String>,
) -> String {
    let mut result = pattern.to_string();
    for (key, value) in vars {
        let placeholder = format!("{{{{{key}}}}}");
        result = result.replace(&placeholder, value);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_variables_from_pattern() {
        let text = "Deploy {{target}} to {{env}} and notify {{target}}";
        let vars = extract_variables(text);
        assert_eq!(vars, vec!["target", "env"]);
    }

    #[test]
    fn extract_variables_empty() {
        let vars = extract_variables("no variables here");
        assert!(vars.is_empty());
    }

    #[test]
    fn substitute_variables_works() {
        let mut vars = std::collections::HashMap::new();
        vars.insert("target".into(), "auth-service".into());
        vars.insert("env".into(), "staging".into());

        let result = substitute_variables("Deploy {{target}} to {{env}}", &vars);
        assert_eq!(result, "Deploy auth-service to staging");
    }

    #[test]
    fn substitute_variables_missing_key() {
        let vars = std::collections::HashMap::new();
        let result = substitute_variables("Deploy {{target}}", &vars);
        assert_eq!(result, "Deploy {{target}}");
    }
}
