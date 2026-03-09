use std::path::Path;

use crate::domain::runtime::rag_context_policy::truncate_with_ellipsis;

use super::experience_store;

// ── Types ────────────────────────────────────────────────────────────────────

/// Phase 43: Structured Plan YAML 파서
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct ParsedPlan {
    pub target_files: Vec<String>,
    pub verification: Vec<String>,
    pub workstreams: Vec<ParsedWorkstream>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct ParsedWorkstream {
    pub id: String,
    pub owner: String,
    pub files: Vec<String>,
}

// ── Quality scoring functions ────────────────────────────────────────────────

/// Phase 20: WORK 단계 컨텍스트 품질을 0-100으로 채점한다.
/// - RAG excerpt 있음: +30
/// - PLAN context 있음: +40
/// - Code context 있음: +30
pub(super) fn score_work_context(
    rag_excerpt: Option<&str>,
    plan_context: Option<&str>,
    code_context: Option<&str>,
) -> u32 {
    let mut score: u32 = 0;
    if rag_excerpt.is_some_and(|s| !s.trim().is_empty()) {
        score += 30;
    }
    if plan_context.is_some_and(|s| !s.trim().is_empty()) {
        score += 40;
    }
    if code_context.is_some_and(|s| !s.trim().is_empty()) {
        score += 30;
    }
    score
}

/// Phase 17: execution-plan.md 품질을 0-100 점으로 채점한다.
///
/// 각 항목 20점 (총 100점 기준):
/// 1. Workstream 테이블 또는 섹션 포함
/// 2. 검증 명령어 섹션 포함 (Verification/검증)
/// 3. 목표 파일 섹션 포함 (Target Files/목표 파일)
/// 4. 최소 200자 이상 & DoD/goal 언급
/// 5. 추론 근거 포함 (reasoning-trace 참조 또는 접근법 비교 언급) — P0 추론 단계 반영
pub(super) fn score_plan_quality(content: &str) -> u32 {
    let lower = content.to_lowercase();
    let mut score: u32 = 0;

    // 1. Workstream 테이블 또는 섹션
    if lower.contains("workstream") || lower.contains("워크스트림") || lower.contains("| owner |")
    {
        score += 20;
    }

    // 2. 검증 명령어 섹션
    if lower.contains("verification") || lower.contains("검증 명령") || lower.contains("verify")
    {
        score += 20;
    }

    // 3. 목표 파일 섹션
    if lower.contains("target file")
        || lower.contains("목표 파일")
        || lower.contains("대상 파일")
        || lower.contains("수정 파일")
    {
        score += 20;
    }

    // 4. 충분한 길이 + DoD/goal 언급
    if content.len() >= 200
        && (lower.contains("dod") || lower.contains("goal") || lower.contains("완료 기준"))
    {
        score += 20;
    }

    // 5. 추론 근거 포함 (P0: reasoning-trace 또는 접근법 비교 언급)
    if lower.contains("reasoning-trace")
        || lower.contains("접근법")
        || lower.contains("선택한 이유")
        || lower.contains("approach")
        || lower.contains("trade-off")
        || lower.contains("근거")
    {
        score += 20;
    }

    score
}

/// Phase 26: reasoning-trace.md 품질을 0-100점으로 채점한다.
///
/// 각 섹션 25점 (총 100점):
/// 1. 목표 요약 섹션 포함
/// 2. 접근법 비교 섹션 포함 (표 형식 권장)
/// 3. 선택한 접근법 + 근거 섹션 포함
/// 4. 예상 리스크 섹션 포함 + 최소 150자
pub(super) fn score_reasoning_trace(content: &str) -> u32 {
    let lower = content.to_lowercase();
    let mut score: u32 = 0;

    // 1. 목표 요약 섹션
    if lower.contains("목표 요약")
        || lower.contains("목표요약")
        || lower.contains("## 목표")
        || lower.contains("objective")
    {
        score += 25;
    }

    // 2. 접근법 비교 섹션 (표 또는 목록)
    if lower.contains("접근법 비교")
        || lower.contains("## 접근")
        || (lower.contains("접근법") && lower.contains("|"))
    {
        score += 25;
    }

    // 3. 선택한 접근법 + 선택 근거
    if (lower.contains("선택한 접근법") || lower.contains("## 선택"))
        && (lower.contains("근거") || lower.contains("이유") || lower.contains("because"))
    {
        score += 25;
    }

    // 4. 예상 리스크 섹션 + 최소 150자
    if content.len() >= 150
        && (lower.contains("예상 리스크") || lower.contains("## 리스크") || lower.contains("risk"))
    {
        score += 25;
    }

    score
}

/// Phase 29: reasoning-trace.md 증거 기반 신뢰도(confidence)를 0-100으로 채점한다.
///
/// 실제로 "탐색"한 증거가 있을수록 높은 점수:
/// 1. 핵심 파일을 직접 읽은 흔적 (head/cat/read 명령어)
/// 2. 접근법을 2개 이상 비교
/// 3. 리스크 완화 방법이 구체적 (코드·명령 언급)
/// 4. 검증 가능한 예측 포함 (예: "테스트 통과", "빌드 성공")
/// 반환값이 높을수록 WORK max_attempts를 줄여 빠르게 실행 가능.
pub(super) fn score_plan_confidence(reasoning_trace_content: &str) -> u32 {
    if reasoning_trace_content.trim().is_empty() {
        return 0;
    }
    let lower = reasoning_trace_content.to_lowercase();
    let mut score: u32 = 0;

    // 1. 파일 탐색 증거 (head/cat/read 명령어 흔적)
    if lower.contains("head -n")
        || lower.contains("cat ")
        || lower.contains("read ")
        || lower.contains("파일을 읽")
        || lower.contains("확인했")
        || lower.contains("살펴봤")
    {
        score += 25;
    }

    // 2. 접근법 2개 이상 비교 (표의 행이 2개 이상 or "A안"/"B안" 또는 "방법 1"/"방법 2")
    let approach_count = lower.matches("| a |").count()
        + lower.matches("| b |").count()
        + lower.matches("접근법 a").count()
        + lower.matches("접근법 b").count()
        + lower.matches("방법 1").count()
        + lower.matches("방법 2").count()
        + lower.matches("option 1").count()
        + lower.matches("option 2").count();
    if approach_count >= 2 {
        score += 25;
    }

    // 3. 구체적인 리스크 완화 (코드·명령·파일 경로 언급)
    if (lower.contains("완화") || lower.contains("mitigation") || lower.contains("해결"))
        && (lower.contains(".rs")
            || lower.contains(".ts")
            || lower.contains("cargo")
            || lower.contains("npm")
            || lower.contains("test"))
    {
        score += 25;
    }

    // 4. 검증 가능한 예측 (테스트/빌드/명령 결과 언급)
    if lower.contains("테스트 통과")
        || lower.contains("빌드 성공")
        || lower.contains("cargo check")
        || lower.contains("cargo test")
        || lower.contains("npm test")
        || lower.contains("exit 0")
        || lower.contains("예상 결과")
    {
        score += 25;
    }

    score
}

/// Phase 28: outputDir의 review-report.md에서 High 리스크 항목을 파싱한다.
///
/// review-report.md의 리스크 목록 표에서 등급이 'H' (High)인 항목을 추출.
/// 반환값: High 리스크 요약 문자열 (None이면 High 리스크 없음)
pub(super) async fn parse_review_report_high_risks(output_dir: &Path) -> Option<String> {
    let report_path = output_dir.join("review-report.md");
    let content = tokio::fs::read_to_string(&report_path).await.ok()?;

    let lower = content.to_lowercase();
    if !lower.contains("review-report") && !lower.contains("리스크") && !lower.contains("risk") {
        return None;
    }

    let mut high_risks: Vec<String> = Vec::new();
    let mut in_risk_section = false;

    for line in content.lines() {
        let trimmed = line.trim();

        // 리스크 섹션 시작 감지
        if trimmed.to_lowercase().contains("리스크") || trimmed.to_lowercase().contains("risk") {
            if trimmed.starts_with('#') || trimmed.starts_with("##") {
                in_risk_section = true;
                continue;
            }
        }

        // 다음 섹션이 나오면 종료
        if in_risk_section
            && trimmed.starts_with("##")
            && !trimmed.to_lowercase().contains("리스크")
            && !trimmed.to_lowercase().contains("risk")
        {
            break;
        }

        if !in_risk_section {
            continue;
        }

        // 표 행에서 H/High 등급 감지
        // 형식: | 리스크 설명 | H | 완화 방법 |  또는  | ... | High | ... |
        if trimmed.contains('|') {
            let cells: Vec<&str> = trimmed.trim_matches('|').split('|').collect();
            // 셀 중 하나가 "H" 또는 "High" (대소문자 무시)
            let is_high = cells.iter().any(|cell| {
                let c = cell.trim().to_uppercase();
                c == "H" || c == "HIGH" || c == "(H)" || c == "[H]"
            });
            if is_high && cells.len() >= 2 {
                // 첫 번째 셀을 리스크 설명으로 사용
                let risk_desc = cells[0].trim();
                if !risk_desc.is_empty() && risk_desc != "리스크" && risk_desc != "Risk" {
                    high_risks.push(truncate_with_ellipsis(risk_desc, 80).to_string());
                }
            }
        }

        // 목록 형식 (- [H] 또는 - **High**)
        if trimmed.starts_with('-') {
            let rest = trimmed.trim_start_matches('-').trim().to_lowercase();
            if rest.starts_with("[h]")
                || rest.starts_with("high:")
                || rest.starts_with("(h)")
                || rest.starts_with("**h")
            {
                let desc = trimmed.trim_start_matches('-').trim();
                high_risks.push(truncate_with_ellipsis(desc, 80).to_string());
            }
        }
    }

    // 내용 자체에 "High" 리스크 관련 키워드가 포함돼도 감지 (표 형식이 아닐 때 폴백)
    if high_risks.is_empty() {
        let has_high_keyword = lower.contains("high risk")
            || lower.contains("high 리스크")
            || lower.contains("| h |")
            || lower.contains("| high |")
            || lower.contains("등급: h")
            || lower.contains("등급: high");
        if has_high_keyword {
            high_risks.push("review-report.md에 High 리스크 항목이 감지되었습니다.".to_string());
        }
    }

    if high_risks.is_empty() {
        return None;
    }

    Some(format!(
        "High 리스크 {}건: {}",
        high_risks.len(),
        high_risks.join(" / ")
    ))
}

/// Phase 30: WORK 완료 후 chief의 reasoning-trace.md에서 "선택한 접근법" 키워드를 추출한다.
///
/// 반환값: (접근법 키워드 목록, 원본 섹션 텍스트)
pub(super) async fn extract_reasoning_approach(
    workdir: &Path,
    work_id: &str,
) -> Option<(Vec<String>, String)> {
    // chief의 PLAN 산출물에서 reasoning-trace.md 탐색
    let plan_parent = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let Ok(mut entries) = tokio::fs::read_dir(&plan_parent).await else {
        return None;
    };

    while let Ok(Some(entry)) = entries.next_entry().await {
        let candidate = entry.path().join("reasoning-trace.md");
        let Ok(content) = tokio::fs::read_to_string(&candidate).await else {
            continue;
        };

        // "선택한 접근법" 섹션 추출
        let mut in_section = false;
        let mut section_lines: Vec<String> = Vec::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.to_lowercase().contains("선택한 접근법")
                || trimmed.to_lowercase().contains("## 선택")
            {
                in_section = true;
                continue;
            }
            if in_section {
                if trimmed.starts_with("##") {
                    break;
                }
                if !trimmed.is_empty() {
                    section_lines.push(trimmed.to_string());
                }
            }
        }

        if section_lines.is_empty() {
            continue;
        }

        let section_text = section_lines.join(" ");
        // 키워드 추출: 따옴표/백틱으로 감싸진 식별자, 파일 확장자 포함 단어
        let keywords: Vec<String> = section_text
            .split_whitespace()
            .filter(|word| {
                let w = word.trim_matches(|c: char| {
                    !c.is_alphanumeric() && c != '_' && c != '-' && c != '.'
                });
                w.len() >= 4
                    && !matches!(
                        w.to_lowercase().as_str(),
                        "the"
                            | "and"
                            | "for"
                            | "with"
                            | "that"
                            | "this"
                            | "from"
                            | "into"
                            | "using"
                            | "있다"
                            | "한다"
                            | "것을"
                            | "방법"
                    )
            })
            .map(|word| {
                word.trim_matches(|c: char| {
                    !c.is_alphanumeric() && c != '_' && c != '-' && c != '.'
                })
                .to_lowercase()
            })
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();

        return Some((
            keywords,
            truncate_with_ellipsis(&section_text, 300).to_string(),
        ));
    }

    None
}

