use std::path::Path;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::info;

use super::project_analyzer::ProjectContext;
use crate::application::ports::outbound::RuntimeUserAgent;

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
    TeamTemplateListResponse {
        templates: summaries,
    }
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
    pub auto_composed_team: Option<AutoComposePreviewResponse>,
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

    serde_json::from_str::<TeamTemplate>(json_str).map_err(|e| {
        format!(
            "JSON 파싱 실패: {e}. 원본: {}",
            &json_str[..json_str.len().min(300)]
        )
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Auto-compose: project-analysis-based dynamic team composition
// ─────────────────────────────────────────────────────────────────────────────

/// Analysis summary produced by scanning ProjectContext.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoComposeAnalysis {
    pub stack_summary: String,
    pub detected_languages: Vec<String>,
    pub detected_frameworks: Vec<String>,
    pub has_testing: bool,
    pub is_polyglot: bool,
}

/// A single agent in the auto-compose preview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoComposeAgentPreview {
    pub display_name: String,
    pub r#type: String,
    pub org_level: String,
    pub role_name: String,
    pub domain: String,
    pub persona_summary: String,
    pub reason: String,
}

/// Preview response (analysis + proposed agents, no deployment).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoComposePreviewResponse {
    pub analysis: AutoComposeAnalysis,
    pub agents: Vec<AutoComposeAgentPreview>,
}

/// Deploy response (analysis + actually created agents).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoComposeDeployResponse {
    pub ok: bool,
    pub analysis: AutoComposeAnalysis,
    pub created_agents: Vec<TeamTemplateCreatedAgent>,
    pub total_created: usize,
}

/// Infer domain from a role name keyword.
pub fn infer_domain_from_role(role_name: &str) -> &'static str {
    let lower = role_name.to_lowercase();
    if lower.contains("data") || lower.contains("ml") || lower.contains("python") {
        "data"
    } else if lower.contains("marketing") || lower.contains("seo") {
        "marketing"
    } else if lower.contains("content") || lower.contains("writer") {
        "content"
    } else if lower.contains("business") || lower.contains("strategy") {
        "business"
    } else {
        "development"
    }
}

