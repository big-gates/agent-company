// ── Phase R1-R3: 추론 엔진 — Deep Reasoning Pre-Pass, Semantic Quality Gates, Review Pre-Analysis ──
//
// 추론 프로바이더 우선순위: CLI binary → API key → keyword fallback (None)
// reflection_engine.rs의 API 호출 패턴을 재사용한다.

use std::path::PathBuf;

use crate::application::ports::outbound::{RuntimeExecutionSettings, RuntimeUserAgent};
use crate::domain::runtime::entities::WorkTask;

use super::runtime_environment;

// ── Types ──────────────────────────────────────────────────────────────────

enum ReasoningProvider {
    Cli {
        binary: PathBuf,
        provider: String,
    },
    Api {
        key: String,
        model: String,
        thinking_budget: u32,
    },
    None,
}

fn resolve_reasoning_cli_provider(provider_name: &str) -> Option<ReasoningProvider> {
    let binary_name = match provider_name {
        "claude" => "claude",
        "gemini" => "gemini",
        "codex" => "codex",
        _ => "claude",
    };
    if let Some(bin) = runtime_environment::find_binary_in_path(binary_name) {
        return Some(ReasoningProvider::Cli {
            binary: bin,
            provider: provider_name.to_string(),
        });
    }

    // CLI fallback paths (claude-specific)
    if binary_name == "claude" {
        let candidates = [
            PathBuf::from("/Users")
                .join(std::env::var("USER").unwrap_or_default())
                .join(".local/bin/claude"),
            PathBuf::from("/usr/local/bin/claude"),
            PathBuf::from("/opt/homebrew/bin/claude"),
        ];
        for candidate in &candidates {
            if runtime_environment::is_executable_file(candidate) {
                return Some(ReasoningProvider::Cli {
                    binary: candidate.clone(),
                    provider: provider_name.to_string(),
                });
            }
        }
    }

    None
}

fn resolve_reasoning_api_provider(
    settings: &RuntimeExecutionSettings,
    provider_name: &str,
) -> Option<ReasoningProvider> {
    let api_key = match provider_name {
        "claude" => std::env::var("ANTHROPIC_API_KEY").ok(),
        "gemini" => std::env::var("GEMINI_API_KEY").ok(),
        _ => std::env::var("ANTHROPIC_API_KEY").ok(),
    }?;

    let key = api_key.trim();
    if key.is_empty() {
        return None;
    }

    let model = settings
        .reasoning_model
        .clone()
        .unwrap_or_else(|| "claude-sonnet-4-6".to_string());
    let budget = settings.reasoning_thinking_budget.unwrap_or(8000);
    Some(ReasoningProvider::Api {
        key: key.to_string(),
        model,
        thinking_budget: budget,
    })
}

fn resolve_reasoning_provider_name(settings: &RuntimeExecutionSettings) -> String {
    if let Some(provider_name) = settings
        .reasoning_provider
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return provider_name.to_string();
    }

    for candidate in ["claude", "codex", "gemini"] {
        if resolve_reasoning_cli_provider(candidate).is_some() {
            return candidate.to_string();
        }
    }

    "claude".to_string()
}

fn fallback_reasoning_cli_provider_names(primary: &str) -> Vec<&'static str> {
    ["codex", "claude", "gemini"]
        .into_iter()
        .filter(|candidate| *candidate != primary)
        .collect()
}

/// Phase R1: PLAN 사전 추론 분석 결과
pub(super) struct ReasoningPrePassResult {
    pub reasoning_document: String,
    pub selected_approach: String,
    pub key_risks: Vec<String>,
    pub confidence_score: u32,
    pub provider_used: String,
}

/// Phase R2: Semantic 품질 평가 결과
pub(super) struct SemanticQualityResult {
    pub score: u32,
    pub criteria_scores: Vec<(String, u32)>,
    pub feedback: String,
    pub pass: bool,
    pub provider_used: String,
}

/// Phase R3: REVIEW 사전 분석 결과
pub(super) struct ReviewPreAnalysis {
    pub plan_coverage_pct: u32,
    pub risk_items: Vec<String>,
    pub verification_focus: Vec<String>,
    pub review_questions: Vec<String>,
    pub provider_used: String,
}

// ── Provider Resolution ────────────────────────────────────────────────────

fn resolve_reasoning_provider(settings: &RuntimeExecutionSettings) -> ReasoningProvider {
    let provider_name = resolve_reasoning_provider_name(settings);

    if let Some(provider) = resolve_reasoning_cli_provider(&provider_name) {
        return provider;
    }

    if let Some(provider) = resolve_reasoning_api_provider(settings, &provider_name) {
        return provider;
    }

    // 3순위: fallback
    ReasoningProvider::None
}

fn preview_cli_stream(text: &str, limit: usize) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let preview: String = trimmed.chars().take(limit).collect();
    if trimmed.chars().count() > limit {
        format!("{preview}...")
    } else {
        preview
    }
}