/// Phase 30: member WORK 결과와 reasoning-trace의 선택 접근법 일관성을 검증한다.
///
/// 불일치 감지 시 경고 문자열 반환 (None이면 일관성 OK 또는 추론 추적 없음).
pub(super) async fn check_reasoning_consistency(
    workdir: &Path,
    work_id: &str,
    changed_source_paths: &[String],
    agent_id: &str,
) -> Option<String> {
    // chief의 reasoning-trace 접근법 키워드 추출
    let (approach_keywords, approach_text) = extract_reasoning_approach(workdir, work_id).await?;

    if approach_keywords.is_empty() || changed_source_paths.is_empty() {
        return None;
    }

    // 변경된 파일 경로에서 키워드 매칭 확인
    let changed_paths_lower: Vec<String> = changed_source_paths
        .iter()
        .map(|p| p.to_lowercase())
        .collect();

    let matched = approach_keywords
        .iter()
        .filter(|kw| {
            changed_paths_lower
                .iter()
                .any(|path| path.contains(kw.as_str()))
        })
        .count();

    let total = approach_keywords.len().min(8); // 상위 8개만 비교
    let match_ratio = if total > 0 {
        matched as f64 / total as f64
    } else {
        1.0
    };

    // 매칭률 30% 미만이면 불일치 경고
    if match_ratio < 0.30 && total >= 3 {
        Some(format!(
            "[Phase 30] 추론 일관성 경고 (agent={}): 선택 접근법 키워드 매칭률 {:.0}% ({}/{}). \
            chief 추론: \"{}\". 변경 파일이 선택 접근법 방향과 다를 수 있습니다.",
            agent_id,
            match_ratio * 100.0,
            matched,
            total,
            truncate_with_ellipsis(&approach_text, 120),
        ))
    } else {
        None
    }
}

