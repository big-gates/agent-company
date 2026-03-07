use std::path::{Path, PathBuf};

use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::fs;

use crate::application::{errors::ApplicationError, ports::outbound::RuntimePaths};

use super::reporting;

const EXPERIENCE_STORE_DIR: &str = "experience-store";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum EpisodeOutcome {
    Success,
    Failed { reason: String },
}

impl EpisodeOutcome {
    pub(super) fn is_success(&self) -> bool {
        matches!(self, EpisodeOutcome::Success)
    }
}

impl std::fmt::Display for EpisodeOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EpisodeOutcome::Success => write!(f, "Success"),
            EpisodeOutcome::Failed { reason } => {
                // tagged_failure 형식 "failureKind=XYZ" 에서 kind 추출
                let kind = reason
                    .split_whitespace()
                    .find(|tok| tok.starts_with("failureKind="))
                    .and_then(|tok| tok.strip_prefix("failureKind="))
                    .unwrap_or("Unknown");
                write!(f, "Failed({kind})")
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct EpisodeRecord {
    pub work_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directive_id: Option<String>,
    pub task_title: String,
    pub assignee: String,
    pub outcome: EpisodeOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_accuracy: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_passed: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub insights: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kb_patches: Vec<String>,
    /// Phase 21: 이 사이클에서 변경된 파일 목록 (git diff HEAD~1 --name-only)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_files: Vec<String>,
    /// Phase 3: 실행 모드 (solo/standard/full)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_mode: Option<String>,
    /// Phase R5: PLAN 단계 confidence_score (0-100)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_confidence: Option<u32>,
    /// Phase R5: 결과 기반 사후 confidence (0-100)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_confidence: Option<u32>,
    /// Phase R5: 불확실했던 영역 목록
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncertainty_areas: Vec<String>,
    pub created_at: String,
}

fn experience_store_dir(workdir: &Path) -> PathBuf {
    workdir.join(".agentCompany").join(EXPERIENCE_STORE_DIR)
}

fn episode_file_name(work_id: &str) -> String {
    let timestamp = Utc::now().format("%Y%m%d-%H%M%S%3f").to_string();
    format!("{}-{}.json", timestamp, work_id)
}

/// EpisodeRecord를 experience-store/ 에 저장한다.
pub(super) async fn save_episode(
    workdir: &Path,
    episode: &EpisodeRecord,
) -> Result<(), ApplicationError> {
    let store_dir = experience_store_dir(workdir);
    fs::create_dir_all(&store_dir).await?;

    let file_name = episode_file_name(&episode.work_id);
    let path = store_dir.join(&file_name);

    let encoded = serde_json::to_string_pretty(episode)?;
    fs::write(&path, format!("{encoded}\n")).await?;

    tracing::info!(
        "[experience-store] 저장 완료: .agentCompany/{}/{}",
        EXPERIENCE_STORE_DIR,
        file_name
    );
    Ok(())
}

/// 최근 N개 에피소드를 파일명(시간) 역순으로 로드한다.
pub(super) async fn load_recent_episodes(workdir: &Path, limit: usize) -> Vec<EpisodeRecord> {
    let store_dir = experience_store_dir(workdir);
    let Ok(mut entries) = fs::read_dir(&store_dir).await else {
        return Vec::new();
    };

    let mut files: Vec<String> = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".json") {
            files.push(name);
        }
    }

    // 파일명은 YYYYMMDD-HHMMSSmmm-workId.json 형식이므로 역순 정렬 = 최신 순
    files.sort_unstable_by(|a, b| b.cmp(a));
    files.truncate(limit);

    let mut records = Vec::with_capacity(files.len());
    for file_name in &files {
        let path = store_dir.join(file_name);
        let Ok(raw) = fs::read_to_string(&path).await else {
            continue;
        };
        if let Ok(record) = serde_json::from_str::<EpisodeRecord>(&raw) {
            records.push(record);
        }
    }
    records
}

/// 반성 엔진이 생성한 insights와 kb_patches를 기존 에피소드 JSON에 업데이트한다.
pub(super) async fn update_episode_insights(
    workdir: &Path,
    work_id: &str,
    insights: Vec<String>,
    kb_patches: Vec<String>,
) -> Result<(), ApplicationError> {
    let store_dir = experience_store_dir(workdir);
    let Ok(mut entries) = fs::read_dir(&store_dir).await else {
        return Ok(());
    };

    // work_id를 포함하는 파일 탐색
    let mut target: Option<PathBuf> = None;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".json") && name.contains(work_id) {
            target = Some(store_dir.join(&name));
            break;
        }
    }

    let Some(path) = target else {
        return Ok(());
    };

    let raw = fs::read_to_string(&path).await?;
    let mut record: EpisodeRecord = serde_json::from_str(&raw)
        .map_err(|e| ApplicationError::Runtime(format!("에피소드 파일 파싱 실패: {e}")))?;

    record.insights = insights;
    record.kb_patches = kb_patches;

    let encoded = serde_json::to_string_pretty(&record)?;
    fs::write(&path, format!("{encoded}\n")).await?;
    Ok(())
}