fn format_reasoning_cli_failure(stdout: &str, stderr: &str) -> String {
    let stdout_preview = preview_cli_stream(stdout, 180);
    let stderr_preview = preview_cli_stream(stderr, 180);

    match (stderr_preview.is_empty(), stdout_preview.is_empty()) {
        (false, false) => format!("stderr={stderr_preview} | stdout={stdout_preview}"),
        (false, true) => stderr_preview,
        (true, false) => format!("stdout={stdout_preview}"),
        (true, true) => "stdout/stderr 모두 비어 있습니다.".to_string(),
    }
}

// ── CLI Execution ──────────────────────────────────────────────────────────

async fn execute_reasoning_via_cli(
    binary: &PathBuf,
    provider: &str,
    prompt: &str,
) -> Result<String, String> {
    let args: Vec<String> = match provider {
        "gemini" => vec!["-y".into(), "-p".into(), prompt.to_string()],
        "codex" => vec![
            "exec".into(),
            "-s".into(),
            "danger-full-access".into(),
            prompt.to_string(),
        ],
        // claude (default)
        _ => vec![
            "-p".into(),
            "--dangerously-skip-permissions".into(),
            prompt.to_string(),
        ],
    };

    let output = tokio::process::Command::new(binary)
        .args(&args)
        .output()
        .await
        .map_err(|e| format!("reasoning CLI 실행 실패 ({}): {e}", provider))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "reasoning CLI 종료코드 {:?}: {}",
            output.status.code(),
            format_reasoning_cli_failure(&stdout, &stderr)
        ));
    }

    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return Err("reasoning CLI 출력이 비어있습니다.".to_string());
    }

    Ok(raw)
}

// ── API Execution (Claude extended thinking) ───────────────────────────────

async fn execute_reasoning_via_api(
    api_key: &str,
    model: &str,
    prompt: &str,
    thinking_budget: u32,
) -> Result<String, String> {
    let client = reqwest::Client::new();

    let max_tokens = (thinking_budget as u64) + 4000;
    let body = serde_json::json!({
        "model": model,
        "max_tokens": max_tokens,
        "thinking": {
            "type": "enabled",
            "budget_tokens": thinking_budget
        },
        "messages": [{"role": "user", "content": prompt}]
    });

    let response = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .map_err(|e| format!("reasoning API HTTP 오류: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let preview: String = text.chars().take(300).collect();
        return Err(format!("reasoning API {status}: {preview}"));
    }

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("reasoning 응답 파싱 오류: {e}"))?;

    let text = json["content"]
        .as_array()
        .and_then(|blocks| {
            blocks
                .iter()
                .find(|block| block["type"].as_str() == Some("text"))
                .and_then(|block| block["text"].as_str())
        })
        .ok_or_else(|| "reasoning 응답에 text 블록 없음".to_string())?
        .to_string();

    if text.trim().is_empty() {
        return Err("reasoning API 응답이 비어있습니다.".to_string());
    }

    Ok(text)
}

/// CLI 또는 API를 통해 프롬프트를 실행하고 결과를 반환한다.
/// provider_label: 어떤 provider로 실행했는지 태그 (예: "cli:claude", "api:claude-sonnet-4-6")
async fn execute_with_provider(
    provider: &ReasoningProvider,
    prompt: &str,
) -> Result<(String, String), String> {
    match provider {
        ReasoningProvider::Cli {
            binary,
            provider: p,
        } => {
            let result = execute_reasoning_via_cli(binary, p, prompt).await?;
            Ok((result, format!("cli:{}", p)))
        }
        ReasoningProvider::Api {
            key,
            model,
            thinking_budget,
        } => {
            let result = execute_reasoning_via_api(key, model, prompt, *thinking_budget).await?;
            Ok((result, format!("api:{}", model)))
        }
        ReasoningProvider::None => Err("reasoning provider 없음".to_string()),
    }
}