// ── Phase 31: Workstream 품질 검증 ──────────────────────────────────────────
/// execution-plan.md에서 Workstream 테이블의 구조적 완성도를 검사한다.
/// 반환값: None = 통과, Some(문제설명) = 재시도 필요
pub(super) fn validate_workstream_quality(plan_content: &str) -> Option<String> {
    let lower = plan_content.to_lowercase();

    // 1) Workstream 절 자체가 없는지
    let has_workstream_section = lower.contains("workstream") || lower.contains("워크스트림");
    if !has_workstream_section {
        return Some(
            "execution-plan.md에 Workstream 섹션이 없습니다. \
            | Workstream | Owner | 파일 범위 | 형식의 마크다운 테이블을 추가하세요."
                .to_string(),
        );
    }

    // 2) Owner 열이 있는지 (테이블 헤더에 owner 포함)
    let has_owner =
        lower.contains("| owner |") || lower.contains("|owner|") || lower.contains("owner :");
    if !has_owner {
        return Some(
            "Workstream 테이블에 Owner 열이 없습니다. \
            각 Workstream에 담당 역할(chief/lead/member)을 Owner 열에 명시하세요."
                .to_string(),
        );
    }

    // 3) 파일 경로 힌트가 있는지 (소스 파일 경로 패턴)
    let has_file_scope = lower.contains(".rs")
        || lower.contains(".ts")
        || lower.contains(".tsx")
        || lower.contains(".py")
        || lower.contains("src/")
        || lower.contains("파일 범위")
        || lower.contains("file scope");
    if !has_file_scope {
        return Some(
            "Workstream 테이블에 파일 범위(src/ 경로 또는 파일 패턴)가 명시되지 않았습니다. \
            각 Workstream 행에 담당 파일 경로를 포함하세요."
                .to_string(),
        );
    }

    None
}

