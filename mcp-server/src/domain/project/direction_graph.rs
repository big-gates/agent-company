//! Domain model for project direction graph visualization.
//!
//! Represents the project hierarchy (Project → Departments → Agents) as a
//! directed graph with per-node health assessments and future expansion
//! predictions. Pure value objects — no infrastructure dependencies.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::entities::DepartmentCategory;

// ---------------------------------------------------------------------------
// Node & Edge enums
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphNodeType {
    Project,
    Department,
    Agent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrendDirection {
    Up,
    Stable,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphEdgeType {
    /// Parent-child hierarchy (project→dept, dept→agent).
    Hierarchy,
    /// Cross-department context sharing.
    ContextSharing,
    /// Task flow between departments.
    TaskFlow,
}

// ---------------------------------------------------------------------------
// Node assessment
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NodeAssessment {
    /// Overall health 0–100.
    pub health_score: f64,
    /// Tasks completed per day (7-day window).
    pub velocity: f64,
    /// Direction trend compared to previous period.
    pub trend: TrendDirection,
    /// Derived strengths.
    pub strengths: Vec<String>,
    /// Identified risks.
    pub risks: Vec<String>,
    /// Success rate 0.0–1.0.
    pub success_rate: f64,
    /// Total tasks completed.
    pub total_completed: u32,
    /// Total tasks failed.
    pub total_failed: u32,
}

impl Default for NodeAssessment {
    fn default() -> Self {
        Self {
            health_score: 0.0,
            velocity: 0.0,
            trend: TrendDirection::Stable,
            strengths: Vec::new(),
            risks: Vec::new(),
            success_rate: 0.0,
            total_completed: 0,
            total_failed: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Graph nodes & edges
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub node_type: GraphNodeType,
    pub assessment: NodeAssessment,
    /// Flexible metadata (e.g. category, agent_type, workdir).
    #[serde(default)]
    pub metadata: std::collections::HashMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GraphEdge {
    pub id: String,
    pub source: String,
    pub target: String,
    pub edge_type: GraphEdgeType,
    /// Interaction strength / weight (e.g. context count).
    pub weight: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

// ---------------------------------------------------------------------------
// Expansion prediction
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExpansionPrediction {
    /// Human-readable direction (e.g. "Add QA department").
    pub direction: String,
    /// Confidence 0.0–1.0.
    pub confidence: f64,
    /// Why this is suggested.
    pub reasoning: String,
    /// Impact level.
    pub impact: PredictionImpact,
    /// Suggested department category (if applicable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_category: Option<DepartmentCategory>,
    /// Estimated agents needed.
    pub estimated_agents_needed: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PredictionImpact {
    High,
    Medium,
    Low,
}

// ---------------------------------------------------------------------------
// Top-level graph
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectDirectionGraph {
    pub project_id: String,
    pub project_name: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub predictions: Vec<ExpansionPrediction>,
    pub overall_assessment: NodeAssessment,
    pub computed_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trend_direction_serde() {
        let up = TrendDirection::Up;
        let json = serde_json::to_string(&up).unwrap();
        assert_eq!(json, r#""up""#);

        let parsed: TrendDirection = serde_json::from_str(r#""down""#).unwrap();
        assert_eq!(parsed, TrendDirection::Down);
    }

    #[test]
    fn node_assessment_defaults() {
        let a = NodeAssessment::default();
        assert_eq!(a.health_score, 0.0);
        assert_eq!(a.trend, TrendDirection::Stable);
        assert!(a.strengths.is_empty());
    }

    #[test]
    fn graph_node_serde_roundtrip() {
        let node = GraphNode {
            id: "dept-1".into(),
            label: "Backend".into(),
            node_type: GraphNodeType::Department,
            assessment: NodeAssessment::default(),
            metadata: [("category".into(), "backend".into())].into(),
        };
        let json = serde_json::to_string(&node).unwrap();
        let parsed: GraphNode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "dept-1");
        assert_eq!(parsed.node_type, GraphNodeType::Department);
        assert_eq!(parsed.metadata.get("category").unwrap(), "backend");
    }

    #[test]
    fn expansion_prediction_serde() {
        let pred = ExpansionPrediction {
            direction: "Add QA department".into(),
            confidence: 0.75,
            reasoning: "High failure rate without dedicated QA".into(),
            impact: PredictionImpact::High,
            suggested_category: Some(DepartmentCategory::Qa),
            estimated_agents_needed: 2,
        };
        let json = serde_json::to_string(&pred).unwrap();
        let parsed: ExpansionPrediction = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.confidence, 0.75);
        assert_eq!(parsed.impact, PredictionImpact::High);
        assert_eq!(parsed.suggested_category, Some(DepartmentCategory::Qa));
    }

    #[test]
    fn graph_edge_type_serde() {
        let e = GraphEdgeType::ContextSharing;
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(json, r#""context_sharing""#);
    }
}