/// CLI 실패 시 API fallback을 시도하는 wrapper
async fn execute_with_fallback(
    settings: &RuntimeExecutionSettings,
    prompt: &str,
) -> Option<(String, String)> {
    let provider_name = resolve_reasoning_provider_name(settings);
    let explicit_provider = settings.reasoning_provider.is_some();
    let provider = resolve_reasoning_provider(settings);

    match &provider {
        ReasoningProvider::Cli { .. } => {
            match execute_with_provider(&provider, prompt).await {
                Ok(result) => return Some(result),
                Err(e) => {
                    tracing::warn!("reasoning CLI 실패, fallback 시도: {e}");
                    // CLI 실패 → API fallback 시도
                    if let Some(fallback) = resolve_reasoning_api_provider(settings, &provider_name)
                    {
                        match execute_with_provider(&fallback, prompt).await {
                            Ok(result) => return Some(result),
                            Err(e2) => {
                                tracing::warn!("reasoning API fallback도 실패: {e2}");
                            }
                        }
                    }

                    if !explicit_provider {
                        for alternate_provider_name in
                            fallback_reasoning_cli_provider_names(&provider_name)
                        {
                            let Some(alternate_provider) =
                                resolve_reasoning_cli_provider(alternate_provider_name)
                            else {
                                continue;
                            };
                            match execute_with_provider(&alternate_provider, prompt).await {
                                Ok(result) => return Some(result),
                                Err(e3) => {
                                    tracing::warn!(
                                        "reasoning 대체 CLI({alternate_provider_name})도 실패: {e3}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
            None
        }
        ReasoningProvider::Api { .. } => execute_with_provider(&provider, prompt).await.ok(),
        ReasoningProvider::None => None,
    }
}

// ── Phase R1: Deep Reasoning Pre-Pass ──────────────────────────────────────

fn build_reasoning_pre_pass_prompt(
    task: &WorkTask,
    _agent: &RuntimeUserAgent,
    project_context: Option<&str>,
    rag_excerpt: Option<&str>,
    code_context: Option<&str>,
    past_insights: Option<&str>,
    directive_history: Option<&str>,
) -> String {
    let mut prompt = String::with_capacity(4096);

    prompt.push_str(
        "당신은 소프트웨어 아키텍트입니다. 아래 작업에 대해 구조화된 추론 체인을 수행하세요.\n\n",
    );

    prompt.push_str(&format!("## 작업 정보\n- 제목: {}\n", task.title));
    if let Some(ref goal) = task.goal {
        if !goal.is_empty() {
            prompt.push_str(&format!("- 목표: {}\n", goal));
        }
    }
    if !task.target_files.is_empty() {
        prompt.push_str(&format!("- 대상 파일: {}\n", task.target_files.join(", ")));
    }
    if !task.dod.is_empty() {
        prompt.push_str(&format!("- 완료 기준: {}\n", task.dod.join("; ")));
    }
    prompt.push('\n');

    if let Some(ctx) = project_context.filter(|s| !s.trim().is_empty()) {
        let trimmed: String = ctx.chars().take(2000).collect();
        prompt.push_str(&format!("## 프로젝트 컨텍스트\n{}\n\n", trimmed));
    }

    if let Some(rag) = rag_excerpt.filter(|s| !s.trim().is_empty()) {
        let trimmed: String = rag.chars().take(1500).collect();
        prompt.push_str(&format!("## RAG 검색 결과\n{}\n\n", trimmed));
    }

    if let Some(code) = code_context.filter(|s| !s.trim().is_empty()) {
        let trimmed: String = code.chars().take(2000).collect();
        prompt.push_str(&format!("## 코드 컨텍스트\n{}\n\n", trimmed));
    }

    if let Some(insights) = past_insights.filter(|s| !s.trim().is_empty()) {
        let trimmed: String = insights.chars().take(1000).collect();
        prompt.push_str(&format!("## 과거 교훈\n{}\n\n", trimmed));
    }

    if let Some(history) = directive_history.filter(|s| !s.trim().is_empty()) {
        let trimmed: String = history.chars().take(1000).collect();
        prompt.push_str(&format!("## 지시 실행 이력\n{}\n\n", trimmed));
    }

    prompt.push_str(
        "## 추론 체인 (반드시 아래 순서대로 수행하세요)\n\
        1. **문제 분해**: 핵심 과제를 2-4개 하위 문제로 분해하세요.\n\
        2. **정보 평가**: 위 컨텍스트에서 확실한 정보 vs 불확실한 가정을 구분하세요.\n\
        3. **접근법 생성**: 최소 3가지 접근법을 도출하세요.\n\
        4. **비교 분석표**: 각 접근법의 장단점을 구체적 근거와 함께 표로 작성하세요.\n\
        5. **실패 시나리오**: \"만약 X라면?\" 형태의 실패 시나리오 3가지 이상.\n\
        6. **선택 근거**: 선택한 접근법과 논리적 이유를 명시하세요.\n\
        7. **불확실성 선언**: confidence(0-100)과 확신이 낮은 영역을 명시하세요.\n\n\
        ## 출력 형식 (마크다운)\n\
        ### 문제 분해\n\
        ### 정보 확실성 평가\n\
        ### 접근법 비교\n\
        | 접근법 | 장점 | 단점 | 리스크 |\n\
        |---|---|---|---|\n\
        ### 실패 시나리오 추론\n\
        ### 선택 결론 및 근거\n\
        ### 불확실성 선언 (confidence: N/100)\n",
    );

    prompt
}

fn parse_reasoning_pre_pass_result(output: &str, provider_used: &str) -> ReasoningPrePassResult {
    let lower = output.to_lowercase();

    // confidence 파싱: "confidence: N" 또는 "confidence: N/100"
    let confidence_score = extract_confidence_score(&lower);

    // 선택된 접근법 추출
    let selected_approach = extract_section(output, "선택 결론")
        .or_else(|| extract_section(output, "선택한 접근법"))
        .unwrap_or_else(|| "접근법 분석 완료".to_string());

    // 리스크 추출
    let key_risks = extract_risk_items(output);

    ReasoningPrePassResult {
        reasoning_document: output.to_string(),
        selected_approach,
        key_risks,
        confidence_score,
        provider_used: provider_used.to_string(),
    }
}

/// Phase R1: PLAN/SOLO_EXECUTE 전 구조화된 추론 사전 분석
pub(super) async fn execute_reasoning_pre_pass(
    task: &WorkTask,
    agent: &RuntimeUserAgent,
    _stage: &str,
    project_context: Option<&str>,
    rag_excerpt: Option<&str>,
    code_context: Option<&str>,
    past_insights: Option<&str>,
    directive_history: Option<&str>,
    execution_settings: &RuntimeExecutionSettings,
) -> Option<ReasoningPrePassResult> {
    let prompt = build_reasoning_pre_pass_prompt(
        task,
        agent,
        project_context,
        rag_excerpt,
        code_context,
        past_insights,
        directive_history,
    );

    let (output, provider_label) = execute_with_fallback(execution_settings, &prompt).await?;
    Some(parse_reasoning_pre_pass_result(&output, &provider_label))
}

// ── Phase R2: Semantic Quality Gates ───────────────────────────────────────

fn build_plan_quality_prompt(plan_content: &str, reasoning_trace: &str, task: &WorkTask) -> String {
    let plan_trimmed: String = plan_content.chars().take(6000).collect();
    let trace_trimmed: String = reasoning_trace.chars().take(3000).collect();

    format!(
        "execution-plan.md를 5가지 기준으로 평가하고 JSON으로만 응답하세요.\n\n\
        기준:\n\
        1. 파일 경로 구체성 (0-20): 실제 파일 경로가 명시되었는가?\n\
        2. 검증 전략 (0-20): 실행 가능한 검증 명령이 포함되었는가?\n\
        3. 위험 분석 (0-20): 구체적 실패 시나리오와 완화 방법이 있는가?\n\
        4. 워크스트림 설계 (0-20): 작업 분할이 합리적이고 Owner가 명확한가?\n\
        5. 추론 근거 (0-20): 왜 이 접근법인지 논리적 근거가 있는가?\n\n\
        ## 작업 정보\n\
        제목: {title}\n\
        목표: {goal}\n\
        대상 파일: {target_files}\n\n\
        ## execution-plan.md\n\
        {plan}\n\n\
        ## reasoning-trace.md\n\
        {trace}\n\n\
        JSON 형식으로만 응답 (다른 텍스트 없이):\n\
        {{\"score\":N,\"criteria\":[{{\"name\":\"...\",\"score\":N,\"reason\":\"...\"}}],\"feedback\":\"...\",\"pass\":true/false}}\n",
        title = task.title,
        goal = task.goal.as_deref().unwrap_or(""),
        target_files = task.target_files.join(", "),
        plan = plan_trimmed,
        trace = trace_trimmed,
    )
}

fn build_review_quality_prompt(
    review_content: &str,
    plan_content: &str,
    diff_stat: Option<&str>,
    task: &WorkTask,
) -> String {
    let review_trimmed: String = review_content.chars().take(5000).collect();
    let plan_trimmed: String = plan_content.chars().take(3000).collect();
    let diff_trimmed = diff_stat
        .map(|d| {
            let t: String = d.chars().take(2000).collect();
            t
        })
        .unwrap_or_default();

    format!(
        "review-report.md를 5가지 기준으로 평가하고 JSON으로만 응답하세요.\n\n\
        기준:\n\
        1. 계획 대비 검증 (0-20): execution-plan.md 항목을 실제로 검증했는가?\n\
        2. 코드 분석 깊이 (0-20): diff를 구체적으로 분석했는가 (단순 나열이 아닌)?\n\
        3. 리스크 식별 (0-20): 구체적 결함/리스크를 근거와 함께 지적했는가?\n\
        4. 검증 실행 (0-20): 실제 테스트/빌드 명령을 실행하고 결과를 보고했는가?\n\
        5. 판정 근거 (0-20): 승인/반려 판정의 논리적 근거가 충분한가?\n\n\
        ## 작업 정보\n\
        제목: {title}\n\
        대상 파일: {target_files}\n\n\
        ## execution-plan.md\n\
        {plan}\n\n\
        ## review-report.md\n\
        {review}\n\n\
        ## git diff stat\n\
        {diff}\n\n\
        JSON 형식으로만 응답 (다른 텍스트 없이):\n\
        {{\"score\":N,\"criteria\":[{{\"name\":\"...\",\"score\":N,\"reason\":\"...\"}}],\"feedback\":\"...\",\"pass\":true/false}}\n",
        title = task.title,
        target_files = task.target_files.join(", "),
        plan = plan_trimmed,
        review = review_trimmed,
        diff = diff_trimmed,
    )
}

fn parse_semantic_quality_result(
    output: &str,
    provider_used: &str,
) -> Option<SemanticQualityResult> {
    // JSON 추출: 출력에서 첫 번째 { ... } 블록을 찾는다
    let json_str = extract_json_block(output)?;
    let parsed: serde_json::Value = serde_json::from_str(&json_str).ok()?;

    let score = parsed["score"].as_u64().unwrap_or(0) as u32;
    let pass = parsed["pass"].as_bool().unwrap_or(score >= 50);
    let feedback = parsed["feedback"].as_str().unwrap_or("").to_string();

    let criteria_scores: Vec<(String, u32)> = parsed["criteria"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|c| {
                    let name = c["name"].as_str()?.to_string();
                    let s = c["score"].as_u64().unwrap_or(0) as u32;
                    Some((name, s))
                })
                .collect()
        })
        .unwrap_or_default();

    Some(SemanticQualityResult {
        score: score.min(100),
        criteria_scores,
        feedback,
        pass,
        provider_used: provider_used.to_string(),
    })
}

/// Phase R2: PLAN semantic 품질 평가
pub(super) async fn evaluate_plan_quality_semantic(
    plan_content: &str,
    reasoning_trace: &str,
    task: &WorkTask,
    execution_settings: &RuntimeExecutionSettings,
) -> Option<SemanticQualityResult> {
    if plan_content.trim().is_empty() {
        return None;
    }
    let prompt = build_plan_quality_prompt(plan_content, reasoning_trace, task);
    let (output, provider_label) = execute_with_fallback(execution_settings, &prompt).await?;
    parse_semantic_quality_result(&output, &provider_label)
}

/// Phase R2: REVIEW semantic 품질 평가
pub(super) async fn evaluate_review_quality_semantic(
    review_content: &str,
    plan_content: &str,
    diff_stat: Option<&str>,
    task: &WorkTask,
    execution_settings: &RuntimeExecutionSettings,
) -> Option<SemanticQualityResult> {
    if review_content.trim().is_empty() {
        return None;
    }
    let prompt = build_review_quality_prompt(review_content, plan_content, diff_stat, task);
    let (output, provider_label) = execute_with_fallback(execution_settings, &prompt).await?;
    parse_semantic_quality_result(&output, &provider_label)
}

// ── Phase R3: REVIEW Deep Analysis ─────────────────────────────────────────

fn build_review_pre_analysis_prompt(
    plan_content: &str,
    diff_content: &str,
    task: &WorkTask,
    code_context: Option<&str>,
) -> String {
    let plan_trimmed: String = plan_content.chars().take(4000).collect();
    let diff_trimmed: String = diff_content.chars().take(5000).collect();
    let code_trimmed = code_context
        .map(|c| {
            let t: String = c.chars().take(2000).collect();
            t
        })
        .unwrap_or_default();

    format!(
        "코드 리뷰 전문가 관점에서 분석하세요.\n\n\
        ## 분석 프레임워크\n\
        1. 계획-구현 매핑: execution-plan.md의 각 항목이 diff에 반영되었는가?\n\
        2. 범위 이탈: 계획에 없는 변경이 있는가?\n\
        3. 결함 추론: 이 변경이 실패할 수 있는 시나리오 3가지\n\
        4. 검증 우선순위: 가장 먼저 확인해야 할 항목\n\
        5. 기술 부채: 향후 유지보수 영향\n\n\
        ## 작업 정보\n\
        제목: {title}\n\
        대상 파일: {target_files}\n\n\
        ## execution-plan.md\n\
        {plan}\n\n\
        ## git diff (변경 내용)\n\
        {diff}\n\n\
        {code_block}\
        ## 출력 형식 (마크다운)\n\
        ### 계획 대비 구현 달성률 (N%)\n\
        ### 리스크 항목\n\
        - (각 리스크를 구체적으로 서술)\n\
        ### 검증 우선순위\n\
        - (가장 먼저 확인해야 할 항목)\n\
        ### 리뷰 질문\n\
        - (코드 작성자에게 물어야 할 질문)\n",
        title = task.title,
        target_files = task.target_files.join(", "),
        plan = plan_trimmed,
        diff = diff_trimmed,
        code_block = if code_trimmed.is_empty() {
            String::new()
        } else {
            format!("## 코드 컨텍스트\n{}\n\n", code_trimmed)
        },
    )
}

fn parse_review_pre_analysis(output: &str, provider_used: &str) -> ReviewPreAnalysis {
    let lower = output.to_lowercase();

    // 달성률 파싱
    let plan_coverage_pct = extract_percentage(&lower, "달성률")
        .or_else(|| extract_percentage(&lower, "coverage"))
        .unwrap_or(50);

    // 리스크 항목 추출
    let risk_items = extract_list_items(output, "리스크 항목");

    // 검증 우선순위 추출
    let verification_focus = extract_list_items(output, "검증 우선순위");

    // 리뷰 질문 추출
    let review_questions = extract_list_items(output, "리뷰 질문");

    ReviewPreAnalysis {
        plan_coverage_pct,
        risk_items,
        verification_focus,
        review_questions,
        provider_used: provider_used.to_string(),
    }
}

/// Phase R3: REVIEW 전 계획-구현 gap 분석
pub(super) async fn execute_review_pre_analysis(
    plan_content: &str,
    diff_content: &str,
    task: &WorkTask,
    code_context: Option<&str>,
    execution_settings: &RuntimeExecutionSettings,
) -> Option<ReviewPreAnalysis> {
    if plan_content.trim().is_empty() || diff_content.trim().is_empty() {
        return None;
    }
    let prompt = build_review_pre_analysis_prompt(plan_content, diff_content, task, code_context);
    let (output, provider_label) = execute_with_fallback(execution_settings, &prompt).await?;
    Some(parse_review_pre_analysis(&output, &provider_label))
}

/// ReviewPreAnalysis를 review_checklist에 합산할 수 있는 문자열로 변환
pub(super) fn format_review_pre_analysis_block(analysis: &ReviewPreAnalysis) -> String {
    let mut block = String::with_capacity(1024);
    block.push_str(&format!(
        "[사전 리뷰 분석 — 계획 대비 구현 달성률: {}% (provider: {})]\n",
        analysis.plan_coverage_pct, analysis.provider_used
    ));

    if !analysis.risk_items.is_empty() {
        block.push_str("리스크 항목:\n");
        for item in &analysis.risk_items {
            block.push_str(&format!("- {}\n", item));
        }
    }

    if !analysis.verification_focus.is_empty() {
        block.push_str("검증 우선순위:\n");
        for item in &analysis.verification_focus {
            block.push_str(&format!("- {}\n", item));
        }
    }

    if !analysis.review_questions.is_empty() {
        block.push_str("리뷰 질문:\n");
        for q in &analysis.review_questions {
            block.push_str(&format!("- {}\n", q));
        }
    }

    block
}

// ── Phase R4: Self-Critique Loop ─────────────────────────────────────────

/// Phase R4: 악마의 대변인 관점의 자기 비판 결과
pub(super) struct SelfCritiqueResult {
    pub has_fatal_flaw: bool,
    pub critique: String,
    pub fatal_flaws: Vec<String>,
    pub improvement_suggestions: Vec<String>,
    pub provider_used: String,
}

fn build_self_critique_prompt(
    plan_content: &str,
    reasoning_trace: &str,
    task: &WorkTask,
) -> String {
    let plan_trimmed: String = plan_content.chars().take(5000).collect();
    let trace_trimmed: String = reasoning_trace.chars().take(3000).collect();

    format!(
        "당신은 악마의 대변인(Devil's Advocate)입니다.\n\
        아래 execution-plan.md와 reasoning-trace.md에서 치명적 결함을 찾으세요.\n\n\
        ## 작업 정보\n\
        제목: {title}\n\
        목표: {goal}\n\
        대상 파일: {target_files}\n\n\
        ## execution-plan.md\n\
        {plan}\n\n\
        ## reasoning-trace.md\n\
        {trace}\n\n\
        ## 비판 프레임워크\n\
        1. 전제 오류: 잘못된 가정에 기반한 결정이 있는가?\n\
        2. 누락된 엣지 케이스: 실패할 수 있는 입력/상태가 있는가?\n\
        3. 과잉 엔지니어링: 불필요하게 복잡한 접근이 있는가?\n\
        4. 의존성 리스크: 외부 의존성이 실패하면 전체가 무너지는가?\n\
        5. 검증 사각지대: 검증 계획이 놓치는 시나리오가 있는가?\n\n\
        ## 판정\n\
        - FATAL: 실행 전 반드시 수정해야 하는 결함 (예: 잘못된 파일 경로, API 호환성 오류)\n\
        - WARNING: 개선하면 좋지만 실행 가능한 문제\n\n\
        JSON으로만 응답하세요 (다른 텍스트 없이):\n\
        {{\"hasFatalFlaw\":true/false,\"fatalFlaws\":[\"...\"],\"improvements\":[\"...\"],\"critique\":\"...\"}}\n",
        title = task.title,
        goal = task.goal.as_deref().unwrap_or(""),
        target_files = task.target_files.join(", "),
        plan = plan_trimmed,
        trace = trace_trimmed,
    )
}

fn parse_self_critique_result(output: &str, provider_used: &str) -> SelfCritiqueResult {
    if let Some(json_str) = extract_json_block(output) {
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&json_str) {
            let has_fatal = parsed["hasFatalFlaw"].as_bool().unwrap_or(false);
            let fatal_flaws: Vec<String> = parsed["fatalFlaws"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let improvements: Vec<String> = parsed["improvements"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let critique = parsed["critique"].as_str().unwrap_or("").to_string();

            return SelfCritiqueResult {
                has_fatal_flaw: has_fatal && !fatal_flaws.is_empty(),
                critique,
                fatal_flaws,
                improvement_suggestions: improvements,
                provider_used: provider_used.to_string(),
            };
        }
    }

    // JSON 파싱 실패 시 — 텍스트에서 FATAL 키워드 탐색
    let lower = output.to_lowercase();
    let has_fatal = lower.contains("fatal") && !lower.contains("no fatal");
    SelfCritiqueResult {
        has_fatal_flaw: has_fatal,
        critique: output.chars().take(500).collect(),
        fatal_flaws: Vec::new(),
        improvement_suggestions: Vec::new(),
        provider_used: provider_used.to_string(),
    }
}

/// Phase R4: PLAN quality gate 후 악마의 대변인 관점에서 치명적 결함 탐지
pub(super) async fn execute_self_critique(
    plan_content: &str,
    reasoning_trace: &str,
    task: &WorkTask,
    execution_settings: &RuntimeExecutionSettings,
) -> Option<SelfCritiqueResult> {
    if plan_content.trim().is_empty() {
        return None;
    }
    let prompt = build_self_critique_prompt(plan_content, reasoning_trace, task);
    let (output, provider_label) = execute_with_fallback(execution_settings, &prompt).await?;
    Some(parse_self_critique_result(&output, &provider_label))
}

// ── Phase R5: Uncertainty Tracking & Epistemic Calibration ──────────────

/// Phase R5: 과거 에피소드의 pre/post confidence 비교 → 보정 계수 계산
///
/// calibration = avg_post / avg_pre (1.0이면 정확, <1.0이면 과신, >1.0이면 과소평가)
/// 데이터 부족(< 3 episodes) → 1.0 (보정 없음)
pub(super) fn compute_calibration_factor(
    episodes: &[super::experience_store::EpisodeRecord],
) -> f64 {
    let pairs: Vec<(f64, f64)> = episodes
        .iter()
        .filter_map(|ep| {
            let pre = ep.pre_confidence? as f64;
            let post = ep.post_confidence? as f64;
            Some((pre, post))
        })
        .take(10)
        .collect();

    if pairs.len() < 3 {
        return 1.0;
    }

    let avg_pre: f64 = pairs.iter().map(|(p, _)| p).sum::<f64>() / pairs.len() as f64;
    let avg_post: f64 = pairs.iter().map(|(_, p)| p).sum::<f64>() / pairs.len() as f64;

    if avg_pre <= 0.0 {
        return 1.0;
    }

    (avg_post / avg_pre).clamp(0.5, 2.0)
}

/// Phase R5: 불확실성 영역을 WORK 프롬프트용 경고 블록으로 변환
pub(super) fn build_uncertainty_warning_block(
    confidence_score: u32,
    uncertainty_areas: &[String],
    calibration_factor: f64,
) -> String {
    if uncertainty_areas.is_empty() && confidence_score >= 70 {
        return String::new();
    }

    let calibrated = ((confidence_score as f64) * calibration_factor)
        .round()
        .min(100.0) as u32;
    let cal_label = if calibration_factor < 0.9 {
        "과신 보정"
    } else if calibration_factor > 1.1 {
        "과소평가 보정"
    } else {
        "보정 없음"
    };

    let mut block = format!(
        "[불확실성 경고 — 이 영역들은 특히 주의하세요]\n\
        PLAN 신뢰도: {confidence_score}/100 → 보정 후: {calibrated}/100 ({cal_label})\n"
    );

    if !uncertainty_areas.is_empty() {
        block.push_str("불확실한 영역:\n");
        for area in uncertainty_areas.iter().take(5) {
            block.push_str(&format!("- ⚠ {}\n", area));
        }
        block.push_str("위 영역에서는 방어적으로 코딩하고 추가 검증을 수행하세요.\n");
    }

    block
}

// ── Phase R6: Cross-Agent Reasoning Debate ──────────────────────────────

/// Phase R6: 교차 에이전트 추론 토론 결과
pub(super) struct ReasoningDebateResult {
    pub consensus_approach: String,
    pub debate_summary: String,
    pub disagreement_areas: Vec<String>,
    pub final_confidence: u32,
    pub provider_used: String,
}

fn build_reasoning_debate_prompt(
    chief_reasoning: &str,
    lead_plan_context: &str,
    task: &WorkTask,
) -> String {
    let chief_trimmed: String = chief_reasoning.chars().take(4000).collect();
    let lead_trimmed: String = lead_plan_context.chars().take(3000).collect();

    format!(
        "두 관점을 비교하고 합의안을 도출하세요.\n\n\
        ## 작업 정보\n\
        제목: {title}\n\
        목표: {goal}\n\
        대상 파일: {target_files}\n\n\
        ## Chief의 추론 (전략적 관점)\n\
        {chief}\n\n\
        ## Lead의 실행 컨텍스트\n\
        {lead}\n\n\
        ## 토론 프레임워크\n\
        1. 관점 차이 식별: 두 관점에서 서로 다른 판단은?\n\
        2. 각 관점의 강점: 어떤 부분이 더 설득력 있는가?\n\
        3. 갈등 해소: 차이를 어떻게 통합할 수 있는가?\n\
        4. 합의 결론: 최종 접근법과 근거\n\
        5. 남은 불확실성: 합의했지만 확신 낮은 영역\n\n\
        ## 출력 형식 (마크다운)\n\
        ### 관점 차이\n\
        ### 합의 결론\n\
        ### 합의 신뢰도 (confidence: N/100)\n\
        ### 남은 불확실성\n",
        title = task.title,
        goal = task.goal.as_deref().unwrap_or(""),
        target_files = task.target_files.join(", "),
        chief = chief_trimmed,
        lead = lead_trimmed,
    )
}

fn parse_reasoning_debate_result(output: &str, provider_used: &str) -> ReasoningDebateResult {
    let lower = output.to_lowercase();
    let confidence = extract_confidence_score(&lower);

    let consensus =
        extract_section(output, "합의 결론").unwrap_or_else(|| "합의 도출 완료".to_string());

    let disagreements = extract_list_items(output, "관점 차이")
        .into_iter()
        .chain(extract_list_items(output, "남은 불확실성"))
        .take(5)
        .collect();

    ReasoningDebateResult {
        consensus_approach: consensus,
        debate_summary: output.to_string(),
        disagreement_areas: disagreements,
        final_confidence: confidence,
        provider_used: provider_used.to_string(),
    }
}

/// Phase R6: Multi-agent WORK 전 chief-lead 추론 토론
pub(super) async fn execute_reasoning_debate(
    chief_reasoning: &str,
    lead_plan_context: &str,
    task: &WorkTask,
    execution_settings: &RuntimeExecutionSettings,
) -> Option<ReasoningDebateResult> {
    if chief_reasoning.trim().is_empty() || lead_plan_context.trim().is_empty() {
        return None;
    }
    let prompt = build_reasoning_debate_prompt(chief_reasoning, lead_plan_context, task);
    let (output, provider_label) = execute_with_fallback(execution_settings, &prompt).await?;
    Some(parse_reasoning_debate_result(&output, &provider_label))
}

// ── Parsing Helpers ────────────────────────────────────────────────────────

fn extract_confidence_score(lower_text: &str) -> u32 {
    // "confidence: N/100" 또는 "confidence: N" 패턴
    for pattern in &["confidence:", "confidence :", "신뢰도:"] {
        if let Some(idx) = lower_text.find(pattern) {
            let after = &lower_text[idx + pattern.len()..];
            let num_str: String = after
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(n) = num_str.parse::<u32>() {
                return n.min(100);
            }
        }
    }
    50 // default
}

fn extract_section(text: &str, heading_keyword: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let keyword_lower = heading_keyword.to_lowercase();

    // "### 선택 결론" 형태의 섹션 헤딩을 찾는다
    let idx = lower.find(&keyword_lower)?;
    let after = &text[idx..];

    // 다음 ### 또는 ## 전까지 가져온다 (첫 줄 이후부터 검색)
    let skip = after.find('\n').map(|i| i + 1).unwrap_or(after.len());
    let end = after[skip..]
        .find("\n##")
        .map(|i| i + skip)
        .unwrap_or(after.len());
    let section = after[..end].trim();

    // 헤딩 라인을 제거하고 내용만 반환
    let content = section
        .lines()
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();

    if content.is_empty() {
        None
    } else {
        Some(content)
    }
}

fn extract_risk_items(text: &str) -> Vec<String> {
    extract_list_items(text, "실패 시나리오")
        .into_iter()
        .chain(extract_list_items(text, "리스크"))
        .take(5)
        .collect()
}

fn extract_list_items(text: &str, section_keyword: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let keyword_lower = section_keyword.to_lowercase();

    let idx = match lower.find(&keyword_lower) {
        Some(i) => i,
        None => return Vec::new(),
    };
    let after = &text[idx..];

    // 다음 섹션(##) 또는 끝까지 (첫 줄 이후부터 검색하여 자기 자신의 헤딩을 무시)
    let skip = after.find('\n').map(|i| i + 1).unwrap_or(after.len());
    let end = after[skip..]
        .find("\n##")
        .map(|i| i + skip)
        .unwrap_or(after.len());
    let section = &after[..end];

    section
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
                let item = trimmed[2..].trim().to_string();
                if !item.is_empty() {
                    return Some(item);
                }
            }
            // "1. " 형태
            if trimmed.len() > 2 && trimmed.chars().next().map_or(false, |c| c.is_ascii_digit()) {
                if let Some(dot_idx) = trimmed.find(". ") {
                    let item = trimmed[dot_idx + 2..].trim().to_string();
                    if !item.is_empty() {
                        return Some(item);
                    }
                }
            }
            None
        })
        .take(5)
        .collect()
}

fn extract_percentage(lower_text: &str, keyword: &str) -> Option<u32> {
    let idx = lower_text.find(keyword)?;
    let after = &lower_text[idx + keyword.len()..];
    // "달성률: 80%" 또는 "달성률 (80%)" 패턴
    let num_str: String = after
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    num_str.parse::<u32>().ok().map(|n| n.min(100))
}

fn extract_json_block(text: &str) -> Option<String> {
    // ```json ... ``` 블록 먼저 시도
    if let Some(start) = text.find("```json") {
        let after = &text[start + 7..];
        if let Some(end) = after.find("```") {
            let json_str = after[..end].trim();
            if !json_str.is_empty() {
                return Some(json_str.to_string());
            }
        }
    }

    // 첫 번째 { ... } 블록 추출
    let start = text.find('{')?;
    let mut depth = 0i32;
    let mut end = start;
    for (i, ch) in text[start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = start + i + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    if depth == 0 && end > start {
        Some(text[start..end].to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{
        fallback_reasoning_cli_provider_names, format_reasoning_cli_failure, preview_cli_stream,
    };

    #[test]
    fn reasoning_cli_failure_uses_stdout_when_stderr_empty() {
        let detail = format_reasoning_cli_failure("Not logged in · Please run /login", "");
        assert_eq!(detail, "stdout=Not logged in · Please run /login");
    }

    #[test]
    fn reasoning_cli_failure_includes_both_streams_when_available() {
        let detail = format_reasoning_cli_failure("stdout detail", "stderr detail");
        assert_eq!(detail, "stderr=stderr detail | stdout=stdout detail");
    }

    #[test]
    fn preview_cli_stream_truncates_long_output() {
        let source = "a".repeat(181);
        let preview = preview_cli_stream(&source, 180);
        assert_eq!(preview.len(), 183);
        assert!(preview.ends_with("..."));
    }

    #[test]
    fn fallback_reasoning_cli_provider_names_excludes_primary() {
        let names = fallback_reasoning_cli_provider_names("claude");
        assert_eq!(names, vec!["codex", "gemini"]);
    }
}