// ── Phase 35: 동적 DoD 추출 / 로드 ──────────────────────────────────────────
/// execution-plan.md에서 검증 명령어·DoD 항목을 추출한다.
/// 반환값: DoD 항목 문자열 목록 (비어 있으면 추출 없음)
pub(super) fn extract_dod_from_plan(plan_content: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let lower = plan_content.to_lowercase();

    // DoD / 검증 명령 섹션 탐색
    let in_dod_section = lower.contains("dod")
        || lower.contains("완료 조건")
        || lower.contains("definition of done")
        || lower.contains("검증 명령");

    if !in_dod_section {
        return items;
    }

    let mut in_section = false;
    for line in plan_content.lines() {
        let trimmed = line.trim();
        let lower_line = trimmed.to_lowercase();

        // 섹션 시작 감지
        if lower_line.contains("dod")
            || lower_line.contains("완료 조건")
            || lower_line.contains("definition of done")
            || lower_line.contains("검증 명령")
        {
            in_section = true;
            continue;
        }

        // 다음 헤딩이면 섹션 종료
        if in_section && trimmed.starts_with('#') {
            in_section = false;
            continue;
        }

        if in_section {
            // 글머리 기호 또는 코드 블록 명령 캡처
            if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
                let item = trimmed.trim_start_matches(['*', '-']).trim().to_string();
                if !item.is_empty() && item.len() < 200 {
                    items.push(item);
                }
            } else if trimmed.starts_with('`') {
                let cmd = trimmed.trim_matches('`').trim().to_string();
                if !cmd.is_empty() && cmd.len() < 200 {
                    items.push(cmd);
                }
            }
            if items.len() >= 10 {
                break;
            }
        }
    }

    items
}

