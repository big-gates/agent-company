use std::{path::PathBuf, sync::Arc};

use chrono::Utc;
use tokio::{
    fs,
    sync::{RwLock, broadcast},
};

use super::{LogBuffers, WsPushEvent, experience_store::EpisodeRecord, runtime_environment};

use crate::application::errors::ApplicationError;

pub(super) struct ReflectionArgs {
    pub work_id: String,
    pub task_title: String,
    pub episode: EpisodeRecord,
    pub recent_episodes: Vec<EpisodeRecord>,
    pub workdir: PathBuf,
    pub company_dir: PathBuf,
    pub rag_engine_root: Option<PathBuf>,
    pub push_tx: broadcast::Sender<WsPushEvent>,
    pub workdir_string: String,
    pub logs: Arc<RwLock<LogBuffers>>,
    /// WORK 최종 실패 시 사용된 failure_kind (예: "ArtifactOnly")
    pub failure_kind: Option<String>,
    /// 총 재시도 횟수
    pub retry_count: u32,
    /// 마지막 검증 명령 출력 (500자 상한)
    pub verification_excerpt: Option<String>,
}

/// CYCLE_END 직후 백그라운드에서 호출되어 반성문을 생성·저장한다.
/// 실패 시 로그만 남기고 사이클 진행을 블로킹하지 않는다.
pub(super) async fn run_reflection_pass(args: ReflectionArgs) -> Option<(String, Vec<String>)> {
    let prompt = build_reflection_prompt(&args.episode, &args.recent_episodes, &args);
    let is_failure = !args.episode.outcome.is_success();
    let is_solo = args.episode.execution_mode.as_deref() == Some("solo");

    // Claude API → CLI → 템플릿 순으로 시도
    let reflection_content = 'reflect: {
        // 1) ANTHROPIC_API_KEY 직접 호출
        if let Ok(api_key) = std::env::var("ANTHROPIC_API_KEY")
            && !api_key.trim().is_empty()
        {
            match reflect_with_claude_api(&api_key, &prompt, &args.work_id, is_failure, is_solo)
                .await
            {
                Ok(content) => {
                    let msg = format!("[reflection] Claude API 완료: {}", args.work_id);
                    push_log(
                        &args.push_tx,
                        &args.workdir_string,
                        &args.logs,
                        "stdout",
                        &msg,
                    )
                    .await;
                    break 'reflect content;
                }
                Err(err) => {
                    let msg = format!("[reflection] Claude API 실패, CLI 시도: {}", err);
                    push_log(
                        &args.push_tx,
                        &args.workdir_string,
                        &args.logs,
                        "stderr",
                        &msg,
                    )
                    .await;
                }
            }
        }

        // 2) claude CLI
        match reflect_with_claude_cli(&prompt, &args.work_id).await {
            Ok(content) => {
                let msg = format!("[reflection] Claude CLI 완료: {}", args.work_id);
                push_log(
                    &args.push_tx,
                    &args.workdir_string,
                    &args.logs,
                    "stdout",
                    &msg,
                )
                .await;
                break 'reflect content;
            }
            Err(err) => {
                let msg = format!("[reflection] Claude CLI 실패, 템플릿 사용: {}", err);
                push_log(
                    &args.push_tx,
                    &args.workdir_string,
                    &args.logs,
                    "stderr",
                    &msg,
                )
                .await;
            }
        }

        // 3) 템플릿 폴백
        build_template_reflection(&args.episode, &args.work_id)
    };

    // learned-patterns/ 에 저장
    let patterns_dir = args
        .workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join("learned-patterns");

    if let Err(err) = fs::create_dir_all(&patterns_dir).await {
        let msg = format!("[reflection] learned-patterns 디렉토리 생성 실패: {}", err);
        push_log(
            &args.push_tx,
            &args.workdir_string,
            &args.logs,
            "stderr",
            &msg,
        )
        .await;
        return None;
    }

    let timestamp_slug = Utc::now().format("%Y%m%d-%H%M%S%3f").to_string();
    let file_name = format!("{}-{}-reflection.md", timestamp_slug, args.work_id);
    let reflection_path = patterns_dir.join(&file_name);

    if let Err(err) = fs::write(&reflection_path, &reflection_content).await {
        let msg = format!("[reflection] 저장 실패: {}", err);
        push_log(
            &args.push_tx,
            &args.workdir_string,
            &args.logs,
            "stderr",
            &msg,
        )
        .await;
        return None;
    }

    let saved_msg = format!(
        "[reflection] 완료: .agentCompany/knowledge-base/history/learned-patterns/{}",
        file_name
    );
    push_log(
        &args.push_tx,
        &args.workdir_string,
        &args.logs,
        "stdout",
        &saved_msg,
    )
    .await;

    let kb_patch_rel = format!(
        ".agentCompany/knowledge-base/history/learned-patterns/{}",
        file_name
    );

    // 반성문에서 bullet 형태로 인사이트 추출 (간단 파싱)
    let raw_insights = extract_insights_from_reflection(&reflection_content);
    // Phase 26: 품질 필터 적용 (너무 짧거나 모호하거나 중복인 항목 제거)
    let insights = filter_actionable_insights(raw_insights);

    Some((kb_patch_rel, insights))
}