/// directive_id 기반으로 연결된 에피소드를 최신순 N개 반환한다 (Phase 6).
pub(super) async fn load_episodes_by_directive(
    workdir: &Path,
    directive_id: &str,
    limit: usize,
) -> Vec<EpisodeRecord> {
    let all = load_recent_episodes(workdir, 200).await;
    all.into_iter()
        .filter(|ep| ep.directive_id.as_deref() == Some(directive_id))
        .take(limit)
        .collect()
}

/// directive_id 기반으로 실패한 에피소드만 최신순 N개 반환한다 (Phase 8).
pub(super) async fn load_failed_episodes_by_directive(
    workdir: &Path,
    directive_id: &str,
    limit: usize,
) -> Vec<EpisodeRecord> {
    let all = load_recent_episodes(workdir, 200).await;
    all.into_iter()
        .filter(|ep| ep.directive_id.as_deref() == Some(directive_id) && !ep.outcome.is_success())
        .take(limit)
        .collect()
}

/// 저장된 에피소드 총 수를 반환한다 (Phase 9 consolidation 트리거용).
pub(super) async fn count_episodes(workdir: &Path) -> usize {
    let store_dir = experience_store_dir(workdir);
    let Ok(mut entries) = fs::read_dir(&store_dir).await else {
        return 0;
    };
    let mut count = 0usize;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".json") {
            count += 1;
        }
    }
    count
}

/// 최근 N개 에피소드에서 연속 실패 횟수를 계산한다 (Phase 10).
/// 최신 에피소드부터 순서대로 보면서 Failed가 아닌 것이 나오면 중단.
pub(super) async fn count_consecutive_failures(workdir: &Path) -> usize {
    let episodes = load_recent_episodes(workdir, 20).await;
    episodes
        .iter()
        .take_while(|ep| !ep.outcome.is_success())
        .count()
}

/// 전체 에피소드의 성공률을 계산한다 (Phase 13).
pub(super) fn compute_overall_success_rate(episodes: &[EpisodeRecord]) -> f64 {
    if episodes.is_empty() {
        return 0.0;
    }
    let success_count = episodes.iter().filter(|ep| ep.outcome.is_success()).count();
    success_count as f64 / episodes.len() as f64
}

/// 최근 N일 이내 에피소드의 성공률을 계산한다 (Phase 13).
/// created_at이 RFC3339 포맷이어야 한다. 파싱 실패한 에피소드는 제외한다.
pub(super) fn compute_rolling_success_rate(episodes: &[EpisodeRecord], days: i64) -> Option<f64> {
    let cutoff = Utc::now() - Duration::days(days);
    let recent: Vec<&EpisodeRecord> = episodes
        .iter()
        .filter(|ep| {
            chrono::DateTime::parse_from_rfc3339(&ep.created_at)
                .map(|dt| dt.with_timezone(&Utc) >= cutoff)
                .unwrap_or(false)
        })
        .collect();
    if recent.is_empty() {
        return None;
    }
    let success_count = recent.iter().filter(|ep| ep.outcome.is_success()).count();
    Some(success_count as f64 / recent.len() as f64)
}

/// 전체 실패 에피소드 수를 반환한다 (Phase 13).
pub(super) fn compute_total_failures(episodes: &[EpisodeRecord]) -> usize {
    episodes
        .iter()
        .filter(|ep| !ep.outcome.is_success())
        .count()
}