/// PLAN 단계에서 저장된 dod-from-plan.json을 로드해 REVIEW 체크리스트 블록으로 반환 (Phase 35).
pub(super) async fn load_dod_from_plan(workdir: &Path, work_id: &str) -> Option<String> {
    // {workdir}/.agentCompany/work/{work_id}/plan/*/dod-from-plan.json 탐색
    let plan_base_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let mut read_dir = tokio::fs::read_dir(&plan_base_dir).await.ok()?;
    while let Ok(Some(entry)) = read_dir.next_entry().await {
        let dod_path = entry.path().join("dod-from-plan.json");
        if dod_path.exists() {
            let raw = tokio::fs::read_to_string(&dod_path).await.ok()?;
            let items: Vec<String> = serde_json::from_str(&raw).ok()?;
            if items.is_empty() {
                return None;
            }
            let list = items
                .iter()
                .enumerate()
                .map(|(i, item)| format!("{}. {}", i + 1, item))
                .collect::<Vec<_>>()
                .join("\n");
            return Some(format!(
                "[PLAN 기반 DoD 체크리스트 (Phase 35)]\n\
                아래 항목들이 모두 충족됐는지 검증하세요:\n{}",
                list
            ));
        }
    }
    None
}

// ── Structured Plan parsing ─────────────────────────────────────────────────

