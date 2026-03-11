use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// SharedContext
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedContext {
    pub id: String,
    pub project_id: String,
    pub source_department_id: String,
    pub context_type: ContextType,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub relevant_files: Vec<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub consumed_by: Vec<String>,
}

// ---------------------------------------------------------------------------
// ContextType
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextType {
    ApiChange,
    SchemaChange,
    DependencyUpdate,
    DesignChange,
    BusinessRule,
    Announcement,
    Custom(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_type_serde() {
        let ct = ContextType::ApiChange;
        let json = serde_json::to_string(&ct).unwrap();
        assert_eq!(json, r#""api_change""#);

        let parsed: ContextType = serde_json::from_str(r#""schema_change""#).unwrap();
        assert_eq!(parsed, ContextType::SchemaChange);

        let parsed: ContextType = serde_json::from_str(r#""dependency_update""#).unwrap();
        assert_eq!(parsed, ContextType::DependencyUpdate);
    }

    #[test]
    fn context_type_custom_serde() {
        let ct = ContextType::Custom("infra-migration".into());
        let json = serde_json::to_string(&ct).unwrap();
        let parsed: ContextType = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, ct);
    }

    #[test]
    fn shared_context_serde_roundtrip() {
        let ctx = SharedContext {
            id: "ctx-001".into(),
            project_id: "proj-001".into(),
            source_department_id: "dept-backend".into(),
            context_type: ContextType::ApiChange,
            title: "User endpoint v2".into(),
            content: "Added pagination fields to GET /users response".into(),
            relevant_files: vec!["src/routes/users.rs".into()],
            created_at: Utc::now(),
            consumed_by: vec!["dept-frontend".into()],
        };
        let json = serde_json::to_string(&ctx).unwrap();
        let parsed: SharedContext = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, ctx.id);
        assert_eq!(parsed.context_type, ContextType::ApiChange);
        assert_eq!(parsed.consumed_by.len(), 1);
        assert_eq!(parsed.relevant_files.len(), 1);
    }

    #[test]
    fn shared_context_empty_collections() {
        let ctx = SharedContext {
            id: "ctx-002".into(),
            project_id: "proj-001".into(),
            source_department_id: "dept-ml".into(),
            context_type: ContextType::Announcement,
            title: "Model retrained".into(),
            content: "New model v3 deployed".into(),
            relevant_files: vec![],
            created_at: Utc::now(),
            consumed_by: vec![],
        };
        let json = serde_json::to_string(&ctx).unwrap();
        let parsed: SharedContext = serde_json::from_str(&json).unwrap();
        assert!(parsed.relevant_files.is_empty());
        assert!(parsed.consumed_by.is_empty());
    }
}