/// failure_kind 출현 빈도 기준 최다 실패 종류를 반환한다 (Phase 10).
pub(super) fn most_frequent_failure_kind(episodes: &[EpisodeRecord]) -> Option<String> {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for ep in episodes {
        if let EpisodeOutcome::Failed { reason } = &ep.outcome {
            let kind = reason
                .split_whitespace()
                .find(|tok| tok.starts_with("failureKind="))
                .and_then(|tok| tok.strip_prefix("failureKind="))
                .unwrap_or("Unknown")
                .to_string();
            *counts.entry(kind).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .map(|(kind, _)| kind)
}

/// failure_kind 목록을 REVIEW 체크리스트 항목 문자열로 변환한다 (Phase 11).
/// 중복 제거 후 최대 5개, 알 수 없는 kind는 범용 항목으로 치환한다.
pub(super) fn failure_kinds_to_review_checklist(kinds: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::new();
    for kind in kinds {
        if seen.contains(kind.as_str()) {
            continue;
        }
        seen.insert(kind.as_str());
        let item = match kind.as_str() {
            "ArtifactOnly" => "소스 파일이 실제로 변경되었는지 확인 (플랜 파일만 생성 금지)",
            "CliNonZeroExit" => "빌드/테스트/린트 명령이 모두 정상 종료(exit 0)되는지 확인",
            "PlanArtifactMissing" => {
                "execution-plan.md의 계획이 소스 코드에 실제 반영되었는지 확인"
            }
            "BranchChanged" => "의도치 않은 브랜치 전환이 없는지 git status 확인",
            "ForbiddenTemplate" => "금지 템플릿 코드(TODO/FIXME 블록 등)가 남아있지 않은지 확인",
            "RagContextMissing" => "RAG 컨텍스트 없이 진행된 경우 KB 문서와 일관성 있는지 확인",
            _ => "작업 완성도 및 DoD 충족 여부를 재검토",
        };
        items.push(item.to_string());
        if items.len() >= 5 {
            break;
        }
    }
    items
}

/// directive_id 기반 실패 에피소드에서 failure_kind 목록(중복 포함)을 추출한다 (Phase 11).
pub(super) fn extract_failure_kinds(episodes: &[EpisodeRecord]) -> Vec<String> {
    episodes
        .iter()
        .filter_map(|ep| {
            if let EpisodeOutcome::Failed { reason } = &ep.outcome {
                Some(
                    reason
                        .split_whitespace()
                        .find(|tok| tok.starts_with("failureKind="))
                        .and_then(|tok| tok.strip_prefix("failureKind="))
                        .unwrap_or("Unknown")
                        .to_string(),
                )
            } else {
                None
            }
        })
        .collect()
}

/// directive 과거 실패 횟수에 따라 PLAN max_attempts를 계산한다 (Phase 12).
/// - 0회 실패 → base (2)
/// - 1~2회 실패 → base + 1 (3)
/// - 3회 이상 실패 → base + 2 (4)
pub(super) fn compute_adaptive_plan_attempts(past_failure_count: usize, base: u32) -> u32 {
    match past_failure_count {
        0 => base,
        1..=2 => base + 1,
        _ => base + 2,
    }
}

/// 에이전트별 경험 통계 (Phase 7).
#[derive(Debug, Clone)]
pub(super) struct AgentExperienceSummary {
    pub agent_id: String,
    pub episode_count: usize,
    pub avg_file_accuracy: f64,
    pub success_rate: f64,
    /// clamp(-15, +15) — member scoring 보너스로 직접 사용
    pub experience_score: i32,
}

/// 에이전트 목록에 대해 최근 lookback개 에피소드에서 통계를 계산한다.
pub(super) async fn summarize_agent_experience(
    workdir: &Path,
    agent_ids: &[String],
    lookback: usize,
) -> std::collections::HashMap<String, AgentExperienceSummary> {
    let episodes = load_recent_episodes(workdir, lookback).await;
    let mut map: std::collections::HashMap<String, AgentExperienceSummary> =
        std::collections::HashMap::new();

    for ep in &episodes {
        if !agent_ids.contains(&ep.assignee) {
            continue;
        }
        let entry = map
            .entry(ep.assignee.clone())
            .or_insert(AgentExperienceSummary {
                agent_id: ep.assignee.clone(),
                episode_count: 0,
                avg_file_accuracy: 0.0,
                success_rate: 0.0,
                experience_score: 0,
            });
        entry.episode_count += 1;
        if let Some(acc) = ep.file_accuracy {
            // 누적 평균 갱신 (Welford 방식)
            let n = entry.episode_count as f64;
            entry.avg_file_accuracy += (acc - entry.avg_file_accuracy) / n;
        }
        if ep.outcome.is_success() {
            // 성공률 갱신 (누적)
            let n = entry.episode_count as f64;
            entry.success_rate += (1.0 - entry.success_rate) / n;
        } else {
            let n = entry.episode_count as f64;
            entry.success_rate += (0.0 - entry.success_rate) / n;
        }
    }

    // 에피소드가 3개 미만인 에이전트는 보너스 미적용 (데이터 부족)
    for summary in map.values_mut() {
        if summary.episode_count < 3 {
            summary.experience_score = 0;
            continue;
        }
        // score = avg_accuracy*10 + success_rate*5 - failed_rate*5  → clamp(-15, +15)
        let failed_rate = 1.0 - summary.success_rate;
        let raw = summary.avg_file_accuracy * 10.0 + summary.success_rate * 5.0 - failed_rate * 5.0;
        summary.experience_score = (raw.round() as i32).clamp(-15, 15);
    }

    map
}

// ── Phase 15: Cross-Directive Pattern Mining ──────────────────────────────────

/// 현재 task_title과 유사한 다른 directive 에피소드에서 insights를 추출한다.
/// Jaccard 유사도 0.2 이상인 에피소드를 최대 `max_results`개 반환한다.
pub(super) async fn find_similar_directive_episodes(
    workdir: &Path,
    task_title: &str,
    current_directive_id: Option<&str>,
    max_results: usize,
) -> Vec<EpisodeRecord> {
    let all = load_recent_episodes(workdir, 100).await;
    let query_tokens = tokenize(task_title);
    if query_tokens.is_empty() {
        return vec![];
    }

    let mut scored: Vec<(f64, EpisodeRecord)> = all
        .into_iter()
        .filter(|ep| {
            // 같은 directive는 제외 (이미 directive_history로 주입됨)
            if let (Some(cur), Some(ep_dir)) = (current_directive_id, ep.directive_id.as_deref()) {
                if cur == ep_dir {
                    return false;
                }
            }
            // insights가 없으면 제외
            !ep.insights.is_empty()
        })
        .map(|ep| {
            let ep_tokens = tokenize(&ep.task_title);
            let score = jaccard_similarity(&query_tokens, &ep_tokens);
            (score, ep)
        })
        .filter(|(score, _)| *score >= 0.2)
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(max_results);
    scored.into_iter().map(|(_, ep)| ep).collect()
}

/// 문자열을 소문자 토큰 집합으로 분리한다 (알파벳·한글 단어 단위).
fn tokenize(text: &str) -> std::collections::HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|tok| tok.len() >= 2)
        .map(|tok| tok.to_lowercase())
        .collect()
}