/// execution-plan.md에서 ```yaml ... ``` 블록을 찾아 ParsedPlan으로 파싱한다.
pub(super) fn parse_structured_plan(content: &str) -> Option<ParsedPlan> {
    let lower = content.to_lowercase();
    let section_start = lower
        .find("## structured plan")
        .or_else(|| lower.find("## 구조화 계획"))?;
    let section_content = &content[section_start..];

    let yaml_start = section_content.find("```yaml")?;
    let after_fence = &section_content[yaml_start + 7..];
    let yaml_end = after_fence.find("```")?;
    let yaml_block = after_fence[..yaml_end].trim();

    if yaml_block.is_empty() {
        return None;
    }

    let mut target_files: Vec<String> = Vec::new();
    let mut verification: Vec<String> = Vec::new();
    let mut workstreams: Vec<ParsedWorkstream> = Vec::new();

    #[derive(PartialEq)]
    enum Section {
        None,
        TargetFiles,
        Verification,
        Workstreams,
    }
    let mut current_section = Section::None;
    let mut current_ws: Option<ParsedWorkstream> = None;

    for line in yaml_block.lines() {
        let stripped = line.trim_start();
        let indent = line.len() - stripped.len();

        if stripped.starts_with("target_files:") {
            current_section = Section::TargetFiles;
        } else if stripped.starts_with("verification:") {
            if let Some(ws) = current_ws.take() {
                workstreams.push(ws);
            }
            current_section = Section::Verification;
        } else if stripped.starts_with("workstreams:") {
            current_section = Section::Workstreams;
        } else if current_section == Section::TargetFiles && stripped.starts_with("- ") {
            let val = stripped[2..].trim().trim_matches('"').to_string();
            if !val.is_empty() {
                target_files.push(val);
            }
        } else if current_section == Section::Verification && stripped.starts_with("- ") {
            let val = stripped[2..].trim().trim_matches('"').to_string();
            if !val.is_empty() {
                verification.push(val);
            }
        } else if current_section == Section::Workstreams {
            if stripped.starts_with("- id:") {
                if let Some(ws) = current_ws.take() {
                    workstreams.push(ws);
                }
                let id = stripped[5..].trim().trim_matches('"').to_string();
                current_ws = Some(ParsedWorkstream {
                    id,
                    owner: String::new(),
                    files: Vec::new(),
                });
            } else if stripped.starts_with("owner:") && indent > 0 {
                if let Some(ref mut ws) = current_ws {
                    ws.owner = stripped[6..].trim().trim_matches('"').to_string();
                }
            } else if stripped.starts_with("files:") && indent > 0 {
                let files_part = &stripped[6..].trim().to_string();
                if files_part.starts_with('[') {
                    let inner = files_part.trim_matches(|c| c == '[' || c == ']');
                    for f in inner.split(',') {
                        let f = f.trim().trim_matches('"').to_string();
                        if !f.is_empty() {
                            if let Some(ref mut ws) = current_ws {
                                ws.files.push(f);
                            }
                        }
                    }
                }
            } else if stripped.starts_with("- ") && indent > 2 {
                let val = stripped[2..].trim().trim_matches('"').to_string();
                if !val.is_empty() {
                    if let Some(ref mut ws) = current_ws {
                        ws.files.push(val);
                    }
                }
            }
        }
    }
    if let Some(ws) = current_ws.take() {
        workstreams.push(ws);
    }

    if target_files.is_empty() && verification.is_empty() && workstreams.is_empty() {
        return None;
    }
    Some(ParsedPlan {
        target_files,
        verification,
        workstreams,
    })
}

// ── Phase 45: REVIEW 달성도 점수 파서 ────────────────────────────────────────
/// review-report.md의 "## 계획 대비 달성도" 표에서 완료 항목 비율을 계산한다.
pub(super) async fn parse_review_completion_pct(output_dir: &Path) -> Option<(usize, usize)> {
    let report_path = output_dir.join("review-report.md");
    let content = tokio::fs::read_to_string(&report_path).await.ok()?;
    let lower = content.to_lowercase();

    let section_start = lower
        .find("## 계획 대비 달성도")
        .or_else(|| lower.find("## plan achievement"))
        .or_else(|| lower.find("## 달성도"))?;
    let section = &content[section_start..];
    let section_end = section[3..]
        .find("\n## ")
        .map(|i| i + 3)
        .unwrap_or(section.len());
    let table_section = &section[..section_end];

    let mut total = 0usize;
    let mut achieved = 0usize;

    for line in table_section.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') || trimmed.starts_with("|---") || trimmed.contains("계획 항목")
        {
            continue;
        }
        let cols: Vec<&str> = trimmed.split('|').collect();
        if cols.len() < 3 {
            continue;
        }
        total += 1;
        let status_col = cols
            .get(2)
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_default();
        if status_col.contains('✅')
            || status_col.contains("완료")
            || status_col.contains("달성")
            || status_col.contains("yes")
            || status_col == "o"
            || status_col == "✓"
        {
            achieved += 1;
        }
    }

    if total == 0 {
        None
    } else {
        Some((achieved, total))
    }
}

