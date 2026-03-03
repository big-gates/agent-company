use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::application::ports::outbound::RuntimeUserAgent;
use super::project_analyzer::ProjectContext;

static TEMPLATES_JSON: &str = include_str!("../../../../team-templates/templates.json");

/// A single agent definition inside a team template.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTemplateAgent {
    pub r#type: String,
    pub display_name: String,
    pub persona_summary: String,
    pub org_level: String,
    pub role_name: String,
    pub primary_goal: String,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub tone: Option<String>,
    #[serde(default)]
    pub strengths: Vec<String>,
    #[serde(default)]
    pub limitations: Vec<String>,
    #[serde(default)]
    pub primary_kpis: Vec<String>,
}

/// A team template definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTemplate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_ko: Option<String>,
    pub category: String,
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
    pub agents: Vec<TeamTemplateAgent>,
}

/// Summary of a team template for listing.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTemplateSummary {
    pub id: String,
    pub name: String,
    pub name_ko: Option<String>,
    pub category: String,
    pub description: String,
    pub icon: Option<String>,
    pub agent_count: usize,
    pub agents_preview: Vec<TeamTemplateAgentPreview>,
}

/// Minimal agent info for template preview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTemplateAgentPreview {
    pub display_name: String,
    pub org_level: String,
    pub agent_type: String,
    pub role_name: String,
    pub domain: Option<String>,
}

/// Response DTO for listing templates.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTemplateListResponse {
    pub templates: Vec<TeamTemplateSummary>,
}

/// Response DTO for deploying a team template.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTemplateDeployResponse {
    pub ok: bool,
    pub template_id: String,
    pub template_name: String,
    pub created_agents: Vec<TeamTemplateCreatedAgent>,
    pub total_created: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamTemplateCreatedAgent {
    pub agent_id: String,
    pub display_name: String,
    pub org_level: String,
    pub role_name: String,
}

/// Load all embedded team templates.
pub fn load_embedded_templates() -> Vec<TeamTemplate> {
    serde_json::from_str(TEMPLATES_JSON).unwrap_or_default()
}

/// List all templates as summaries.
pub fn list_templates() -> TeamTemplateListResponse {
    let templates = load_embedded_templates();
    let summaries = templates
        .into_iter()
        .map(|t| {
            let agents_preview = t
                .agents
                .iter()
                .map(|a| TeamTemplateAgentPreview {
                    display_name: a.display_name.clone(),
                    org_level: a.org_level.clone(),
                    agent_type: a.r#type.clone(),
                    role_name: a.role_name.clone(),
                    domain: a.domain.clone(),
                })
                .collect::<Vec<_>>();
            TeamTemplateSummary {
                id: t.id,
                name: t.name,
                name_ko: t.name_ko,
                category: t.category,
                description: t.description,
                icon: t.icon,
                agent_count: agents_preview.len(),
                agents_preview,
            }
        })
        .collect();
    TeamTemplateListResponse { templates: summaries }
}

/// Find a template by id.
pub fn find_template(template_id: &str) -> Option<TeamTemplate> {
    load_embedded_templates()
        .into_iter()
        .find(|t| t.id == template_id)
}

/// Convert template agents to RuntimeUserAgent instances, wiring up reports_to.
pub fn instantiate_template_agents(template: &TeamTemplate) -> Vec<RuntimeUserAgent> {
    let mut agents = Vec::new();
    let mut orchestrator_id: Option<String> = None;

    // First pass: create orchestrator
    for ta in &template.agents {
        if ta.org_level == "orchestrator" {
            let id = uuid::Uuid::new_v4().to_string();
            orchestrator_id = Some(id.clone());
            agents.push(RuntimeUserAgent {
                id,
                r#type: ta.r#type.clone(),
                display_name: ta.display_name.clone(),
                persona_summary: ta.persona_summary.clone(),
                org_level: ta.org_level.clone(),
                role_name: ta.role_name.clone(),
                primary_goal: ta.primary_goal.clone(),
                reports_to: None,
                created_at: Utc::now().to_rfc3339(),
                tone: ta.tone.clone(),
                strengths: ta.strengths.clone(),
                limitations: ta.limitations.clone(),
                primary_kpis: ta.primary_kpis.clone(),
                model_override: None,
                domain: ta.domain.clone(),
            });
            break;
        }
    }

    // Second pass: create workers
    for ta in &template.agents {
        if ta.org_level != "orchestrator" {
            agents.push(RuntimeUserAgent {
                id: uuid::Uuid::new_v4().to_string(),
                r#type: ta.r#type.clone(),
                display_name: ta.display_name.clone(),
                persona_summary: ta.persona_summary.clone(),
                org_level: ta.org_level.clone(),
                role_name: ta.role_name.clone(),
                primary_goal: ta.primary_goal.clone(),
                reports_to: orchestrator_id.clone(),
                created_at: Utc::now().to_rfc3339(),
                tone: ta.tone.clone(),
                strengths: ta.strengths.clone(),
                limitations: ta.limitations.clone(),
                primary_kpis: ta.primary_kpis.clone(),
                model_override: None,
                domain: ta.domain.clone(),
            });
        }
    }

    agents
}

/// Recommend team template(s) based on project context analysis.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamRecommendation {
    pub template_id: String,
    pub template_name: String,
    pub template_name_ko: Option<String>,
    pub reason: String,
    pub confidence: u8, // 0-100
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamRecommendationResponse {
    pub recommendations: Vec<TeamRecommendation>,
    pub project_languages: Vec<String>,
}

/// Response for LLM-generated team.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateTeamResponse {
    pub ok: bool,
    pub instruction: String,
    pub generated_template: TeamTemplate,
    pub message: String,
}