/// Jaccard 유사도: |A ∩ B| / |A ∪ B|
fn jaccard_similarity(
    a: &std::collections::HashSet<String>,
    b: &std::collections::HashSet<String>,
) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let intersection = a.intersection(b).count();
    let union = a.union(b).count();
    if union == 0 {
        return 0.0;
    }
    intersection as f64 / union as f64
}

// ── Phase 22: Insight Dedup + Ranking ───────────────────────────────────────

/// 에피소드 목록에서 가중치(최신성) 기반으로 인사이트를 랭킹 후 상위 `top_n`개 반환한다.
///
/// 시간 가중치:
/// - ≤ 7일: 1.0
/// - 8–30일: 0.7
/// - > 30일: 0.3
pub(super) fn ranked_insights_with_decay(episodes: &[EpisodeRecord], top_n: usize) -> Vec<String> {
    let now = Utc::now();
    let mut scores: std::collections::HashMap<String, f64> = std::collections::HashMap::new();

    for ep in episodes {
        let days_old = chrono::DateTime::parse_from_rfc3339(&ep.created_at)
            .map(|dt| (now - dt.with_timezone(&Utc)).num_days().max(0) as f64)
            .unwrap_or(30.0);
        let weight = if days_old <= 7.0 {
            1.0
        } else if days_old <= 30.0 {
            0.7
        } else {
            0.3
        };

        for insight in &ep.insights {
            let key = insight.trim().to_string();
            if key.is_empty() {
                continue;
            }
            *scores.entry(key).or_default() += weight;
        }
    }

    let mut ranked: Vec<(String, f64)> = scores.into_iter().collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    ranked.into_iter().take(top_n).map(|(k, _)| k).collect()
}

// ── Phase 18: Directive Complexity Estimator ─────────────────────────────────

pub(super) struct DirectiveComplexityEstimate {
    /// 예상 재시도 사이클 수 (1 = 한 번에 성공, 2+ = 실패 후 재시도 가능)
    pub estimated_cycles: u32,
    /// 유사 에피소드 수
    pub similar_episodes_count: usize,
    /// 유사 에피소드의 실패율 (0.0~1.0)
    pub similar_failure_rate: f64,
}