// ── Phase 46 (formerly 43): REVIEW 자동 품질 점수 (키워드 기반) ──────────────
/// REVIEW 단계 완료 후 review-report.md를 파싱해 0-100 품질 점수를 계산한다.
/// 승인/반려/High-risk/Low-risk 키워드 빈도 기반으로 점수를 산출한다.
pub(super) async fn compute_review_quality_score(
    workdir: &Path,
    work_id: &str,
    agent_id: &str,
) -> Option<u32> {
    let report_path = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("review")
        .join(agent_id)
        .join("review-report.md");

    let content = tokio::fs::read_to_string(&report_path).await.ok()?;
    if content.trim().is_empty() {
        return None;
    }

    let lower = content.to_lowercase();
    let mut score: i32 = 50;

    let approval_cnt = lower.matches("승인").count()
        + lower.matches("approved").count()
        + lower.matches("통과").count()
        + lower.matches("passed").count();
    let low_risk_cnt = lower.matches("low-risk").count() + lower.matches("저위험").count();
    let coverage_cnt = lower.matches("100%").count()
        + lower.matches("완료").count()
        + lower.matches("충족").count();
    let rejection_cnt = lower.matches("반려").count()
        + lower.matches("rejected").count()
        + lower.matches("미충족").count();
    let high_risk_cnt = lower.matches("high-risk").count() + lower.matches("고위험").count();
    let incomplete_cnt = lower.matches("미완").count()
        + lower.matches("incomplete").count()
        + lower.matches("누락").count();
    let length_bonus = (content.len() / 500).min(10) as i32;

    score += (approval_cnt as i32 * 5).min(20);
    score += (low_risk_cnt as i32 * 3).min(10);
    score += (coverage_cnt as i32 * 3).min(10);
    score += length_bonus;
    score -= (rejection_cnt as i32 * 8).min(20);
    score -= (high_risk_cnt as i32 * 5).min(15);
    score -= (incomplete_cnt as i32 * 5).min(15);

    Some(score.clamp(0, 100) as u32)
}

// ── Formatting / block builder functions ─────────────────────────────────────

pub(super) fn format_past_insights_block(
    episodes: &[experience_store::EpisodeRecord],
) -> Option<String> {
    let ranked = experience_store::ranked_insights_with_decay(episodes, 10);
    if ranked.is_empty() {
        return None;
    }
    let bullets: Vec<String> = ranked
        .into_iter()
        .map(|insight| format!("• {}", insight))
        .collect();
    let joined = bullets.join("\n");
    Some(truncate_with_ellipsis(&joined, 500).to_string())
}

/// 같은 directive의 과거 실행 이력을 형식화한다 (Phase 6).
/// - 에피소드가 없으면 None 반환
/// - 총 500자 상한 적용
pub(super) fn format_directive_history_block(
    episodes: &[experience_store::EpisodeRecord],
) -> Option<String> {
    if episodes.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    for (i, ep) in episodes.iter().enumerate() {
        let acc = ep
            .file_accuracy
            .map(|f| format!("{:.0}%", f * 100.0))
            .unwrap_or_else(|| "측정없음".to_string());
        let first_insight = ep
            .insights
            .first()
            .map(|s| format!("\n  교훈: {}", truncate_with_ellipsis(s.trim(), 120)))
            .unwrap_or_default();
        lines.push(format!(
            "• 시도 {} ({}) — 결과: {} | 정확도: {}{}",
            i + 1,
            ep.work_id,
            ep.outcome,
            acc,
            first_insight,
        ));
    }
    let joined = lines.join("\n");
    Some(truncate_with_ellipsis(&joined, 500).to_string())
}