/// Call Claude API to generate a team composition from natural language.
pub async fn generate_team_with_llm(instruction: &str) -> Result<TeamTemplate, String> {
    let api_key = std::env::var("ANTHROPIC_API_KEY")
        .map_err(|_| "ANTHROPIC_API_KEY 환경변수가 설정되지 않았습니다.".to_string())?;

    let existing_templates = load_embedded_templates();
    let template_ids: Vec<&str> = existing_templates.iter().map(|t| t.id.as_str()).collect();

    let prompt = format!(
        r#"사용자가 다음과 같은 팀을 원합니다:
"{instruction}"

아래 JSON 형식으로 팀 구성을 생성해 주세요. 반드시 유효한 JSON만 출력하고, 다른 텍스트는 포함하지 마세요.

규칙:
- orchestrator는 반드시 1명, 나머지는 worker (2-4명)
- type은 "claude", "gemini", "codex" 중 선택 (orchestrator는 보통 claude, 코드 작업 worker는 codex, 콘텐츠/분석 worker는 gemini)
- domain은 "development", "marketing", "business", "data", "content" 중 선택
- category도 위 domain 목록 중 하나
- id는 기존 템플릿({existing})과 겹치지 않는 고유 kebab-case
- 모든 텍스트는 한국어

JSON 스키마:
{{
  "id": "string",
  "name": "string (영문)",
  "nameKo": "string (한국어)",
  "category": "string",
  "description": "string",
  "icon": "code|terminal|megaphone|briefcase|database|pencil",
  "agents": [
    {{
      "type": "claude|gemini|codex",
      "displayName": "string",
      "personaSummary": "string",
      "orgLevel": "orchestrator|worker",
      "roleName": "string (kebab-case)",
      "primaryGoal": "string",
      "domain": "string",
      "tone": "string",
      "strengths": ["string"],
      "limitations": ["string"],
      "primaryKpis": ["string"]
    }}
  ]
}}"#,
        instruction = instruction,
        existing = template_ids.join(", "),
    );

    let client = reqwest::Client::new();
    let body = serde_json::json!({
        "model": "claude-sonnet-4-6",
        "max_tokens": 4000,
        "messages": [{"role": "user", "content": prompt}]
    });

    let response = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", &api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("HTTP 오류: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let preview: String = text.chars().take(300).collect();
        return Err(format!("API {status}: {preview}"));
    }

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("응답 파싱 오류: {e}"))?;

    let text = json["content"]
        .as_array()
        .and_then(|blocks| {
            blocks
                .iter()
                .find(|block| block["type"].as_str() == Some("text"))
                .and_then(|block| block["text"].as_str())
        })
        .ok_or_else(|| "응답에 text 블록 없음".to_string())?;

    // Extract JSON from the response (may be wrapped in markdown code blocks)
    let json_str = if let Some(start) = text.find('{') {
        let end = text.rfind('}').unwrap_or(text.len() - 1);
        &text[start..=end]
    } else {
        text
    };

    serde_json::from_str::<TeamTemplate>(json_str)
        .map_err(|e| format!("JSON 파싱 실패: {e}. 원본: {}", &json_str[..json_str.len().min(300)]))
}

pub fn recommend_templates(ctx: &ProjectContext) -> TeamRecommendationResponse {
    let templates = load_embedded_templates();
    let mut recommendations = Vec::new();

    let has_rust = ctx.rust.is_some();
    let has_node = !ctx.node.is_empty();
    let has_python = !ctx.python.is_empty();
    let has_frontend = ctx.node.iter().any(|n| {
        matches!(
            n.framework.as_deref(),
            Some("react") | Some("vue") | Some("next") | Some("svelte") | Some("angular")
        )
    });
    let has_ml = ctx.python.iter().any(|p| p.has_pytest)
        || ctx.languages.iter().any(|l| l == "python");

    for t in &templates {
        let (score, reason) = match t.id.as_str() {
            "fullstack-dev" => {
                if has_frontend && (has_rust || has_node) {
                    (90, "프론트엔드 + 백엔드 프로젝트 감지됨")
                } else if has_node && !has_rust {
                    (70, "Node.js 프로젝트 감지됨")
                } else if has_frontend {
                    (60, "프론트엔드 프레임워크 감지됨")
                } else {
                    (0, "")
                }
            }
            "rust-systems" => {
                if has_rust && !has_node {
                    (90, "Rust 전용 프로젝트 감지됨")
                } else if has_rust {
                    (50, "Rust 포함 프로젝트 감지됨")
                } else {
                    (0, "")
                }
            }
            "data-pipeline" => {
                if has_python && has_ml {
                    (85, "Python/ML 프로젝트 감지됨")
                } else if has_python {
                    (55, "Python 프로젝트 감지됨")
                } else {
                    (0, "")
                }
            }
            // Non-code templates are always available as secondary suggestions
            "digital-marketing" => (20, "마케팅 전략이 필요하면 추천"),
            "business-strategy" => (15, "사업 전략 수립이 필요하면 추천"),
            "content-production" => (15, "콘텐츠 제작이 필요하면 추천"),
            _ => (0, ""),
        };

        if score > 0 {
            recommendations.push(TeamRecommendation {
                template_id: t.id.clone(),
                template_name: t.name.clone(),
                template_name_ko: t.name_ko.clone(),
                reason: reason.to_string(),
                confidence: score,
            });
        }
    }

    recommendations.sort_by(|a, b| b.confidence.cmp(&a.confidence));

    TeamRecommendationResponse {
        recommendations,
        project_languages: ctx.languages.clone(),
    }
}