/// 과거 유사 에피소드 기반으로 directive 복잡도를 추정한다.
pub(super) async fn estimate_directive_complexity(
    workdir: &Path,
    instruction: &str,
) -> DirectiveComplexityEstimate {
    let all = load_recent_episodes(workdir, 100).await;
    let query_tokens = tokenize(instruction);
    if query_tokens.is_empty() || all.is_empty() {
        return DirectiveComplexityEstimate {
            estimated_cycles: 1,
            similar_episodes_count: 0,
            similar_failure_rate: 0.0,
        };
    }

    let similar: Vec<&EpisodeRecord> = all
        .iter()
        .filter(|ep| {
            let ep_tokens = tokenize(&ep.task_title);
            jaccard_similarity(&query_tokens, &ep_tokens) >= 0.15
        })
        .collect();

    let count = similar.len();
    if count == 0 {
        return DirectiveComplexityEstimate {
            estimated_cycles: 1,
            similar_episodes_count: 0,
            similar_failure_rate: 0.0,
        };
    }

    let failures = similar
        .iter()
        .filter(|ep| matches!(&ep.outcome, EpisodeOutcome::Failed { .. }))
        .count();
    let failure_rate = failures as f64 / count as f64;
    // 예상 사이클: failure_rate가 높을수록 재시도 많아짐 (최대 4)
    let estimated_cycles = (1.0 + failure_rate * 3.0).round() as u32;

    DirectiveComplexityEstimate {
        estimated_cycles,
        similar_episodes_count: count,
        similar_failure_rate: failure_rate,
    }
}

// ── Phase 14: Learned Verifications ──────────────────────────────────────────

const LEARNED_VERIFICATIONS_FILE: &str = "learned-verifications.json";

/// 성공한 사이클에서 사용된 검증 명령어를 누적 저장한다 (최대 10개, 중복 제거).
pub(super) async fn save_learned_verifications(workdir: &Path, new_commands: &[String]) {
    if new_commands.is_empty() {
        return;
    }
    let store_dir = workdir.join(".agentCompany").join(EXPERIENCE_STORE_DIR);
    let _ = fs::create_dir_all(&store_dir).await;
    let file_path = store_dir.join(LEARNED_VERIFICATIONS_FILE);

    // 기존 목록 로드
    let mut existing: Vec<String> = if let Ok(raw) = fs::read_to_string(&file_path).await {
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        vec![]
    };

    // 새 명령어 추가 (중복 제거, 최대 10개)
    for cmd in new_commands {
        let trimmed = cmd.trim().to_string();
        if !trimmed.is_empty() && !existing.contains(&trimmed) {
            existing.push(trimmed);
        }
    }
    existing.truncate(10);

    if let Ok(json) = serde_json::to_string_pretty(&existing) {
        let _ = fs::write(&file_path, json).await;
    }
}