/// REVIEW 단계에서 과거 failure_kind 기반 체크리스트 블록을 생성한다 (Phase 11).
pub(super) fn format_review_checklist_block(
    episodes: &[experience_store::EpisodeRecord],
) -> Option<String> {
    if episodes.is_empty() {
        return None;
    }
    let kinds = experience_store::extract_failure_kinds(episodes);
    if kinds.is_empty() {
        return None;
    }
    let items = experience_store::failure_kinds_to_review_checklist(&kinds);
    if items.is_empty() {
        return None;
    }
    let lines = items
        .iter()
        .enumerate()
        .map(|(i, item)| format!("{}. {}", i + 1, item))
        .collect::<Vec<_>>()
        .join("\n");
    Some(lines)
}

/// WORK 단계에서 같은 directive의 과거 실패 에피소드를 경보 형식으로 포맷 (Phase 8).
/// - 실패 에피소드가 없으면 None 반환
/// - 300자 상한 적용
pub(super) fn format_failure_hints_block(
    episodes: &[experience_store::EpisodeRecord],
) -> Option<String> {
    if episodes.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    for ep in episodes {
        // failure_kind 추출 (tagged_failure 형식 "failureKind=XYZ ...")
        let kind = if let experience_store::EpisodeOutcome::Failed { reason } = &ep.outcome {
            reason
                .split_whitespace()
                .find(|tok| tok.starts_with("failureKind="))
                .and_then(|tok| tok.strip_prefix("failureKind="))
                .unwrap_or("Unknown")
                .to_string()
        } else {
            continue;
        };

        // 검증 출력 한 줄 요약 (첫 100자)
        let verif_hint = ep
            .insights
            .first()
            .map(|s| format!(" → {}", truncate_with_ellipsis(s.trim(), 100)))
            .unwrap_or_default();

        lines.push(format!("• 실패 유형: {}{}", kind, verif_hint));
    }
    if lines.is_empty() {
        return None;
    }
    let joined = lines.join("\n");
    Some(truncate_with_ellipsis(&joined, 300).to_string())
}

/// PLAN 단계에서 유사 directive 에피소드의 교훈을 포맷 (Phase 15 + Phase 21).
pub(super) fn format_cross_directive_block(
    episodes: &[experience_store::EpisodeRecord],
) -> Option<String> {
    if episodes.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    for ep in episodes {
        if ep.insights.is_empty() {
            continue;
        }
        // Phase 15: 에피소드 제목 + 첫 번째 insight
        let title_summary = truncate_with_ellipsis(ep.task_title.trim(), 60);
        let insight = truncate_with_ellipsis(ep.insights[0].trim(), 120);
        let mut entry = format!("• [{}]: {}", title_summary, insight);
        // Phase 21: 변경 파일 힌트 (최대 4개)
        if !ep.changed_files.is_empty() {
            let files: Vec<_> = ep.changed_files.iter().take(4).collect();
            let files_str = files
                .iter()
                .map(|f| f.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let more = if ep.changed_files.len() > 4 {
                format!(" 외 {}개", ep.changed_files.len() - 4)
            } else {
                String::new()
            };
            entry.push_str(&format!("\n  (이전 변경 파일: {}{})", files_str, more));
        }
        lines.push(entry);
    }
    if lines.is_empty() {
        return None;
    }
    let joined = lines.join("\n");
    Some(truncate_with_ellipsis(&joined, 700).to_string())
}

/// PLAN 단계에서 학습된 검증 명령어 목록을 포맷 (Phase 14).
pub(super) fn format_learned_verifications_block(commands: &[String]) -> Option<String> {
    if commands.is_empty() {
        return None;
    }
    let lines = commands
        .iter()
        .map(|cmd| format!("• `{}`", cmd))
        .collect::<Vec<_>>()
        .join("\n");
    Some(lines)
}