/// Analyze ProjectContext and produce a dynamic team composition.
pub fn compose_team_for_project(ctx: &ProjectContext) -> AutoComposePreviewResponse {
    let has_rust = ctx.rust.is_some();
    let has_node = !ctx.node.is_empty();
    let has_python = !ctx.python.is_empty();
    let has_frontend = ctx.node.iter().any(|n| {
        matches!(
            n.framework.as_deref(),
            Some("react") | Some("vue") | Some("next") | Some("svelte") | Some("angular")
        )
    });
    let frontend_framework = ctx
        .node
        .iter()
        .filter_map(|n| n.framework.as_deref())
        .find(|f| matches!(*f, "react" | "vue" | "next" | "svelte" | "angular"))
        .unwrap_or("unknown");
    let has_testing = ctx
        .rust
        .as_ref()
        .map(|r| r.members.iter().any(|m| m.has_tests))
        .unwrap_or(false)
        || ctx.python.iter().any(|p| p.has_pytest)
        || ctx
            .node
            .iter()
            .any(|n| n.scripts.contains_key("test") || n.scripts.contains_key("test:unit"));
    let lang_count = ctx.languages.len();
    let is_polyglot = lang_count >= 2;

    // Build frameworks list
    let mut frameworks: Vec<String> = Vec::new();
    for n in &ctx.node {
        if let Some(ref fw) = n.framework {
            if !frameworks.contains(fw) {
                frameworks.push(fw.clone());
            }
        }
    }
    if has_rust {
        frameworks.push("cargo".to_string());
    }
    for p in &ctx.python {
        if !frameworks.contains(&p.runner) {
            frameworks.push(p.runner.clone());
        }
    }

    let stack_parts: Vec<&str> = [
        if has_rust { Some("Rust") } else { None },
        if has_frontend {
            Some(frontend_framework)
        } else if has_node {
            Some("Node.js")
        } else {
            None
        },
        if has_python { Some("Python") } else { None },
    ]
    .into_iter()
    .flatten()
    .collect();
    let stack_summary = if stack_parts.is_empty() {
        "감지된 언어 없음".to_string()
    } else {
        stack_parts.join(" + ")
    };

    let analysis = AutoComposeAnalysis {
        stack_summary: stack_summary.clone(),
        detected_languages: ctx.languages.clone(),
        detected_frameworks: frameworks,
        has_testing,
        is_polyglot,
    };

    // Build agent list (max 5 total)
    let mut agents: Vec<AutoComposeAgentPreview> = Vec::new();

    // 1. Always: Strategy Orchestrator
    agents.push(AutoComposeAgentPreview {
        display_name: "Strategy Orchestrator".to_string(),
        r#type: "claude".to_string(),
        org_level: "orchestrator".to_string(),
        role_name: "strategy-orchestrator".to_string(),
        domain: "development".to_string(),
        persona_summary: format!(
            "{stack_summary} 프로젝트의 전략적 오케스트레이터. 작업 분배, 코드 리뷰 조정, 품질 관리를 총괄합니다."
        ),
        reason: "모든 팀에 필수인 오케스트레이터".to_string(),
    });

    // 2. Rust detected → Rust Backend Developer
    if has_rust {
        let members_desc = ctx
            .rust
            .as_ref()
            .map(|r| {
                r.members
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        agents.push(AutoComposeAgentPreview {
            display_name: "Rust Backend Developer".to_string(),
            r#type: "codex".to_string(),
            org_level: "worker".to_string(),
            role_name: "rust-backend-developer".to_string(),
            domain: "development".to_string(),
            persona_summary: format!(
                "Rust 백엔드 전문 개발자. Cargo 워크스페이스({members_desc}) 구조에 능숙하며, 안전하고 성능 높은 시스템 코드를 작성합니다."
            ),
            reason: "Rust/Cargo 프로젝트 감지됨".to_string(),
        });
    }

    // 3. Node + frontend framework → Frontend Developer
    if has_frontend {
        agents.push(AutoComposeAgentPreview {
            display_name: "Frontend Developer".to_string(),
            r#type: "codex".to_string(),
            org_level: "worker".to_string(),
            role_name: "frontend-developer".to_string(),
            domain: "development".to_string(),
            persona_summary: format!(
                "{frontend_framework} 기반 프론트엔드 전문 개발자. UI 컴포넌트, 상태 관리, 반응형 디자인을 담당합니다."
            ),
            reason: format!("{frontend_framework} 프레임워크 감지됨"),
        });
    } else if has_node && !has_rust {
        // 4. Node only (no frontend, no Rust) → Node Backend Developer
        agents.push(AutoComposeAgentPreview {
            display_name: "Node Backend Developer".to_string(),
            r#type: "codex".to_string(),
            org_level: "worker".to_string(),
            role_name: "node-backend-developer".to_string(),
            domain: "development".to_string(),
            persona_summary:
                "Node.js 백엔드 전문 개발자. API 설계, 서버 로직, 패키지 관리를 담당합니다."
                    .to_string(),
            reason: "Node.js 프로젝트 감지됨 (프론트엔드 프레임워크 없음)".to_string(),
        });
    }

    // 5. Python detected → Python Developer
    if has_python {
        let runner = ctx
            .python
            .first()
            .map(|p| p.runner.as_str())
            .unwrap_or("python");
        agents.push(AutoComposeAgentPreview {
            display_name: "Python Developer".to_string(),
            r#type: "codex".to_string(),
            org_level: "worker".to_string(),
            role_name: "python-developer".to_string(),
            domain: "data".to_string(),
            persona_summary: format!(
                "Python 전문 개발자 ({runner} 기반). 데이터 처리, 스크립트, 테스트 자동화를 담당합니다."
            ),
            reason: "Python 프로젝트 감지됨".to_string(),
        });
    }

    // Count workers so far
    let worker_count = agents.len() - 1; // exclude orchestrator

    // 6. Testing infra + 3+ workers → QA Engineer
    if has_testing && worker_count >= 2 && agents.len() < 5 {
        agents.push(AutoComposeAgentPreview {
            display_name: "QA Engineer".to_string(),
            r#type: "codex".to_string(),
            org_level: "worker".to_string(),
            role_name: "qa-engineer".to_string(),
            domain: "development".to_string(),
            persona_summary:
                "품질 보증 전문가. 테스트 작성, CI 파이프라인 검증, 코드 품질 게이트를 관리합니다."
                    .to_string(),
            reason: "테스트 인프라 감지 + 3명 이상 팀 규모".to_string(),
        });
    }

    // 7. Polyglot + 4+ agents → Integration Engineer
    if is_polyglot && agents.len() >= 4 && agents.len() < 5 {
        agents.push(AutoComposeAgentPreview {
            display_name: "Integration Engineer".to_string(),
            r#type: "claude".to_string(),
            org_level: "worker".to_string(),
            role_name: "integration-engineer".to_string(),
            domain: "development".to_string(),
            persona_summary: format!(
                "폴리글랏({}) 프로젝트 통합 전문가. 크로스 언어 인터페이스, 빌드 파이프라인, 모노레포 관리를 담당합니다.",
                ctx.languages.join("/")
            ),
            reason: format!("폴리글랏 프로젝트 ({}개 언어) + 4명 이상 팀", lang_count),
        });
    }

    // Enforce max 5
    agents.truncate(5);

    AutoComposePreviewResponse { analysis, agents }
}

/// Convert auto-composed agent previews into RuntimeUserAgent instances.
pub fn instantiate_composed_agents(agents: &[AutoComposeAgentPreview]) -> Vec<RuntimeUserAgent> {
    let mut result = Vec::new();
    let mut orchestrator_id: Option<String> = None;

    // First pass: orchestrator
    for a in agents {
        if a.org_level == "orchestrator" {
            let id = uuid::Uuid::new_v4().to_string();
            orchestrator_id = Some(id.clone());
            result.push(RuntimeUserAgent {
                id,
                r#type: a.r#type.clone(),
                display_name: a.display_name.clone(),
                persona_summary: a.persona_summary.clone(),
                org_level: a.org_level.clone(),
                role_name: a.role_name.clone(),
                primary_goal: format!("프로젝트 전체 개발 프로세스 조율 및 품질 관리"),
                reports_to: None,
                created_at: Utc::now().to_rfc3339(),
                tone: Some("전략적, 분석적".to_string()),
                strengths: vec![
                    "전체 아키텍처 이해".to_string(),
                    "작업 우선순위 조정".to_string(),
                ],
                limitations: vec!["직접 코드 구현보다 조율 역할".to_string()],
                primary_kpis: vec!["사이클 완료율".to_string(), "팀 생산성".to_string()],
                model_override: None,
                domain: Some(a.domain.clone()),
            });
            break;
        }
    }

    // Second pass: workers
    for a in agents {
        if a.org_level != "orchestrator" {
            result.push(RuntimeUserAgent {
                id: uuid::Uuid::new_v4().to_string(),
                r#type: a.r#type.clone(),
                display_name: a.display_name.clone(),
                persona_summary: a.persona_summary.clone(),
                org_level: a.org_level.clone(),
                role_name: a.role_name.clone(),
                primary_goal: format!("{} 도메인 전문 개발 및 구현", a.domain),
                reports_to: orchestrator_id.clone(),
                created_at: Utc::now().to_rfc3339(),
                tone: Some("실용적, 기술 중심".to_string()),
                strengths: vec![format!("{} 전문성", a.display_name)],
                limitations: vec![],
                primary_kpis: vec!["코드 품질".to_string(), "태스크 완료율".to_string()],
                model_override: None,
                domain: Some(a.domain.clone()),
            });
        }
    }

    result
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
    let has_ml =
        ctx.python.iter().any(|p| p.has_pytest) || ctx.languages.iter().any(|l| l == "python");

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

    // Auto-compose preview (only if at least one language detected)
    let auto_composed_team = if !ctx.languages.is_empty() {
        Some(compose_team_for_project(ctx))
    } else {
        None
    };

    TeamRecommendationResponse {
        recommendations,
        project_languages: ctx.languages.clone(),
        auto_composed_team,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Automatic (periodic) team composition
// ─────────────────────────────────────────────────────────────────────────────

const AUTO_COMPOSE_STATE_FILE: &str = ".agentCompany/auto-compose-state.json";

/// Persisted state so we know whether to re-compose.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AutoComposeState {
    pub last_composed_at: String,
    /// Sorted, comma-joined language list at time of last compose.
    pub languages_key: String,
    /// Number of agents that were created.
    pub agent_count: usize,
}

async fn load_auto_compose_state(workdir: &Path) -> Option<AutoComposeState> {
    let path = workdir.join(AUTO_COMPOSE_STATE_FILE);
    let content = fs::read_to_string(&path).await.ok()?;
    serde_json::from_str(&content).ok()
}

async fn save_auto_compose_state(workdir: &Path, state: &AutoComposeState) {
    let path = workdir.join(AUTO_COMPOSE_STATE_FILE);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent).await;
    }
    let json = serde_json::to_string_pretty(state).unwrap_or_default();
    let _ = fs::write(&path, json).await;
}

fn languages_key(ctx: &ProjectContext) -> String {
    let mut langs = ctx.languages.clone();
    langs.sort();
    langs.join(",")
}

/// Check whether auto-compose should run, and if so, compose and return agents.
///
/// Returns `Some(agents)` when composition is needed, `None` when skipped.
/// The caller is responsible for persisting agents to agents.json and broadcasting.
pub async fn maybe_auto_compose(
    workdir: &Path,
    ctx: &ProjectContext,
    current_agents: &[RuntimeUserAgent],
) -> Option<Vec<RuntimeUserAgent>> {
    if ctx.languages.is_empty() {
        return None;
    }

    let new_key = languages_key(ctx);

    // Check if only the default orchestrator exists (no real team yet)
    let has_real_team =
        current_agents.len() > 1 || current_agents.iter().any(|a| a.org_level == "worker");

    let state = load_auto_compose_state(workdir).await;

    let should_compose = match &state {
        // Never composed before — compose if there's no real team
        None => !has_real_team,
        // Previously composed — re-compose only if language set changed
        Some(s) => s.languages_key != new_key,
    };

    if !should_compose {
        return None;
    }

    info!(
        "auto-compose triggered: languages_key={}, has_real_team={}, prev={:?}",
        new_key,
        has_real_team,
        state.as_ref().map(|s| &s.languages_key),
    );

    let preview = compose_team_for_project(ctx);
    if preview.agents.is_empty() {
        return None;
    }

    let agents = instantiate_composed_agents(&preview.agents);
    let count = agents.len();

    save_auto_compose_state(
        workdir,
        &AutoComposeState {
            last_composed_at: Utc::now().to_rfc3339(),
            languages_key: new_key,
            agent_count: count,
        },
    )
    .await;

    Some(agents)
}