/// 이전에 학습된 검증 명령어 목록을 반환한다.
pub(super) async fn load_learned_verifications(workdir: &Path) -> Vec<String> {
    let file_path = workdir
        .join(".agentCompany")
        .join(EXPERIENCE_STORE_DIR)
        .join(LEARNED_VERIFICATIONS_FILE);
    let Ok(raw) = fs::read_to_string(&file_path).await else {
        return vec![];
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

// ── Phase 16: Experience Health Score ────────────────────────────────────────

/// 경험 건강 점수를 0-100 범위로 계산한다.
///
/// 구성 요소 (각 25점 만점):
/// - 성공률 (successRateAll × 25)
/// - 파일 정확도 (avgFileAccuracy × 25, 없으면 12.5)
/// - 연속 실패 패널티 (연속 실패 0→25, 5+→0)
/// - 에피소드 다양성 (에피소드 수 10+이면 25, 선형 보간)
pub(super) fn compute_health_score(
    total_episodes: usize,
    avg_file_accuracy: Option<f64>,
    success_rate_all: f64,
    consecutive_failures: usize,
) -> u32 {
    // 성공률 컴포넌트 (0–25)
    let success_component = (success_rate_all * 25.0).clamp(0.0, 25.0);

    // 파일 정확도 컴포넌트 (0–25, 없으면 중간값 12.5)
    let accuracy_component = avg_file_accuracy
        .map(|acc| (acc * 25.0).clamp(0.0, 25.0))
        .unwrap_or(12.5);

    // 연속 실패 패널티 (0개→25, 5개+→0)
    let failure_penalty_component = if consecutive_failures == 0 {
        25.0
    } else {
        let penalty_ratio = (consecutive_failures as f64 / 5.0).clamp(0.0, 1.0);
        25.0 * (1.0 - penalty_ratio)
    };

    // 에피소드 다양성 컴포넌트 (0–25, 10개 이상이면 만점)
    let diversity_component = if total_episodes >= 10 {
        25.0
    } else {
        (total_episodes as f64 / 10.0) * 25.0
    };

    let raw =
        success_component + accuracy_component + failure_penalty_component + diversity_component;
    raw.round().clamp(0.0, 100.0) as u32
}

// ── metrics.ndjson helper ─────────────────────────────────────────────────────

/// metrics.ndjson에서 해당 work_id의 최신 work.file_accuracy 값을 읽는다.
pub(super) async fn read_last_file_accuracy(paths: &RuntimePaths, work_id: &str) -> Option<f64> {
    let Ok((_source, events)) = reporting::read_recent_metrics_events(paths, 500).await else {
        return None;
    };

    // 가장 최근 work.file_accuracy 이벤트를 역순 탐색
    for event in events.iter().rev() {
        let event_type = event.get("eventType").and_then(Value::as_str).unwrap_or("");
        let event_work_id = event.get("workId").and_then(Value::as_str).unwrap_or("");
        if event_type == "work.file_accuracy" && event_work_id == work_id {
            if let Some(ratio) = event.get("correctFileRatio").and_then(Value::as_f64) {
                return Some(ratio);
            }
        }
    }
    None
}

// ── Phase 24: Episode Timeline ────────────────────────────────────────────────

/// 날짜별 에피소드 집계 데이터
pub(super) struct EpisodeDayData {
    pub date: String, // "YYYY-MM-DD"
    pub success_count: usize,
    pub failure_count: usize,
}

/// 최근 `days`일 동안의 날짜별 에피소드 성공/실패 수를 반환한다.
/// 결과는 오래된 날짜→최신 날짜 순으로 정렬된다.
pub(super) async fn build_episode_timeline(workdir: &Path, days: usize) -> Vec<EpisodeDayData> {
    let safe_days = days.clamp(1, 90);
    // 하루 최대 20개 가정으로 로드 한도 설정
    let episodes = load_recent_episodes(workdir, safe_days * 20).await;

    let now = Utc::now();
    // 날짜별 (success, failure) 카운트 맵
    let mut day_map: std::collections::HashMap<String, (usize, usize)> =
        std::collections::HashMap::new();

    // 조회 대상 날짜들을 미리 초기화 (값 없는 날도 0으로 포함)
    for offset in 0..safe_days {
        let d = now - Duration::days(offset as i64);
        let date_str = d.format("%Y-%m-%d").to_string();
        day_map.entry(date_str).or_insert((0, 0));
    }

    // 에피소드를 날짜별로 집계
    for ep in &episodes {
        // created_at은 RFC3339 형식 → T 앞 10자가 "YYYY-MM-DD"
        let date_str: String = ep.created_at.split('T').next().unwrap_or("").to_string();
        if date_str.is_empty() {
            continue;
        }
        if let Some(entry) = day_map.get_mut(&date_str) {
            if ep.outcome.is_success() {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
    }

    // 오래된 날짜 → 최신 날짜 순으로 정렬하여 반환
    let mut result: Vec<EpisodeDayData> = day_map
        .into_iter()
        .map(|(date, (success, failure))| EpisodeDayData {
            date,
            success_count: success,
            failure_count: failure,
        })
        .collect();
    result.sort_unstable_by(|a, b| a.date.cmp(&b.date));
    result
}

// ── Phase 25: Next Directive Suggestion ──────────────────────────────────────

/// 최근 실패 에피소드의 insights를 바탕으로 다음 지시 제안을 생성한다.
/// 최근 5개 에피소드를 보고 실패가 있으면 그 insights 기반으로 제안, 없으면 None.
pub(super) async fn generate_next_directive_suggestion(
    workdir: &Path,
) -> Option<(String, String, String)> {
    // (suggested_text, reason, based_on_work_id)
    let episodes = load_recent_episodes(workdir, 5).await;

    // 가장 최근 실패 에피소드를 찾는다
    let failed_ep = episodes.iter().find(|ep| !ep.outcome.is_success())?;

    let reason = failed_ep.outcome.to_string();
    let work_id = failed_ep.work_id.clone();

    // insights가 있으면 상위 2개를 사용, 없으면 실패 이유만 사용
    let suggestion = if !failed_ep.insights.is_empty() {
        let hint = failed_ep
            .insights
            .iter()
            .take(2)
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        format!(
            "이전 사이클('{}')이 실패했습니다. 교훈 반영 재시도를 권장합니다: {}",
            failed_ep.task_title, hint
        )
    } else {
        format!(
            "이전 사이클('{}')이 실패했습니다({reason}). 동일 작업을 재지시하거나 범위를 좁혀 시도하세요.",
            failed_ep.task_title
        )
    };

    Some((suggestion, reason, work_id))
}

// ── Phase 44: 에이전트 전문성 자동 태깅 ─────────────────────────────────────

const EXPERTISE_SCORES_FILE: &str = "expertise-scores.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct AgentExpertiseScores {
    /// key: agent_id
    pub scores: std::collections::HashMap<String, AgentDomainScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct AgentDomainScore {
    pub backend: u32,
    pub frontend: u32,
    pub test: u32,
    pub infra: u32,
    pub total_episodes: u32,
}

impl AgentDomainScore {
    /// 가장 높은 전문 도메인 이름을 반환한다.
    pub(super) fn dominant_domain(&self) -> Option<&'static str> {
        let max = self
            .backend
            .max(self.frontend)
            .max(self.test)
            .max(self.infra);
        if max == 0 {
            return None;
        }
        if self.backend == max {
            Some("backend")
        } else if self.frontend == max {
            Some("frontend")
        } else if self.test == max {
            Some("test")
        } else {
            Some("infra")
        }
    }

    /// dominant_domain이 target과 일치하면 보너스 점수를 반환한다 (WorkRouting용).
    pub(super) fn domain_match_bonus(&self, target_domain: &str) -> i32 {
        match self.dominant_domain() {
            Some(d) if d == target_domain => 8,
            _ => 0,
        }
    }
}

/// changed_files 경로를 분석해 도메인 분류를 반환한다 (Phase 44).
pub(super) fn classify_file_domain(path: &str) -> Option<&'static str> {
    let lower = path.to_lowercase();
    // test 패턴
    if lower.contains("test")
        || lower.contains("spec")
        || lower.ends_with(".test.ts")
        || lower.ends_with(".spec.ts")
        || lower.ends_with(".test.rs")
    {
        return Some("test");
    }
    // infra 패턴
    if lower.contains("infra")
        || lower.contains("deploy")
        || lower.contains("docker")
        || lower.ends_with(".yaml")
        || lower.ends_with(".yml")
        || lower.ends_with(".toml")
        || lower.ends_with("dockerfile")
    {
        return Some("infra");
    }
    // frontend 패턴
    if lower.ends_with(".tsx")
        || lower.ends_with(".jsx")
        || lower.ends_with(".css")
        || lower.ends_with(".scss")
        || lower.contains("/web/")
        || lower.contains("/ui/")
        || lower.contains("/components/")
        || lower.contains("/frontend/")
    {
        return Some("frontend");
    }
    // backend 패턴
    if lower.ends_with(".rs")
        || lower.contains("/api/")
        || lower.contains("/server/")
        || lower.contains("/backend/")
        || lower.contains("/routes/")
        || lower.ends_with(".go")
        || (lower.ends_with(".py") && !lower.contains("test"))
    {
        return Some("backend");
    }
    None
}

/// 성공한 에피소드의 changed_files로 에이전트 전문성 점수를 업데이트한다 (Phase 44).
pub(super) async fn update_agent_expertise(workdir: &Path, episode: &EpisodeRecord) {
    if episode.changed_files.is_empty() || !episode.outcome.is_success() {
        return;
    }

    let scores_path = workdir
        .join(".agentCompany")
        .join(EXPERIENCE_STORE_DIR)
        .join(EXPERTISE_SCORES_FILE);

    let mut expertise: AgentExpertiseScores =
        if let Ok(raw) = fs::read_to_string(&scores_path).await {
            serde_json::from_str(&raw).unwrap_or_default()
        } else {
            AgentExpertiseScores::default()
        };

    let entry = expertise
        .scores
        .entry(episode.assignee.clone())
        .or_default();
    entry.total_episodes += 1;

    for file_path_str in &episode.changed_files {
        match classify_file_domain(file_path_str) {
            Some("backend") => entry.backend += 1,
            Some("frontend") => entry.frontend += 1,
            Some("test") => entry.test += 1,
            Some("infra") => entry.infra += 1,
            _ => {}
        }
    }

    if let Ok(encoded) = serde_json::to_string_pretty(&expertise) {
        let _ = fs::write(&scores_path, format!("{encoded}\n")).await;
    }
}

/// 에이전트 전문성 점수를 로드한다 (Phase 44).
pub(super) async fn load_agent_expertise(workdir: &Path) -> AgentExpertiseScores {
    let scores_path = workdir
        .join(".agentCompany")
        .join(EXPERIENCE_STORE_DIR)
        .join(EXPERTISE_SCORES_FILE);
    let Ok(raw) = fs::read_to_string(&scores_path).await else {
        return AgentExpertiseScores::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

// ── Phase 50: 에이전트 성능 보고서 자동 생성 ─────────────────────────────────────

/// 에피소드 수가 10의 배수일 때 에이전트 성능 보고서를 자동 생성한다 (Phase 50).
/// {workdir}/.agentCompany/knowledge-base/history/performance-report-{YYYY-WW}.md 로 저장.
pub(super) async fn maybe_generate_performance_report(workdir: &Path) {
    // 전체 에피소드 로드
    let episodes = load_recent_episodes(workdir, 500).await;
    let count = episodes.len();

    // 10의 배수가 아니면 스킵
    if count == 0 || count % 10 != 0 {
        return;
    }

    // ISO 주차 계산
    let now = Utc::now();
    let iso_week = now.format("%G-W%V").to_string();

    // 에이전트별 통계 집계
    let mut agent_stats: std::collections::HashMap<
        String,
        (usize, usize, std::collections::HashMap<String, usize>),
    > = std::collections::HashMap::new();
    // agent_id -> (total, success_count, failure_kind_counts)

    for ep in &episodes {
        let entry = agent_stats.entry(ep.assignee.clone()).or_insert((
            0,
            0,
            std::collections::HashMap::new(),
        ));
        entry.0 += 1;
        if ep.outcome.is_success() {
            entry.1 += 1;
        } else if let EpisodeOutcome::Failed { reason } = &ep.outcome {
            let kind = reason
                .split_whitespace()
                .find(|tok| tok.starts_with("failureKind="))
                .and_then(|tok| tok.strip_prefix("failureKind="))
                .unwrap_or("Unknown")
                .to_string();
            *entry.2.entry(kind).or_insert(0) += 1;
        }
    }

    // 에이전트 통계 테이블 생성
    let mut agent_rows: Vec<String> = agent_stats
        .iter()
        .map(|(agent, (total, success, fail_kinds))| {
            let rate = if *total > 0 {
                *success * 100 / total
            } else {
                0
            };
            let top_fail = fail_kinds
                .iter()
                .max_by_key(|(_, v)| *v)
                .map(|(k, _)| k.as_str())
                .unwrap_or("—")
                .to_string();
            format!("| {agent} | {total} | {rate}% | {top_fail} |")
        })
        .collect();
    agent_rows.sort();

    // 전체 실패 유형 집계
    let mut global_fail_kinds: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for ep in &episodes {
        if let EpisodeOutcome::Failed { reason } = &ep.outcome {
            let kind = reason
                .split_whitespace()
                .find(|tok| tok.starts_with("failureKind="))
                .and_then(|tok| tok.strip_prefix("failureKind="))
                .unwrap_or("Unknown")
                .to_string();
            *global_fail_kinds.entry(kind).or_insert(0) += 1;
        }
    }
    let total_failures: usize = global_fail_kinds.values().sum();
    let mut fail_rows: Vec<String> = global_fail_kinds
        .iter()
        .map(|(kind, n)| {
            let pct = if total_failures > 0 {
                n * 100 / total_failures
            } else {
                0
            };
            format!("| {kind} | {n} | {pct}% |")
        })
        .collect();
    fail_rows.sort_by(|a, b| b.cmp(a));

    // 최근 인사이트 (최근 20 에피소드에서 추출)
    let recent_insights: Vec<String> = episodes
        .iter()
        .take(20)
        .flat_map(|ep| ep.insights.iter().cloned())
        .take(3)
        .collect();
    let insights_md = if recent_insights.is_empty() {
        "- (인사이트 없음)".to_string()
    } else {
        recent_insights
            .iter()
            .map(|s| format!("- {s}"))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let agent_table = if agent_rows.is_empty() {
        "| (데이터 없음) | — | — | — |".to_string()
    } else {
        agent_rows.join("\n")
    };

    let fail_table = if fail_rows.is_empty() {
        "| (데이터 없음) | — | — |".to_string()
    } else {
        fail_rows.join("\n")
    };

    let report = format!(
        "# Agent Performance Report\n\
        \n\
        Generated: {now}\n\
        Episodes Analyzed: {count}\n\
        \n\
        ## Agent Stats\n\
        | Agent | Episodes | Success Rate | Top Failure |\n\
        |-------|----------|-------------|-------------|\n\
        {agent_table}\n\
        \n\
        ## Top Failure Patterns\n\
        | Failure Kind | Count | % |\n\
        |--------------|-------|---|\n\
        {fail_table}\n\
        \n\
        ## Recent Insights\n\
        {insights_md}\n"
    );

    // 저장 경로: {workdir}/.agentCompany/knowledge-base/history/
    let history_dir = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history");
    if let Err(e) = fs::create_dir_all(&history_dir).await {
        tracing::warn!("[phase-50] history 디렉토리 생성 실패: {e}");
        return;
    }

    let report_path = history_dir.join(format!("performance-report-{iso_week}.md"));
    match fs::write(&report_path, report).await {
        Ok(_) => tracing::info!("[phase-50] 성능 보고서 저장: {}", report_path.display()),
        Err(e) => tracing::warn!("[phase-50] 성능 보고서 저장 실패: {e}"),
    }
}