// ──────────────────────────────────────────────────────────────────────────────
// 내부 헬퍼 함수들
// ──────────────────────────────────────────────────────────────────────────────

fn build_reflection_prompt(
    episode: &EpisodeRecord,
    recent: &[EpisodeRecord],
    args: &ReflectionArgs,
) -> String {
    let file_accuracy_str = episode
        .file_accuracy
        .map(|f| format!("{:.1}%", f * 100.0))
        .unwrap_or_else(|| "측정 없음".to_string());
    let execution_mode_str = episode.execution_mode.as_deref().unwrap_or("full");
    let brevity_hint = if execution_mode_str == "solo" {
        "\n(Solo 모드 — 간략하게 분석하세요. 1~2문장 요약 + 핵심 교훈 1~2개면 충분합니다.)\n"
    } else {
        ""
    };

    let recent_summary = if recent.is_empty() {
        "이전 에피소드 없음".to_string()
    } else {
        recent
            .iter()
            .enumerate()
            .map(|(i, ep)| {
                let acc = ep
                    .file_accuracy
                    .map(|f| format!("{:.1}%", f * 100.0))
                    .unwrap_or_else(|| "없음".to_string());
                format!(
                    "{}. [{}] {} — 결과: {} | 파일 정확도: {} | 교훈 수: {}",
                    i + 1,
                    ep.work_id,
                    ep.task_title,
                    ep.outcome,
                    acc,
                    ep.insights.len(),
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    // 실패 상세 섹션 (있을 때만)
    let failure_section = if !episode.outcome.is_success() {
        let kind = args.failure_kind.as_deref().unwrap_or("Unknown");
        let retries = args.retry_count;
        let verif = args
            .verification_excerpt
            .as_deref()
            .map(|v| format!("\n- 마지막 검증 출력:\n```\n{}\n```", v))
            .unwrap_or_default();
        format!(
            "\n## 실패 상세\n- failure_kind: {}\n- 재시도 횟수: {}{}\n",
            kind, retries, verif
        )
    } else {
        String::new()
    };

    let is_failure = !episode.outcome.is_success();
    let improvement_count = if is_failure { "3~5" } else { "3" };

    let root_cause_section = if is_failure {
        "\n## 근본 원인 분석 (5 Whys)\n\
         실패의 표면적 원인에서 시작해 \"왜?\"를 최대 5번 반복하여 근본 원인을 추적하세요.\n\
         예) Why 1: execution-plan.md 누락 → Why 2: 파일 탐색을 생략 → Why 3: 프롬프트 지시를 무시 → ...\n\n\
         ## 반사실적 추론\n\
         만약 다른 접근법(예: 먼저 핵심 파일을 읽었다면 / 더 단순한 구현을 선택했다면)을 취했다면 결과가 달라졌을까요?\n\
         구체적으로 서술하세요.\n"
    } else {
        "\n## 성공 요인 분석\n\
         이번 사이클에서 특히 효과적이었던 접근 방식을 구체적으로 기술하세요.\n"
    };

    format!(
        "당신은 AI 에이전트 시스템의 학습 분석 전문가입니다.\n\
         방금 완료된 사이클을 심층 분석하고, 다음 사이클을 위한 구체적이고 실행 가능한 교훈을 작성하세요.\n\
         표면적 증상이 아닌 근본 원인까지 파고드는 것이 핵심입니다.\n\n\
         ## 이번 사이클\n\
         - 작업: {} ({})\n\
         - 실행 모드: {}\n\
         - 결과: {} | 파일 정확도: {}{}\
         {}\n\
         ## 최근 {}개 사이클 요약\n\
         {}\n\n\
         ---\n\
         다음 마크다운 형식으로 한국어로 작성하세요:\n\n\
         ## 이번 사이클 분석\n\
         (성공/실패 원인, 2~4문장. 실패인 경우 failure_kind와 직접적 연관 원인을 반드시 언급)\n\n\
         ## 패턴 발견\n\
         (최근 사이클과 공통 패턴이 있다면. 없으면 \"반복 패턴 없음\")\n\
         {}\
         ## 다음 사이클 개선 제안\n\
         {}개 항목, 각 [구체적 액션]: 형식으로 작성 (\"더 잘하라\" 같은 모호한 표현 금지)\n\
         1. [구체적 액션]: ...\n\
         2. [구체적 액션]: ...\n\
         3. [구체적 액션]: ...",
        episode.task_title,
        episode.work_id,
        execution_mode_str,
        episode.outcome,
        file_accuracy_str,
        brevity_hint,
        failure_section,
        recent.len(),
        recent_summary,
        root_cause_section,
        improvement_count,
    )
}

async fn reflect_with_claude_api(
    api_key: &str,
    prompt: &str,
    work_id: &str,
    is_failure: bool,
    is_solo: bool,
) -> Result<String, String> {
    let client = reqwest::Client::new();
    // Solo 모드는 간략 분석, 실패 에피소드는 extended thinking + 더 많은 분석 토큰 할당
    let max_tokens = if is_solo {
        2000u64
    } else if is_failure {
        6000u64
    } else {
        4000u64
    };
    let thinking_budget = if is_solo {
        800u64
    } else if is_failure {
        3000u64
    } else {
        1500u64
    };
    // claude-sonnet-4-6: extended thinking 지원 + 높은 추론 품질
    let body = serde_json::json!({
        "model": "claude-sonnet-4-6",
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

    // extended thinking 사용 시 content 배열에 thinking 블록과 text 블록이 함께 반환된다.
    // type="text" 인 첫 번째 블록의 text 필드를 추출한다.
    let text = json["content"]
        .as_array()
        .and_then(|blocks| {
            blocks
                .iter()
                .find(|block| block["type"].as_str() == Some("text"))
                .and_then(|block| block["text"].as_str())
        })
        .ok_or_else(|| "응답에 text 블록 없음".to_string())?
        .to_string();

    Ok(wrap_with_frontmatter(work_id, text))
}

async fn reflect_with_claude_cli(prompt: &str, work_id: &str) -> Result<String, String> {
    let claude_bin = runtime_environment::find_binary_in_path("claude")
        .or_else(|| {
            let candidates = [
                PathBuf::from("/Users")
                    .join(std::env::var("USER").unwrap_or_default())
                    .join(".local/bin/claude"),
                PathBuf::from("/usr/local/bin/claude"),
                PathBuf::from("/opt/homebrew/bin/claude"),
            ];
            candidates
                .into_iter()
                .find(|p| runtime_environment::is_executable_file(p))
        })
        .ok_or_else(|| "claude CLI를 찾을 수 없습니다.".to_string())?;

    let output = tokio::process::Command::new(&claude_bin)
        .args(["-p", "--dangerously-skip-permissions", prompt])
        .output()
        .await
        .map_err(|e| format!("claude CLI 실행 실패: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "claude CLI 종료코드 {:?}: {}",
            output.status.code(),
            stderr.chars().take(200).collect::<String>()
        ));
    }

    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return Err("claude CLI 출력이 비어있습니다.".to_string());
    }

    Ok(wrap_with_frontmatter(work_id, raw))
}

fn build_template_reflection(episode: &EpisodeRecord, work_id: &str) -> String {
    let file_accuracy_str = episode
        .file_accuracy
        .map(|f| format!("{:.1}%", f * 100.0))
        .unwrap_or_else(|| "측정 없음".to_string());

    let body = format!(
        "## 이번 사이클 분석\n\
         사이클 `{}` ({})이 {} 결과로 완료되었습니다. \
         파일 정확도: {}.\n\n\
         ## 패턴 발견\n\
         반복 패턴 없음\n\n\
         ## 다음 사이클 개선 제안\n\
         1. [계획 품질]: execution-plan.md 에 명확한 작업 범위와 파일 목록을 포함하세요.\n\
         2. [검증 강화]: verification_commands를 사전에 정의하여 작업 완료 기준을 명확히 하세요.\n\
         3. [점진적 개선]: 각 사이클에서 한 가지 핵심 개선점에 집중하세요.",
        episode.task_title, work_id, episode.outcome, file_accuracy_str
    );

    wrap_with_frontmatter(work_id, body)
}

fn wrap_with_frontmatter(work_id: &str, body: String) -> String {
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    format!(
        "---\ndate: \"{date}\"\nwork_id: \"{work_id}\"\ntags:\n  - learned-pattern\n  - reflection\n---\n\n{body}\n"
    )
}

/// 반성문에서 "개선 제안" 섹션의 항목들을 간단히 추출한다.
fn extract_insights_from_reflection(content: &str) -> Vec<String> {
    let mut insights = Vec::new();
    let mut in_section = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.contains("개선 제안") {
            in_section = true;
            continue;
        }
        if in_section {
            // 다음 ## 섹션이 나오면 종료
            if trimmed.starts_with("##") {
                break;
            }
            // 번호 목록 항목 수집
            if trimmed.starts_with(|c: char| c.is_ascii_digit())
                && trimmed.contains('.')
                && trimmed.len() > 4
            {
                let insight = trimmed
                    .trim_start_matches(|c: char| c.is_ascii_digit())
                    .trim_start_matches('.')
                    .trim()
                    .to_string();
                if !insight.is_empty() {
                    insights.push(insight);
                }
            }
        }
    }
    insights
}

// ──────────────────────────────────────────────────────────────────────────────
// Phase 26: Insight Quality Filter
// ──────────────────────────────────────────────────────────────────────────────

/// 추출된 인사이트 목록에서 품질이 낮은 항목을 제거한다.
///
/// 제거 기준:
/// 1. 5 단어 미만 — 너무 짧아 구체성이 없음
/// 2. 250자 초과 — 단락 수준의 텍스트는 insight가 아님
/// 3. 모호 오프너 패턴 + 액션 레이블(`:`) 없음 — "더 잘하세요" 류 제거
/// 4. 정규화(소문자+공백 합치기) 후 앞 60자 중복
fn filter_actionable_insights(insights: Vec<String>) -> Vec<String> {
    /// 이 패턴으로 시작하면서 `:` 가 없으면 모호 표현으로 판단
    const VAGUE_STARTERS: &[&str] = &[
        "더 잘",
        "더 신중",
        "더 주의",
        "항상 주의",
        "주의하세요",
        "잘 확인",
        "잘 작성",
        "잘 이해",
        "더 꼼꼼",
    ];

    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut result = Vec::new();

    for raw in insights {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }

        // 1. 최소 5 단어
        if trimmed.split_whitespace().count() < 5 {
            continue;
        }

        // 2. 최대 250자
        if trimmed.chars().count() > 250 {
            continue;
        }

        // 3. 모호 오프너 패턴 — 액션 레이블(:) 없을 때만 적용
        let lower = trimmed.to_lowercase();
        let has_label = trimmed.contains(':');
        if !has_label && VAGUE_STARTERS.iter().any(|p| lower.starts_with(p)) {
            continue;
        }

        // 4. 정규화 후 앞 60자 기준 중복 제거
        let norm: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
        let key: String = norm.chars().take(60).collect();
        if !seen.insert(key) {
            continue;
        }

        result.push(trimmed);
    }
    result
}

// ──────────────────────────────────────────────────────────────────────────────
// 로깅 유틸
// ──────────────────────────────────────────────────────────────────────────────

async fn push_log(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir_string: &str,
    logs: &Arc<RwLock<LogBuffers>>,
    stream: &str,
    message: &str,
) {
    super::push_log_message(push_tx, workdir_string, stream, message);
    if stream == "stderr" {
        super::push_stderr(logs, message.to_string()).await;
    } else {
        super::push_stdout(logs, message.to_string()).await;
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// Phase 9: Reflection Consolidation
// ──────────────────────────────────────────────────────────────────────────────

/// 최근 에피소드들의 insights를 consolidated-insights.md로 통합한다 (LLM 불필요).
/// 빈도순 상위 인사이트를 단일 마크다운으로 합쳐 RAG 인덱싱 효율을 높인다.
pub(super) async fn consolidate_insights(
    workdir: PathBuf,
    push_tx: broadcast::Sender<WsPushEvent>,
    workdir_string: String,
    logs: Arc<RwLock<LogBuffers>>,
) {
    let episodes = super::experience_store::load_recent_episodes(&workdir, 50).await;
    if episodes.is_empty() {
        return;
    }

    // 출현 빈도 집계
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for ep in &episodes {
        for insight in &ep.insights {
            let key = insight.trim().to_string();
            if !key.is_empty() {
                *counts.entry(key).or_insert(0) += 1;
            }
        }
    }

    if counts.is_empty() {
        return;
    }

    // 빈도 역순 정렬
    let mut sorted: Vec<(String, usize)> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let ym = now.format("%Y%m").to_string();

    let insight_lines: String = sorted
        .iter()
        .take(20)
        .enumerate()
        .map(|(i, (insight, count))| format!("{}. ({count}회) {insight}", i + 1))
        .collect::<Vec<_>>()
        .join("\n");

    let content = format!(
        "---\ndate: \"{date}\"\ntags:\n  - consolidated-insights\n  - learned-pattern\n---\n\n\
         # 통합 인사이트 ({date})\n\n\
         최근 {}개 에피소드에서 추출한 빈도 기반 상위 교훈입니다.\n\n\
         ## 상위 교훈 (빈도순)\n\n\
         {insight_lines}\n",
        episodes.len()
    );

    let patterns_dir = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join("learned-patterns");

    if fs::create_dir_all(&patterns_dir).await.is_err() {
        return;
    }

    let file_name = format!("consolidated-{ym}-insights.md");
    let path = patterns_dir.join(&file_name);

    if let Err(err) = fs::write(&path, &content).await {
        let msg = format!("[consolidation] 저장 실패: {}", err);
        push_log(&push_tx, &workdir_string, &logs, "stderr", &msg).await;
        return;
    }

    let msg = format!(
        "[consolidation] 통합 인사이트 저장 완료: learned-patterns/{}",
        file_name
    );
    push_log(&push_tx, &workdir_string, &logs, "stdout", &msg).await;
}

// ──────────────────────────────────────────────────────────────────────────────
// ApplicationError 변환 (reflection 실패는 치명적이지 않으므로 사용하지 않지만 컴파일용)
// ──────────────────────────────────────────────────────────────────────────────

#[allow(dead_code)]
fn _assert_error_conversions() {
    fn _check<T: Into<ApplicationError>>() {}
}
