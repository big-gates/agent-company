use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, OnceLock},
    time::UNIX_EPOCH,
};

use serde_json::json;
use tokio::{
    fs,
    process::Command,
    sync::{Mutex, broadcast, oneshot},
};

use crate::{
    application::ports::outbound::{RuntimeExecutionSettings, RuntimePaths, RuntimeUserAgent},
    domain::runtime::{
        entities::WorkTask,
        instruction_policy::{InstructionPolicyContext, build_agent_instruction},
        rag_context_policy::truncate_with_ellipsis,
    },
};

use super::project_analyzer;

const RUNTIME_STDOUT_CAPTURE_FILE: &str = "_runtime-stream.log";
const FORBIDDEN_TEMPLATE_SOURCE_PREFIXES: [&str; 2] = ["knowledge-base/", "rag-agent-core/"];
const WORKTREE_ROOT_DIR: &str = ".agentCompany/worktrees";
const LEAD_HANDOFF_SCHEMA_VERSION: &str = "1.0";
const CONTEXT_RECOVERY_COOLDOWN_SECONDS: i64 = 600;
static CONTEXT_RECOVERY_LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
static CONTEXT_RECOVERY_LAST_ATTEMPTS: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RuntimeFailureKind {
    DirectiveFieldMissing,
    PlanArtifactMissing,
    LeadHandoffInvalid,
    RagContextMissing,
    BranchChanged,
    ForbiddenTemplate,
    ArtifactOnly,
    ScopeViolation,
    TargetFileCoverageLow,
    VerificationCommandMissing,
    VerificationCommandSpawnFailed,
    VerificationCommandTimeout,
    VerificationCommandFailed,
    Unknown,
}

impl RuntimeFailureKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::DirectiveFieldMissing => "DirectiveFieldMissing",
            Self::PlanArtifactMissing => "PlanArtifactMissing",
            Self::LeadHandoffInvalid => "LeadHandoffInvalid",
            Self::RagContextMissing => "RagContextMissing",
            Self::BranchChanged => "BranchChanged",
            Self::ForbiddenTemplate => "ForbiddenTemplate",
            Self::ArtifactOnly => "ArtifactOnly",
            Self::ScopeViolation => "ScopeViolation",
            Self::TargetFileCoverageLow => "TargetFileCoverageLow",
            Self::VerificationCommandMissing => "VerificationCommandMissing",
            Self::VerificationCommandSpawnFailed => "VerificationCommandSpawnFailed",
            Self::VerificationCommandTimeout => "VerificationCommandTimeout",
            Self::VerificationCommandFailed => "VerificationCommandFailed",
            Self::Unknown => "Unknown",
        }
    }

    fn retry_guide(self) -> &'static str {
        match self {
            Self::DirectiveFieldMissing => {
                "goal/targetFiles/verificationCommands/nonGoals 필드를 보완한 뒤 다시 실행하세요."
            }
            Self::ScopeViolation => {
                "target files 목록을 재확인하고 범위 밖 변경 파일은 되돌린 뒤 다시 실행하세요."
            }
            Self::TargetFileCoverageLow => {
                "targetFiles 항목 중 미반영 범위를 실제 코드 변경으로 보완한 뒤 재실행하세요."
            }
            Self::VerificationCommandFailed
            | Self::VerificationCommandTimeout
            | Self::VerificationCommandSpawnFailed
            | Self::VerificationCommandMissing => {
                "검증 명령 실패 원인을 먼저 수정한 뒤 동일 명령을 재실행해 통과를 확인하세요."
            }
            Self::ArtifactOnly => {
                "outputDir 문서만 수정하지 말고 프로젝트 소스 파일(.agentCompany/ 밖)을 실제로 변경하세요."
            }
            Self::PlanArtifactMissing => {
                "outputDir에 execution-plan.md를 작성하고 실제 파일 경로를 명시하세요."
            }
            Self::LeadHandoffInvalid => {
                "lead 산출물(work-breakdown/member-handoff/verification-plan)의 필수 섹션/표 포맷을 맞춘 뒤 다시 실행하세요."
            }
            Self::RagContextMissing => {
                "RAG 컨텍스트가 비어 있습니다. 재인덱싱을 수행하고 role/stage 쿼리 패턴을 점검한 뒤 재실행하세요."
            }
            _ => "실패 원인을 해결한 뒤 동일 stage를 다시 실행하세요.",
        }
    }
}

fn normalize_reason_token(raw: &str) -> String {
    raw.chars()
        .filter(|value| value.is_ascii_alphanumeric())
        .map(|value| value.to_ascii_lowercase())
        .collect::<String>()
}

fn normalize_failure_kind_value(raw: &str) -> Option<RuntimeFailureKind> {
    match normalize_reason_token(raw).as_str() {
        "directivefieldmissing" => Some(RuntimeFailureKind::DirectiveFieldMissing),
        "planartifactmissing" => Some(RuntimeFailureKind::PlanArtifactMissing),
        "leadhandoffinvalid" => Some(RuntimeFailureKind::LeadHandoffInvalid),
        "ragcontextmissing" | "ragmissing" | "ragcontextexpectedmissing" => {
            Some(RuntimeFailureKind::RagContextMissing)
        }
        "branchchanged" | "branchdrift" => Some(RuntimeFailureKind::BranchChanged),
        "forbiddentemplate" => Some(RuntimeFailureKind::ForbiddenTemplate),
        "artifactonly" => Some(RuntimeFailureKind::ArtifactOnly),
        "scopeviolation" => Some(RuntimeFailureKind::ScopeViolation),
        "targetfilecoveragelow" => Some(RuntimeFailureKind::TargetFileCoverageLow),
        "verificationcommandmissing" => Some(RuntimeFailureKind::VerificationCommandMissing),
        "verificationcommandspawnfailed" => {
            Some(RuntimeFailureKind::VerificationCommandSpawnFailed)
        }
        "verificationcommandtimeout" => Some(RuntimeFailureKind::VerificationCommandTimeout),
        "verificationcommandfailed" => Some(RuntimeFailureKind::VerificationCommandFailed),
        "unknown" => Some(RuntimeFailureKind::Unknown),
        _ => None,
    }
}

fn normalize_reason_code_value(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''));
    if trimmed.is_empty() {
        return None;
    }

    if let Some(kind) = normalize_failure_kind_value(trimmed) {
        return Some(kind.as_str().to_string());
    }

    let normalized = normalize_reason_token(trimmed);
    let canonical = match normalized.as_str() {
        "codecontextmissing" | "codemissing" => "CodeContextMissing",
        "plancontextmissing" | "planmissing" => "PlanContextMissing",
        "projectcontextmissing" | "projectmissing" => "ProjectContextMissing",
        "outofscopepath" => "OutOfScopePath",
        "targetfilesempty" => "TargetFilesEmpty",
        "projectcontextnomatch" => "ProjectContextNoMatch",
        "rustcargotomlmissing" => "RustCargoTomlMissing",
        "nodepackagejsonmissing" => "NodePackageJsonMissing",
        "nodepackagejsonparseerror" => "NodePackageJsonParseError",
        "nodescriptsmissing" => "NodeScriptsMissing",
        "pythonconfigmissing" => "PythonConfigMissing",
        "unsupportedtargetextensions" => "UnsupportedTargetExtensions",
        "followupdirectivesubmitfailed" | "followupautosubmitfailed" => {
            "FollowUpDirectiveSubmitFailed"
        }
        _ => trimmed,
    };
    Some(canonical.to_string())
}

fn parse_failure_kind(reason: &str) -> Option<RuntimeFailureKind> {
    let marker = "failureKind=";
    let index = reason.find(marker)?;
    let suffix = &reason[index + marker.len()..];
    let token_end = suffix
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
        .unwrap_or(suffix.len());
    let token = suffix[..token_end].trim();
    normalize_failure_kind_value(token)
}

fn parse_reason_codes(reason: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut reason_codes = Vec::<String>::new();

    let marker = "reasonCodes=[";
    if let Some(index) = reason.find(marker) {
        let suffix = &reason[index + marker.len()..];
        if let Some(end_index) = suffix.find(']') {
            for value in suffix[..end_index]
                .split(',')
                .filter_map(normalize_reason_code_value)
            {
                if seen.insert(value.clone()) {
                    reason_codes.push(value);
                }
            }
        }
    }

    let marker = "reasonCode=";
    if let Some(index) = reason.find(marker) {
        let suffix = &reason[index + marker.len()..];
        let token = suffix
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .collect::<String>();
        if let Some(value) = normalize_reason_code_value(&token)
            && seen.insert(value.clone())
        {
            reason_codes.push(value);
        }
    }

    reason_codes
}

fn upsert_reason_codes(reason: &str, reason_codes: &[String]) -> String {
    if reason_codes.is_empty() {
        return reason.trim().to_string();
    }
    let marker = "reasonCodes=[";
    let trimmed = reason.trim();
    if let Some(start) = trimmed.find(marker) {
        let code_start = start + marker.len();
        if let Some(relative_end) = trimmed[code_start..].find(']') {
            let code_end = code_start + relative_end;
            return format!(
                "{}{}{}",
                &trimmed[..code_start],
                reason_codes.join(","),
                &trimmed[code_end..]
            );
        }
    }
    format!("{trimmed} reasonCodes=[{}]", reason_codes.join(","))
}

fn attach_reason_codes(reason: &str, extra_codes: &[String]) -> String {
    let mut seen = HashSet::<String>::new();
    let mut codes = parse_reason_codes(reason);
    for value in extra_codes
        .iter()
        .filter_map(|value| normalize_reason_code_value(value))
    {
        if !codes.contains(&value) {
            codes.push(value);
        }
    }
    let normalized = codes
        .into_iter()
        .filter(|value| seen.insert(value.clone()))
        .collect::<Vec<_>>();
    upsert_reason_codes(reason, &normalized)
}

fn strip_failure_kind_prefix(reason: &str) -> String {
    let trimmed = reason.trim();
    let Some(suffix) = trimmed.strip_prefix("failureKind=") else {
        return trimmed.to_string();
    };
    let token_end = suffix
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
        .unwrap_or(suffix.len());
    suffix[token_end..].trim_start().to_string()
}

fn tagged_failure(kind: RuntimeFailureKind, detail: &str) -> String {
    let mut reason_codes = parse_reason_codes(detail);
    if reason_codes.is_empty() {
        reason_codes.push(kind.as_str().to_string());
    }
    if !reason_codes.iter().any(|value| value == kind.as_str()) {
        reason_codes.insert(0, kind.as_str().to_string());
    }
    let normalized_detail = strip_failure_kind_prefix(&attach_reason_codes(detail, &reason_codes));
    if normalized_detail.is_empty() {
        format!(
            "failureKind={} reasonCodes=[{}]",
            kind.as_str(),
            reason_codes.join(",")
        )
    } else {
        format!("failureKind={} {}", kind.as_str(), normalized_detail)
    }
}

#[derive(Debug, Clone)]
pub(super) struct RuntimeWorktreeSession {
    pub path: PathBuf,
    pub branch: String,
    pub base_branch: String,
    pub base_ref: String,
}

#[derive(Debug, Clone)]
pub(super) struct RuntimeWorktreeInfo {
    pub key: String,
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: Option<String>,
}

// ── Phase 46: Chief PLAN 단계 agentic context boost ──────────────────────────

/// Chief PLAN 단계에서 코드베이스를 탐색하듯 참고할 수 있는 추가 컨텍스트를 생성한다 (Phase 46).
/// git 커밋 이력, 최근 변경 통계, 과거 execution-plan.md 패턴을 수집한다.
pub(super) async fn build_agentic_plan_context(workdir: &Path, _task: &WorkTask) -> Option<String> {
    let mut sections: Vec<String> = Vec::new();

    // 1. 최근 git 커밋 이력 (PLAN 시 코드베이스 흐름 파악용)
    if let Ok(log_out) = tokio::process::Command::new("git")
        .args(["log", "--oneline", "-10"])
        .current_dir(workdir)
        .output()
        .await
    {
        if log_out.status.success() {
            let log_text = String::from_utf8_lossy(&log_out.stdout).trim().to_string();
            if !log_text.is_empty() {
                sections.push(format!("## 최근 커밋 이력 (git log)\n{}", log_text));
            }
        }
    }

    // 2. 최근 3커밋 변경 파일 통계
    if let Ok(stat_out) = tokio::process::Command::new("git")
        .args(["diff", "HEAD~3", "--stat", "--no-color"])
        .current_dir(workdir)
        .output()
        .await
    {
        if stat_out.status.success() {
            let stat_text = String::from_utf8_lossy(&stat_out.stdout).trim().to_string();
            if !stat_text.is_empty() {
                let truncated = if stat_text.len() > 800 {
                    format!("{}…(truncated)", &stat_text[..800])
                } else {
                    stat_text
                };
                sections.push(format!("## 최근 3커밋 변경 통계\n{}", truncated));
            }
        }
    }

    // 3. 관련 과거 execution-plan.md 탐색
    let work_base = workdir.join(".agentCompany").join("work");
    if let Ok(mut entries) = tokio::fs::read_dir(&work_base).await {
        let mut plan_files: Vec<(String, String)> = Vec::new(); // (work_id, content)
        while let Ok(Some(entry)) = entries.next_entry().await {
            if plan_files.len() >= 3 {
                break;
            }
            let plan_glob_path = entry.path().join("plan");
            if let Ok(mut plan_entries) = tokio::fs::read_dir(&plan_glob_path).await {
                while let Ok(Some(plan_entry)) = plan_entries.next_entry().await {
                    let ep_path = plan_entry.path().join("execution-plan.md");
                    if let Ok(content) = tokio::fs::read_to_string(&ep_path).await {
                        if !content.trim().is_empty() && content.len() > 50 {
                            let trimmed = if content.len() > 400 {
                                format!("{}…", &content[..400])
                            } else {
                                content.trim().to_string()
                            };
                            plan_files
                                .push((entry.file_name().to_string_lossy().to_string(), trimmed));
                            break;
                        }
                    }
                }
            }
        }
        if !plan_files.is_empty() {
            let plans_text = plan_files
                .iter()
                .map(|(id, content)| {
                    format!(
                        "### 과거 플랜 (workId: {})\n{}",
                        &id[..id.len().min(20)],
                        content
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            sections.push(format!("## 유사 과거 플랜 패턴\n{}", plans_text));
        }
    }

    if sections.is_empty() {
        return None;
    }

    Some(format!(
        "[Phase 46: Agentic PLAN Context — Chief가 코드베이스를 탐색하듯 참고하세요]\n{}",
        sections.join("\n\n")
    ))
}

async fn read_plan_stage_context(
    workdir: &Path,
    work_id: &str,
    agent: &RuntimeUserAgent,
) -> Option<String> {
    // lead/member는 chief PLAN 산출물(execution-plan.md, reasoning-trace.md, chief-brief.md)을 필요로 한다.
    // reasoning-trace.md: chief의 추론 과정 (접근법 비교·선택 근거) → 에이전트 간 추론 공유
    // 먼저 후보 디렉토리를 우선 탐색하고, 찾지 못하면 fallback으로만 plan 하위를 순회한다.
    const CHAR_LIMIT: usize = 8_000;
    const PRIORITY_FILES: &[&str] = &["execution-plan.md", "reasoning-trace.md", "chief-brief.md"];

    let plan_parent = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let mut candidate_dirs = Vec::<PathBuf>::new();
    candidate_dirs.push(plan_parent.join(agent.id.as_str()));
    if let Some(parent_id) = agent
        .reports_to
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .filter(|value| *value != agent.id.as_str())
    {
        candidate_dirs.push(plan_parent.join(parent_id));
    }
    candidate_dirs.dedup();

    for dir in &candidate_dirs {
        if let Some(content) =
            read_plan_context_from_agent_dir(dir, PRIORITY_FILES, CHAR_LIMIT).await
        {
            return Some(content);
        }
    }

    // orchestrator 본인 실행 시에는 본인/상위 후보에서 발견되지 않으면 fallback 순회하지 않는다.
    if agent.org_level == "orchestrator" || agent.org_level == "chief" {
        return None;
    }

    let Ok(mut entries) = fs::read_dir(&plan_parent).await else {
        return None;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        if let Some(content) =
            read_plan_context_from_agent_dir(&entry.path(), PRIORITY_FILES, CHAR_LIMIT).await
        {
            return Some(content);
        }
    }

    None
}

async fn read_plan_context_from_agent_dir(
    agent_dir: &Path,
    priority_files: &[&str],
    char_limit: usize,
) -> Option<String> {
    let mut combined = String::new();
    for file_name in priority_files {
        let candidate = agent_dir.join(file_name);
        let Ok(content) = fs::read_to_string(&candidate).await else {
            continue;
        };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !combined.is_empty() {
            combined.push_str("\n\n---\n\n");
        }
        combined.push_str(trimmed);
    }

    if combined.is_empty() {
        return None;
    }

    Some(truncate_with_ellipsis(&combined, char_limit))
}

#[derive(Debug, Clone, Copy)]
struct LeadArtifactValidationRule {
    file_name: &'static str,
    required_artifact_type: &'static str,
    required_headings: &'static [&'static str],
    required_table_header: &'static [&'static str],
}

#[derive(Debug, Default)]
struct ParsedMarkdownStructure {
    front_matter: HashMap<String, String>,
    headings: HashSet<String>,
    table_headers: Vec<Vec<String>>,
}

fn normalize_markdown_token(raw: &str) -> String {
    raw.trim()
        .trim_matches('`')
        .trim_matches('*')
        .trim_matches('_')
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_markdown_heading(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('#') {
        return None;
    }
    let heading = trimmed.trim_start_matches('#').trim();
    if heading.is_empty() {
        return None;
    }
    Some(normalize_markdown_token(heading))
}

fn parse_markdown_table_cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(normalize_markdown_token)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
}

fn is_markdown_table_divider(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return false;
    }
    trimmed.trim_matches('|').split('|').all(|segment| {
        let normalized = segment.trim();
        !normalized.is_empty() && normalized.chars().all(|ch| matches!(ch, '-' | ':' | ' '))
    })
}

fn parse_markdown_front_matter(content: &str) -> HashMap<String, String> {
    let mut lines = content.lines();
    let Some(first_line) = lines.next() else {
        return HashMap::new();
    };
    if first_line.trim() != "---" {
        return HashMap::new();
    }

    let mut front_matter = HashMap::<String, String>::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if trimmed.is_empty() {
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        front_matter.insert(
            normalize_markdown_token(key),
            value
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string(),
        );
    }
    front_matter
}

fn parse_markdown_structure(content: &str) -> ParsedMarkdownStructure {
    let lines = content.lines().collect::<Vec<_>>();
    let front_matter = parse_markdown_front_matter(content);
    let mut headings = HashSet::<String>::new();
    let mut table_headers = Vec::<Vec<String>>::new();

    let mut index = 0usize;
    while index < lines.len() {
        let line = lines[index].trim_end();
        if let Some(heading) = parse_markdown_heading(line) {
            headings.insert(heading);
            index += 1;
            continue;
        }

        if line.contains('|')
            && index + 1 < lines.len()
            && is_markdown_table_divider(lines[index + 1])
        {
            let headers = parse_markdown_table_cells(line);
            if !headers.is_empty() {
                table_headers.push(headers);
            }
            index += 2;
            continue;
        }

        index += 1;
    }

    ParsedMarkdownStructure {
        front_matter,
        headings,
        table_headers,
    }
}

async fn validate_lead_work_handoff_artifacts(output_dir: &Path) -> Result<(), Vec<String>> {
    const RULES: &[LeadArtifactValidationRule] = &[
        LeadArtifactValidationRule {
            file_name: "work-breakdown.md",
            required_artifact_type: "work-breakdown",
            required_headings: &["work breakdown", "scope matrix", "file lock strategy"],
            required_table_header: &["role", "target files", "task", "dod"],
        },
        LeadArtifactValidationRule {
            file_name: "member-handoff.md",
            required_artifact_type: "member-handoff",
            required_headings: &["member handoff", "delegation matrix", "escalation rules"],
            required_table_header: &[
                "to(role)",
                "input files",
                "change instructions",
                "verification",
            ],
        },
        LeadArtifactValidationRule {
            file_name: "verification-plan.md",
            required_artifact_type: "verification-plan",
            required_headings: &["verification plan", "command matrix", "failure handling"],
            required_table_header: &["command", "scope", "expected signal", "owner"],
        },
    ];

    let mut issues = Vec::<String>::new();
    for rule in RULES {
        let artifact_path = output_dir.join(rule.file_name);
        let Ok(content) = fs::read_to_string(&artifact_path).await else {
            issues.push(format!("{} 파일이 없습니다.", rule.file_name));
            continue;
        };
        let parsed = parse_markdown_structure(&content);
        let schema_version = parsed
            .front_matter
            .get("schemaversion")
            .map(|value| value.trim())
            .unwrap_or("");
        if schema_version != LEAD_HANDOFF_SCHEMA_VERSION {
            issues.push(format!(
                "{} front-matter schemaVersion 누락/불일치: expected `{}`",
                rule.file_name, LEAD_HANDOFF_SCHEMA_VERSION
            ));
        }
        let artifact_type = parsed
            .front_matter
            .get("artifacttype")
            .map(|value| value.trim().to_lowercase())
            .unwrap_or_default();
        if artifact_type != rule.required_artifact_type {
            issues.push(format!(
                "{} front-matter artifactType 누락/불일치: expected `{}`",
                rule.file_name, rule.required_artifact_type
            ));
        }
        for heading in rule.required_headings {
            let expected = normalize_markdown_token(heading);
            if !parsed.headings.contains(expected.as_str()) {
                issues.push(format!(
                    "{} 필수 heading 누락: `{}`",
                    rule.file_name, heading
                ));
            }
        }
        let required_header = rule
            .required_table_header
            .iter()
            .map(|value| normalize_markdown_token(value))
            .collect::<Vec<_>>();
        let table_header_exists = parsed
            .table_headers
            .iter()
            .any(|header| header.as_slice() == required_header.as_slice());
        if !table_header_exists {
            issues.push(format!(
                "{} 필수 표 헤더 누락: {}",
                rule.file_name,
                rule.required_table_header.join(" | ")
            ));
        }
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

fn normalize_path_value(raw: &str) -> String {
    raw.trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''))
        .replace('\\', "/")
}

fn normalize_target_scope_patterns(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| normalize_path_value(value))
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.chars().collect::<Vec<_>>();
    let t = text.chars().collect::<Vec<_>>();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;

    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
    }

    for i in 1..=p.len() {
        for j in 1..=t.len() {
            if p[i - 1] == '*' {
                dp[i][j] = dp[i - 1][j] || dp[i][j - 1];
            } else if p[i - 1] == '?' || p[i - 1] == t[j - 1] {
                dp[i][j] = dp[i - 1][j - 1];
            }
        }
    }

    dp[p.len()][t.len()]
}

fn path_matches_target_scope(path: &str, pattern: &str) -> bool {
    let normalized_path = normalize_path_value(path);
    let normalized_pattern = normalize_path_value(pattern)
        .replace("**", "*")
        .trim_end_matches('/')
        .to_string();
    if normalized_pattern.is_empty() {
        return false;
    }

    if !normalized_pattern.contains('*') && !normalized_pattern.contains('?') {
        if normalized_path == normalized_pattern {
            return true;
        }
        return normalized_path.starts_with(&format!("{}/", normalized_pattern));
    }

    wildcard_match(&normalized_pattern, &normalized_path)
}

pub(super) fn collect_out_of_scope_source_paths(
    source_paths: &[String],
    target_patterns: &[String],
) -> Vec<String> {
    let normalized_patterns = normalize_target_scope_patterns(target_patterns);
    if normalized_patterns.is_empty() {
        return Vec::new();
    }

    let mut out_of_scope = source_paths
        .iter()
        .filter(|path| {
            let normalized_path = normalize_path_value(path);
            !normalized_patterns
                .iter()
                .any(|pattern| path_matches_target_scope(&normalized_path, pattern))
        })
        .map(|path| normalize_path_value(path))
        .collect::<Vec<_>>();
    out_of_scope.sort();
    out_of_scope.dedup();
    out_of_scope
}

pub(super) fn compute_target_file_hit_ratio(
    target_patterns: &[String],
    source_paths: &[String],
) -> f64 {
    let normalized_patterns = normalize_target_scope_patterns(target_patterns);
    if normalized_patterns.is_empty() {
        return 1.0;
    }
    if source_paths.is_empty() {
        return 0.0;
    }

    let normalized_sources = source_paths
        .iter()
        .map(|path| normalize_path_value(path))
        .collect::<Vec<_>>();
    let matched = normalized_patterns
        .iter()
        .filter(|pattern| {
            normalized_sources
                .iter()
                .any(|path| path_matches_target_scope(path, pattern))
        })
        .count();
    matched as f64 / normalized_patterns.len() as f64
}

async fn read_git_tracked_files(workdir: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(["ls-files", "--cached"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await;
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(normalize_path_value)
        .collect()
}

fn extract_task_keywords(task: &WorkTask) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let source = format!(
        "{} {} {} {}",
        task.title,
        task.goal.clone().unwrap_or_default(),
        task.dod.join(" "),
        task.target_files.join(" ")
    );

    let mut keywords = Vec::<String>::new();
    for token in source.split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '-') {
        let lowered = token.trim().to_lowercase();
        if lowered.len() < 3 {
            continue;
        }
        if matches!(
            lowered.as_str(),
            "the"
                | "and"
                | "for"
                | "with"
                | "this"
                | "that"
                | "from"
                | "file"
                | "files"
                | "test"
                | "tests"
                | "수정"
                | "구현"
                | "검증"
                | "작업"
                | "파일"
        ) {
            continue;
        }
        if seen.insert(lowered.clone()) {
            keywords.push(lowered);
        }
        if keywords.len() >= 18 {
            break;
        }
    }
    keywords
}

fn line_contains_keywords(line: &str, keywords: &[String]) -> usize {
    if keywords.is_empty() {
        return 0;
    }
    let lowered = line.to_lowercase();
    keywords
        .iter()
        .filter(|keyword| lowered.contains(keyword.as_str()))
        .count()
}

fn detect_symbol_signature(line: &str, ext: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let is_match = match ext {
        "rs" => {
            trimmed.starts_with("fn ")
                || trimmed.starts_with("pub fn ")
                || trimmed.starts_with("async fn ")
                || trimmed.starts_with("pub async fn ")
                || trimmed.starts_with("struct ")
                || trimmed.starts_with("pub struct ")
                || trimmed.starts_with("enum ")
                || trimmed.starts_with("pub enum ")
                || trimmed.starts_with("trait ")
                || trimmed.starts_with("pub trait ")
                || trimmed.starts_with("impl ")
        }
        "ts" | "tsx" | "js" | "jsx" => {
            trimmed.starts_with("function ")
                || trimmed.starts_with("export function ")
                || trimmed.starts_with("const ")
                || trimmed.starts_with("export const ")
                || trimmed.starts_with("class ")
                || trimmed.starts_with("export class ")
                || trimmed.starts_with("interface ")
                || trimmed.starts_with("export interface ")
                || trimmed.starts_with("type ")
                || trimmed.starts_with("export type ")
        }
        "py" => trimmed.starts_with("def ") || trimmed.starts_with("class "),
        _ => false,
    };
    if !is_match {
        return None;
    }

    Some(truncate_with_ellipsis(trimmed, 120))
}

fn render_line_window(
    relative_path: &str,
    label: &str,
    lines: &[&str],
    start: usize,
    end: usize,
) -> String {
    let safe_start = start.min(lines.len());
    let safe_end = end.min(lines.len()).max(safe_start);
    let snippet = lines[safe_start..safe_end]
        .iter()
        .enumerate()
        .map(|(offset, line)| {
            format!(
                "{:>4}: {}",
                safe_start + offset + 1,
                truncate_with_ellipsis(line, 180)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("### {} :: {}\n{}", relative_path, label, snippet)
}

fn extract_symbol_or_keyword_blocks(
    relative_path: &str,
    content: &str,
    keywords: &[String],
    max_blocks: usize,
    max_lines_per_block: usize,
    max_chars: usize,
) -> Vec<String> {
    if max_blocks == 0 || max_lines_per_block == 0 || max_chars == 0 {
        return Vec::new();
    }

    let lines = content.lines().collect::<Vec<_>>();
    if lines.is_empty() {
        return Vec::new();
    }

    let extension = relative_path
        .rsplit('.')
        .next()
        .map(|value| value.to_lowercase())
        .unwrap_or_default();
    let mut symbol_starts = Vec::<(usize, String)>::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some(signature) = detect_symbol_signature(line, extension.as_str()) {
            symbol_starts.push((index, signature));
        }
    }

    let mut blocks = Vec::<String>::new();

    if !symbol_starts.is_empty() {
        let mut scored = Vec::<(usize, usize, usize, String)>::new();
        for (idx, (start, signature)) in symbol_starts.iter().enumerate() {
            let next_start = symbol_starts
                .get(idx + 1)
                .map(|item| item.0)
                .unwrap_or(lines.len());
            let end = (start + max_lines_per_block)
                .min(next_start)
                .min(lines.len());
            let mut score = line_contains_keywords(signature, keywords);
            for line in &lines[*start..(*start + 8).min(end)] {
                score += line_contains_keywords(line, keywords);
            }
            scored.push((*start, end, score, signature.clone()));
        }
        scored.sort_by(|left, right| right.2.cmp(&left.2).then(left.0.cmp(&right.0)));

        let picked = if scored.iter().any(|item| item.2 > 0) {
            scored
                .into_iter()
                .filter(|item| item.2 > 0)
                .take(max_blocks)
                .collect::<Vec<_>>()
        } else {
            scored.into_iter().take(max_blocks).collect::<Vec<_>>()
        };

        for (start, end, _score, signature) in picked {
            blocks.push(render_line_window(
                relative_path,
                &signature,
                &lines,
                start,
                end,
            ));
        }
    } else {
        let keyword_line = lines
            .iter()
            .enumerate()
            .find(|(_, line)| line_contains_keywords(line, keywords) > 0)
            .map(|(index, _)| index)
            .unwrap_or(0);
        let start = keyword_line.saturating_sub(8);
        let end = (start + max_lines_per_block).min(lines.len());
        blocks.push(render_line_window(
            relative_path,
            "context excerpt",
            &lines,
            start,
            end,
        ));
    }

    let mut output = Vec::<String>::new();
    let mut current_chars = 0usize;
    for block in blocks {
        let next_chars = current_chars + block.len();
        if !output.is_empty() && next_chars > max_chars {
            break;
        }
        current_chars = next_chars;
        output.push(block);
    }
    output
}

async fn build_repo_code_context_excerpt(
    workdir: &Path,
    task: &WorkTask,
    max_files: usize,
    max_chars: usize,
) -> Option<String> {
    let patterns = normalize_target_scope_patterns(&task.target_files);
    if patterns.is_empty() || max_files == 0 || max_chars == 0 {
        return None;
    }

    let tracked = read_git_tracked_files(workdir).await;
    if tracked.is_empty() {
        return None;
    }

    let mut selected_paths = tracked
        .into_iter()
        .filter(|path| {
            patterns
                .iter()
                .any(|pattern| path_matches_target_scope(path, pattern))
        })
        .take(max_files)
        .collect::<Vec<_>>();
    selected_paths.sort();
    selected_paths.dedup();
    if selected_paths.is_empty() {
        return None;
    }

    let keywords = extract_task_keywords(task);
    let per_file_char_budget = (max_chars / selected_paths.len().max(1)).max(800);
    let mut blocks = Vec::<String>::new();
    for relative_path in selected_paths {
        let full_path = workdir.join(&relative_path);
        let Ok(content) = fs::read_to_string(&full_path).await else {
            continue;
        };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        let excerpts = extract_symbol_or_keyword_blocks(
            &relative_path,
            trimmed,
            &keywords,
            2,
            36,
            per_file_char_budget,
        );
        if excerpts.is_empty() {
            continue;
        }
        blocks.extend(excerpts);
    }

    if blocks.is_empty() {
        return None;
    }

    Some(truncate_with_ellipsis(&blocks.join("\n\n"), max_chars))
}

/// init_workspace 시 저장된 project-context.json을 우선 사용하고,
/// 없으면 ad-hoc으로 config 파일을 직접 읽어 검증 명령을 추론한다.
async fn infer_default_verification_commands(
    task: &WorkTask,
    workdir: &Path,
) -> VerificationResolution {
    let abs_targets: Vec<PathBuf> = task
        .target_files
        .iter()
        .map(|f| {
            let p = PathBuf::from(f.as_str());
            if p.is_absolute() { p } else { workdir.join(&p) }
        })
        .collect();

    let mut reason_codes = Vec::<VerificationInferenceReasonCode>::new();
    if abs_targets.is_empty() {
        push_reason_code(
            &mut reason_codes,
            VerificationInferenceReasonCode::TargetFilesEmpty,
        );
        return VerificationResolution {
            commands: Vec::new(),
            reason_codes,
        };
    }

    // 1순위: init 시 저장된 project-context.json 활용
    if let Some(ctx) = project_analyzer::load_project_context(workdir).await {
        let commands = ctx.infer_verification_commands(&abs_targets, workdir);
        if !commands.is_empty() {
            return VerificationResolution {
                commands,
                reason_codes,
            };
        }
        push_reason_code(
            &mut reason_codes,
            VerificationInferenceReasonCode::ProjectContextNoMatch,
        );
    } else {
        push_reason_code(
            &mut reason_codes,
            VerificationInferenceReasonCode::ProjectContextMissing,
        );
    }

    // 2순위 (fallback): ad-hoc config 파일 분석
    let mut commands: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut cache = VerificationInferenceCache::default();

    if abs_targets
        .iter()
        .any(|p| p.extension().is_some_and(|e| e == "rs"))
    {
        let (candidate, reason) = infer_cargo_command(workdir, &abs_targets, &mut cache).await;
        if let Some(cmd) = candidate {
            if seen.insert(cmd.clone()) {
                commands.push(cmd);
            }
        } else if let Some(reason) = reason {
            push_reason_code(&mut reason_codes, reason);
        }
    }

    if abs_targets.iter().any(|p| {
        matches!(
            p.extension().and_then(|e| e.to_str()),
            Some("ts" | "tsx" | "js" | "jsx" | "css" | "vue" | "svelte")
        )
    }) {
        let (candidate, reason) = infer_npm_command(workdir, &abs_targets, &mut cache).await;
        if let Some(cmd) = candidate {
            if seen.insert(cmd.clone()) {
                commands.push(cmd);
            }
        } else if let Some(reason) = reason {
            push_reason_code(&mut reason_codes, reason);
        }
    }

    if abs_targets
        .iter()
        .any(|p| p.extension().is_some_and(|e| e == "py"))
    {
        let (candidate, reason) = infer_pytest_command(workdir, &abs_targets, &mut cache).await;
        if let Some(cmd) = candidate {
            if seen.insert(cmd.clone()) {
                commands.push(cmd);
            }
        } else if let Some(reason) = reason {
            push_reason_code(&mut reason_codes, reason);
        }
    }

    if commands.is_empty() && reason_codes.is_empty() {
        push_reason_code(
            &mut reason_codes,
            VerificationInferenceReasonCode::UnsupportedTargetExtensions,
        );
    }

    VerificationResolution {
        commands,
        reason_codes,
    }
}

#[derive(Debug, Default)]
struct VerificationResolution {
    commands: Vec<String>,
    reason_codes: Vec<VerificationInferenceReasonCode>,
}

#[derive(Debug, Default)]
struct VerificationInferenceCache {
    nearest_configs: HashMap<String, Vec<PathBuf>>,
    file_contents: HashMap<PathBuf, Option<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum VerificationInferenceReasonCode {
    TargetFilesEmpty,
    ProjectContextMissing,
    ProjectContextNoMatch,
    RustCargoTomlMissing,
    NodePackageJsonMissing,
    NodePackageJsonParseError,
    NodeScriptsMissing,
    PythonConfigMissing,
    UnsupportedTargetExtensions,
}

impl VerificationInferenceReasonCode {
    fn code(self) -> &'static str {
        match self {
            Self::TargetFilesEmpty => "TargetFilesEmpty",
            Self::ProjectContextMissing => "ProjectContextMissing",
            Self::ProjectContextNoMatch => "ProjectContextNoMatch",
            Self::RustCargoTomlMissing => "RustCargoTomlMissing",
            Self::NodePackageJsonMissing => "NodePackageJsonMissing",
            Self::NodePackageJsonParseError => "NodePackageJsonParseError",
            Self::NodeScriptsMissing => "NodeScriptsMissing",
            Self::PythonConfigMissing => "PythonConfigMissing",
            Self::UnsupportedTargetExtensions => "UnsupportedTargetExtensions",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::TargetFilesEmpty => {
                "targetFiles가 비어 있어 검증 명령을 추론할 수 없습니다. directive 필드를 확인하세요."
            }
            Self::ProjectContextMissing => {
                "project-context.json을 불러오지 못해 fallback 추론으로 전환했습니다."
            }
            Self::ProjectContextNoMatch => {
                "project-context.json에서 targetFiles에 매칭되는 검증 명령을 찾지 못했습니다."
            }
            Self::RustCargoTomlMissing => "Rust 파일 감지됐지만 루트 Cargo.toml을 찾지 못했습니다.",
            Self::NodePackageJsonMissing => {
                "TS/JS 파일 감지됐지만 가까운 package.json을 찾지 못했습니다."
            }
            Self::NodePackageJsonParseError => {
                "package.json JSON 파싱 실패로 npm 검증 명령을 추론하지 못했습니다."
            }
            Self::NodeScriptsMissing => {
                "package.json은 찾았지만 scripts.typecheck/check/test 항목이 없습니다."
            }
            Self::PythonConfigMissing => {
                "Python 파일 감지됐지만 pyproject.toml/pytest.ini/setup.cfg/setup.py를 찾지 못했습니다."
            }
            Self::UnsupportedTargetExtensions => {
                "targetFiles에 대해 지원되는 검증 규칙(.rs/.ts/.js/.py)을 찾지 못했습니다."
            }
        }
    }
}

fn push_reason_code(
    reason_codes: &mut Vec<VerificationInferenceReasonCode>,
    reason: VerificationInferenceReasonCode,
) {
    if !reason_codes.contains(&reason) {
        reason_codes.push(reason);
    }
}

async fn resolve_work_verification_commands(
    task: &WorkTask,
    workdir: &Path,
) -> VerificationResolution {
    if !task.verification_commands.is_empty() {
        let mut commands = Vec::<String>::new();
        let mut seen = HashSet::<String>::new();
        for value in task
            .verification_commands
            .iter()
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(|value| truncate_with_ellipsis(value, 240))
        {
            let key = value.to_lowercase();
            if seen.insert(key) {
                commands.push(value);
            }
        }
        if !commands.is_empty() {
            return VerificationResolution {
                commands,
                reason_codes: Vec::new(),
            };
        }
    }
    infer_default_verification_commands(task, workdir).await
}

/// target 파일에서 위로 올라가며 가장 가까운 Cargo.toml을 찾고,
/// 패키지 이름을 읽어 `cargo test --quiet -p <name>` 명령을 반환한다.
async fn infer_cargo_command(
    workdir: &Path,
    abs_targets: &[PathBuf],
    cache: &mut VerificationInferenceCache,
) -> (Option<String>, Option<VerificationInferenceReasonCode>) {
    let root_cargo = workdir.join("Cargo.toml");
    let Some(root_content) = read_cached_file(cache, &root_cargo).await else {
        return (
            None,
            Some(VerificationInferenceReasonCode::RustCargoTomlMissing),
        );
    };
    let is_workspace = root_content.contains("[workspace]");

    if !is_workspace {
        if let Some(name) = extract_toml_package_name(&root_content) {
            return (Some(format!("cargo test --quiet -p {}", name)), None);
        }
        return (Some("cargo test --quiet".to_string()), None);
    }

    // workspace: target 파일 위로 올라가며 member Cargo.toml 탐색
    let mut found_packages: Vec<String> = Vec::new();
    let cargo_paths =
        find_nearest_config_files_cached(workdir, abs_targets, "Cargo.toml", cache).await;
    for member_cargo in cargo_paths {
        if member_cargo == root_cargo {
            continue;
        }
        let Some(content) = read_cached_file(cache, &member_cargo).await else {
            continue;
        };
        if content.contains("workspace = true") {
            continue;
        }
        if let Some(name) = extract_toml_package_name(&content)
            && !found_packages.contains(&name)
        {
            found_packages.push(name);
        }
    }

    if found_packages.is_empty() {
        (Some("cargo test --quiet --workspace".to_string()), None)
    } else if found_packages.len() == 1 {
        (
            Some(format!("cargo test --quiet -p {}", found_packages[0])),
            None,
        )
    } else {
        (Some("cargo test --quiet --workspace".to_string()), None)
    }
}

/// target 파일에서 위로 올라가며 가장 가까운 package.json을 찾고,
/// scripts 섹션에서 typecheck/test 스크립트를 읽어 npm 명령을 반환한다.
async fn infer_npm_command(
    workdir: &Path,
    abs_targets: &[PathBuf],
    cache: &mut VerificationInferenceCache,
) -> (Option<String>, Option<VerificationInferenceReasonCode>) {
    let pkg_paths =
        find_nearest_config_files_cached(workdir, abs_targets, "package.json", cache).await;
    if pkg_paths.is_empty() {
        return (
            None,
            Some(VerificationInferenceReasonCode::NodePackageJsonMissing),
        );
    }

    let mut parse_error_count = 0usize;
    for pkg_path in &pkg_paths {
        let Some(content) = read_cached_file(cache, pkg_path).await else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&content) else {
            parse_error_count += 1;
            continue;
        };
        let scripts = parsed.get("scripts").and_then(serde_json::Value::as_object);
        let script = ["typecheck", "type-check", "tsc", "check", "test"]
            .iter()
            .find(|name| scripts.is_some_and(|values| values.contains_key(**name)))
            .copied();

        let Some(script_name) = script else { continue };

        let pkg_dir = pkg_path.parent().unwrap_or(workdir);
        let Some(rel) = pkg_dir.strip_prefix(workdir).ok() else {
            continue;
        };
        let rel_str = rel.to_string_lossy();
        return (
            Some(if rel_str.is_empty() {
                format!("npm run {}", script_name)
            } else {
                format!("npm -C {} run {}", rel_str, script_name)
            }),
            None,
        );
    }

    if parse_error_count > 0 {
        return (
            None,
            Some(VerificationInferenceReasonCode::NodePackageJsonParseError),
        );
    }
    (
        None,
        Some(VerificationInferenceReasonCode::NodeScriptsMissing),
    )
}

/// target 파일에서 위로 올라가며 pyproject.toml / pytest.ini 등을 찾고
/// pytest 명령을 반환한다.
async fn infer_pytest_command(
    workdir: &Path,
    abs_targets: &[PathBuf],
    cache: &mut VerificationInferenceCache,
) -> (Option<String>, Option<VerificationInferenceReasonCode>) {
    for config_name in ["pyproject.toml", "pytest.ini", "setup.cfg", "setup.py"] {
        let found =
            find_nearest_config_files_cached(workdir, abs_targets, config_name, cache).await;
        if let Some(cfg_path) = found.into_iter().next() {
            let cfg_dir = cfg_path.parent().unwrap_or(workdir);
            let Some(rel) = cfg_dir.strip_prefix(workdir).ok() else {
                continue;
            };
            let rel_str = rel.to_string_lossy();
            return (
                Some(if rel_str.is_empty() {
                    "python -m pytest --tb=short -q".to_string()
                } else {
                    format!("python -m pytest {} --tb=short -q", rel_str)
                }),
                None,
            );
        }
    }
    (
        None,
        Some(VerificationInferenceReasonCode::PythonConfigMissing),
    )
}

async fn read_cached_file(cache: &mut VerificationInferenceCache, path: &Path) -> Option<String> {
    if let Some(cached) = cache.file_contents.get(path) {
        return cached.clone();
    }

    let loaded = fs::read_to_string(path).await.ok();
    cache
        .file_contents
        .insert(path.to_path_buf(), loaded.clone());
    loaded
}

fn build_config_lookup_cache_key(abs_targets: &[PathBuf], config_name: &str) -> String {
    let mut normalized_targets = abs_targets
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    normalized_targets.sort();
    normalized_targets.dedup();
    format!("{}::{}", config_name, normalized_targets.join("|"))
}

/// target 파일들 각각에서 위로 올라가며 config_name 파일을 탐색한다. workdir 경계를 넘지 않는다.
async fn find_nearest_config_files_cached(
    workdir: &Path,
    abs_targets: &[PathBuf],
    config_name: &str,
    cache: &mut VerificationInferenceCache,
) -> Vec<PathBuf> {
    let cache_key = build_config_lookup_cache_key(abs_targets, config_name);
    if let Some(cached) = cache.nearest_configs.get(&cache_key) {
        return cached.clone();
    }

    let mut result: Vec<PathBuf> = Vec::new();
    let mut seen_dirs: HashSet<PathBuf> = HashSet::new();
    for target in abs_targets {
        let mut dir = match target.parent() {
            Some(p) => p.to_path_buf(),
            None => continue,
        };
        loop {
            if seen_dirs.insert(dir.clone()) {
                let candidate = dir.join(config_name);
                if candidate.exists() {
                    if !result.contains(&candidate) {
                        result.push(candidate);
                    }
                    break;
                }
            }
            if dir == workdir || !dir.starts_with(workdir) {
                break;
            }
            match dir.parent() {
                Some(p) => dir = p.to_path_buf(),
                None => break,
            }
        }
    }
    cache.nearest_configs.insert(cache_key, result.clone());
    result
}

/// Cargo.toml에서 [package] 섹션의 name 필드를 추출한다.
fn extract_toml_package_name(content: &str) -> Option<String> {
    let mut in_package = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[package]" {
            in_package = true;
            continue;
        }
        if trimmed.starts_with('[') {
            in_package = false;
            continue;
        }
        if in_package {
            if let Some(rest) = trimmed.strip_prefix("name") {
                if let Some(rest) = rest.trim().strip_prefix('=') {
                    let name = rest.trim().trim_matches('"').trim_matches('\'').trim();
                    if !name.is_empty() {
                        return Some(name.to_string());
                    }
                }
            }
        }
    }
    None
}

pub(super) async fn run_work_verification_commands(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir_string: &str,
    selected_agent: &RuntimeUserAgent,
    request_id: &str,
    execution_root: &Path,
    task: &WorkTask,
    timeout_ms: u64,
) -> Result<(), String> {
    let verification_resolution = resolve_work_verification_commands(task, execution_root).await;
    let verification_commands = verification_resolution.commands;
    if verification_commands.is_empty() {
        let detail = if verification_resolution.reason_codes.is_empty() {
            "검증 명령을 확인할 수 없습니다.".to_string()
        } else {
            let reason_codes = verification_resolution
                .reason_codes
                .iter()
                .map(|reason| reason.code())
                .collect::<Vec<_>>()
                .join(",");
            let reason_messages = verification_resolution
                .reason_codes
                .iter()
                .map(|reason| reason.message())
                .collect::<Vec<_>>()
                .join(" | ");
            format!(
                "검증 명령을 확인할 수 없습니다. reasonCodes=[{}] 원인: {}",
                reason_codes, reason_messages
            )
        };
        return Err(tagged_failure(
            RuntimeFailureKind::VerificationCommandMissing,
            &detail,
        ));
    }

    for command in verification_commands {
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            &selected_agent.id,
            request_id,
            "system",
            format!("검증 실행 시작: {}", command),
        );

        let child = Command::new("/bin/sh")
            .arg("-lc")
            .arg(&command)
            .current_dir(execution_root)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let Ok(child) = child else {
            return Err(tagged_failure(
                RuntimeFailureKind::VerificationCommandSpawnFailed,
                format!("검증 명령 실행 준비 실패: {}", command).as_str(),
            ));
        };

        let timeout_limit = timeout_ms.min(15 * 60 * 1000).max(30_000);
        let output = tokio::time::timeout(
            std::time::Duration::from_millis(timeout_limit),
            child.wait_with_output(),
        )
        .await;
        let Ok(output) = output else {
            return Err(tagged_failure(
                RuntimeFailureKind::VerificationCommandTimeout,
                format!("검증 타임아웃: {}", command).as_str(),
            ));
        };
        let Ok(output) = output else {
            return Err(tagged_failure(
                RuntimeFailureKind::VerificationCommandFailed,
                format!("검증 명령 실행 실패: {}", command).as_str(),
            ));
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = truncate_with_ellipsis(stderr.trim(), 240);
            return Err(tagged_failure(
                RuntimeFailureKind::VerificationCommandFailed,
                format!("command=`{}` detail={}", command, detail).as_str(),
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stdout_summary = truncate_with_ellipsis(stdout.trim(), 180);
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            &selected_agent.id,
            request_id,
            "system",
            format!("검증 통과: {} ({})", command, stdout_summary),
        );
    }

    Ok(())
}

fn build_retry_context(reason: &str, failure_kind: RuntimeFailureKind) -> String {
    let mut reason_codes = parse_reason_codes(reason);
    if reason_codes.is_empty() {
        reason_codes.push(failure_kind.as_str().to_string());
    }
    format!(
        "failureKind={}\nreasonCodes=[{}]\nreason={}\nretryGuide={}",
        failure_kind.as_str(),
        reason_codes.join(","),
        truncate_with_ellipsis(reason, 320),
        failure_kind.retry_guide()
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContextDegradedReasonCode {
    RagContextMissing,
    CodeContextMissing,
    PlanContextMissing,
    ProjectContextMissing,
}

impl ContextDegradedReasonCode {
    fn as_str(self) -> &'static str {
        match self {
            Self::RagContextMissing => "RagContextMissing",
            Self::CodeContextMissing => "CodeContextMissing",
            Self::PlanContextMissing => "PlanContextMissing",
            Self::ProjectContextMissing => "ProjectContextMissing",
        }
    }
}

#[derive(Debug, Clone)]
struct ContextLoadDiagnostic {
    code: ContextDegradedReasonCode,
    message: String,
}

impl ContextLoadDiagnostic {
    fn new(code: ContextDegradedReasonCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

fn derive_context_failure_kind(context_reason_codes: &[String]) -> Option<&'static str> {
    if context_reason_codes
        .iter()
        .any(|value| value == ContextDegradedReasonCode::RagContextMissing.as_str())
    {
        Some(RuntimeFailureKind::RagContextMissing.as_str())
    } else {
        None
    }
}

fn build_context_load_diagnostics(
    stage: &str,
    task: &WorkTask,
    rag_excerpt: Option<&str>,
    code_context_excerpt: Option<&str>,
    plan_context: Option<&str>,
    project_context_summary: Option<&str>,
) -> Vec<ContextLoadDiagnostic> {
    let mut diagnostics = Vec::<ContextLoadDiagnostic>::new();
    if rag_excerpt
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_none()
    {
        diagnostics.push(ContextLoadDiagnostic::new(
            ContextDegradedReasonCode::RagContextMissing,
            "RAG context excerpt 누락: role/stage 검색 결과가 없거나 로드에 실패했습니다.",
        ));
    }
    if !task.target_files.is_empty()
        && code_context_excerpt
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none()
    {
        diagnostics.push(ContextLoadDiagnostic::new(
            ContextDegradedReasonCode::CodeContextMissing,
            "Repository code excerpt 누락: targetFiles 경로 매칭 또는 파일 읽기에 실패했습니다.",
        ));
    }
    if (stage == "WORK" || stage == "REVIEW")
        && plan_context
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none()
    {
        diagnostics.push(ContextLoadDiagnostic::new(
            ContextDegradedReasonCode::PlanContextMissing,
            "PLAN context 누락: .agentCompany/work/<workId>/plan/*/execution-plan.md 또는 chief-brief.md를 찾지 못했습니다.",
        ));
    }
    if project_context_summary
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_none()
    {
        diagnostics.push(ContextLoadDiagnostic::new(
            ContextDegradedReasonCode::ProjectContextMissing,
            "project-context.json 누락: init_workspace 프로젝트 분석 결과를 읽지 못했습니다.",
        ));
    }
    diagnostics
}

fn context_recovery_locks() -> &'static Mutex<HashMap<String, Arc<Mutex<()>>>> {
    CONTEXT_RECOVERY_LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn context_recovery_last_attempts() -> &'static Mutex<HashMap<String, i64>> {
    CONTEXT_RECOVERY_LAST_ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn acquire_context_recovery_lock(workdir: &str) -> tokio::sync::OwnedMutexGuard<()> {
    let lock = {
        let mut locks = context_recovery_locks().lock().await;
        locks
            .entry(workdir.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    };
    lock.lock_owned().await
}

async fn should_attempt_context_recovery(
    workdir: &str,
    code: ContextDegradedReasonCode,
) -> (bool, i64) {
    let now_ts = chrono::Utc::now().timestamp();
    let key = format!("{}::{}", workdir, code.as_str());
    let mut attempts = context_recovery_last_attempts().lock().await;
    if let Some(last_attempt_ts) = attempts.get(&key) {
        let elapsed = now_ts.saturating_sub(*last_attempt_ts);
        if elapsed < CONTEXT_RECOVERY_COOLDOWN_SECONDS {
            return (false, CONTEXT_RECOVERY_COOLDOWN_SECONDS - elapsed);
        }
    }
    attempts.insert(key, now_ts);
    (true, 0)
}

fn missing_task_structured_fields(task: &WorkTask) -> Vec<&'static str> {
    let mut missing = Vec::<&'static str>::new();
    if task
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_none()
    {
        missing.push("goal");
    }
    if task.target_files.is_empty() {
        missing.push("targetFiles");
    }
    if task.verification_commands.is_empty() {
        missing.push("verificationCommands");
    }
    if task.non_goals.is_empty() {
        missing.push("nonGoals");
    }
    missing
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn execute_auto_stage_command(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    execution_state: &Arc<Mutex<super::RuntimeExecutionState>>,
    paths: &RuntimePaths,
    workdir: &Path,
    rag_engine_root: Option<&PathBuf>,
    execution_workdir: Option<&Path>,
    active_task: &WorkTask,
    stage: &str,
    selected_agent: &RuntimeUserAgent,
    operating_mode: &str,
    policy_hash: &str,
    execution_settings: &RuntimeExecutionSettings,
    metrics_max_entries: usize,
    work_target_file_hit_ratio_threshold: f64,
    enforce_work_change: bool,
    log_tail_path: Option<PathBuf>,
) -> super::CommandExecutionOutcome {
    let workdir_path = execution_workdir.unwrap_or(workdir).to_path_buf();
    let workdir_string = workdir.to_string_lossy().to_string();
    let stage_started_at = std::time::Instant::now();

    let missing_fields = missing_task_structured_fields(active_task);
    if !missing_fields.is_empty() {
        let reason = tagged_failure(
            RuntimeFailureKind::DirectiveFieldMissing,
            format!("필수 structured fields 누락: {}", missing_fields.join(", ")).as_str(),
        );
        return super::CommandExecutionOutcome::failed(reason);
    }

    // --- One-time setup (before any attempt) ---
    let init_request_id = format!("auto-init-{}", uuid::Uuid::new_v4());

    let provider_binary = match super::resolve_provider_binary(&selected_agent.r#type) {
        Ok(value) => value,
        Err(error) => {
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                &init_request_id,
                "stderr",
                format!("자동 실행 provider 결정 실패: {}", error),
            );
            return super::CommandExecutionOutcome::failed(tagged_failure(
                RuntimeFailureKind::Unknown,
                format!("자동 실행 provider 결정 실패: {}", error).as_str(),
            ));
        }
    };

    if !super::is_binary_installed(&provider_binary) {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &init_request_id,
            "stderr",
            format!(
                "자동 실행 건너뜀: `{}` CLI가 설치되어 있지 않습니다.",
                provider_binary
            ),
        );
        return super::CommandExecutionOutcome::failed(tagged_failure(
            RuntimeFailureKind::Unknown,
            format!(
                "자동 실행 불가: `{}` CLI가 설치되어 있지 않습니다.",
                provider_binary
            )
            .as_str(),
        ));
    }

    // 이번 스테이지 산출물을 저장할 디렉터리를 미리 생성한다.
    let work_output_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(&active_task.work_id)
        .join(stage.to_lowercase())
        .join(&selected_agent.id);
    let _ = tokio::fs::create_dir_all(&work_output_dir).await;
    let output_dir_str = work_output_dir.to_string_lossy().to_string();

    let mut rag_excerpt = super::rag_context::search_rag_context_excerpt(
        rag_engine_root,
        workdir,
        &paths.company_dir,
        stage,
        selected_agent.org_level.as_str(),
        active_task,
    )
    .await;

    // Read PLAN stage context for WORK/REVIEW stages (SOLO_EXECUTE has no prior PLAN output)
    let plan_context = if stage == "WORK" || stage == "REVIEW" {
        read_plan_stage_context(workdir, &active_task.work_id, selected_agent).await
    } else {
        None
    };

    // Phase 48: WORK 단계에서 parsed-plan.json의 target_files/verification을 plan_context에 보강
    let plan_context = if stage == "WORK" {
        let supplement = load_parsed_plan_supplement(workdir, &active_task.work_id).await;
        match (plan_context, supplement) {
            (Some(pc), Some(ps)) => Some(format!("{}\n\n{}", pc, ps)),
            (Some(pc), None) => Some(pc),
            (None, Some(ps)) => Some(ps),
            (None, None) => None,
        }
    } else {
        plan_context
    };

    // Phase 53: worker 에이전트는 chief-brief.md를 plan_context 앞에 prepend한다.
    // orchestrator 본인은 이미 plan_context가 자기 산출물이므로 제외한다.
    let plan_context = if stage == "WORK" && selected_agent.org_level != "orchestrator" && selected_agent.org_level != "chief" {
        let chief_brief = load_chief_brief_for_subordinate(workdir, &active_task.work_id).await;
        match (chief_brief, plan_context) {
            (Some(brief), Some(pc)) => Some(format!("{}\n\n---\n\n{}", brief, pc)),
            (Some(brief), None) => Some(brief),
            (None, pc) => pc,
        }
    } else {
        plan_context
    };

    // Phase R5: 불확실성 영역 경고 로드 (WORK/SOLO_EXECUTE)
    let uncertainty_warning_str: Option<String> = if stage == "WORK" || stage == "SOLO_EXECUTE" {
        load_uncertainty_warning(workdir, &active_task.work_id).await
    } else {
        None
    };

    // Layer 4: 프롬프트 진화 genome modifier 로드
    let evo_modifiers_str: Option<String> = load_evo_modifiers(workdir, &active_task.work_id).await;

    // Phase 34: WORK/SOLO_EXECUTE 단계는 더 많은 파일·글자를 허용해 코드 컨텍스트를 강화
    let (code_ctx_max_files, code_ctx_max_chars) = if stage == "WORK" || stage == "SOLO_EXECUTE" {
        (5, 8_000)
    } else {
        (3, 5_000)
    };
    let mut code_context_excerpt = build_repo_code_context_excerpt(
        &workdir_path,
        active_task,
        code_ctx_max_files,
        code_ctx_max_chars,
    )
    .await;

    // Phase 34: WORK/SOLO_EXECUTE 단계에서 code_context가 빈약하면 target_files 내용을 직접 보충
    if (stage == "WORK" || stage == "SOLO_EXECUTE") && active_task.target_files.len() > 0 {
        let ctx_len = code_context_excerpt
            .as_deref()
            .map(|s| s.len())
            .unwrap_or(0);
        if ctx_len < 1_000 {
            let mut direct_blocks: Vec<String> = Vec::new();
            for target_file in active_task.target_files.iter().take(2) {
                let target_path = if std::path::Path::new(target_file.as_str()).is_absolute() {
                    std::path::PathBuf::from(target_file.as_str())
                } else {
                    workdir_path.join(target_file.as_str())
                };
                if let Ok(content) = tokio::fs::read_to_string(&target_path).await {
                    let trimmed = content.trim();
                    if !trimmed.is_empty() {
                        let excerpt = truncate_with_ellipsis(trimmed, 2_000);
                        direct_blocks.push(format!("[{}]\n```\n{}\n```", target_file, excerpt));
                    }
                }
            }
            if !direct_blocks.is_empty() {
                let direct_ctx = direct_blocks.join("\n\n");
                code_context_excerpt = Some(match code_context_excerpt {
                    Some(existing) => format!("{}\n\n[직접 참조]\n{}", existing, direct_ctx),
                    None => format!("[직접 참조]\n{}", direct_ctx),
                });
            }
        }
    }

    // Phase 23: REVIEW Smart Augmentation — 변경 파일 diff를 code_context에 자동 주입
    if stage == "REVIEW" {
        if let Some(diff_ctx) = read_review_diff_context(&workdir_path, 2_500).await {
            let augmented = match code_context_excerpt {
                Some(ref existing) => {
                    format!("[변경 파일 Diff (HEAD~1)]\n{}\n\n{}", diff_ctx, existing)
                }
                None => format!("[변경 파일 Diff (HEAD~1)]\n{}", diff_ctx),
            };
            code_context_excerpt = Some(truncate_with_ellipsis(&augmented, 6_500).to_string());
        }
    }

    // Phase 46: Orchestrator PLAN/SOLO_EXECUTE 단계 agentic context boost (git log + 과거 플랜 패턴)
    let agentic_plan_ctx: Option<String> = if (stage == "PLAN" || stage == "SOLO_EXECUTE")
        && (selected_agent.org_level == "orchestrator" || selected_agent.org_level == "chief")
    {
        build_agentic_plan_context(workdir, active_task).await
    } else {
        None
    };

    // PLAN/SOLO_EXECUTE 단계에서 최근 에피소드 insights를 로드해 학습 루프를 닫는다.
    let past_insights_str: Option<String> = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        let recent = super::experience_store::load_recent_episodes(workdir, 3).await;
        format_past_insights_block(&recent)
    } else {
        None
    };

    // PLAN/SOLO_EXECUTE 단계에서 같은 directive의 과거 실행 이력을 로드한다 (Phase 6).
    let directive_history_str: Option<String> = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        if let Some(directive_id) = active_task.directive_id.as_deref() {
            let hist =
                super::experience_store::load_episodes_by_directive(workdir, directive_id, 3).await;
            format_directive_history_block(&hist)
        } else {
            None
        }
    } else {
        None
    };

    // REVIEW 단계에서 같은 directive의 과거 실패 패턴 기반 체크리스트 주입 (Phase 11).
    // Phase 35: PLAN에서 추출한 DoD 항목도 함께 주입
    let review_checklist_str: Option<String> = if stage == "REVIEW" {
        let failure_checklist = if let Some(directive_id) = active_task.directive_id.as_deref() {
            let failed = super::experience_store::load_failed_episodes_by_directive(
                workdir,
                directive_id,
                5,
            )
            .await;
            format_review_checklist_block(&failed)
        } else {
            None
        };

        // Phase 35: PLAN 단계에서 저장된 DoD 항목 로드
        let dod_checklist = load_dod_from_plan(workdir, &active_task.work_id).await;

        match (failure_checklist, dod_checklist) {
            (Some(fc), Some(dc)) => Some(format!("{}\n\n{}", fc, dc)),
            (Some(fc), None) => Some(fc),
            (None, Some(dc)) => Some(dc),
            (None, None) => None,
        }
    } else {
        None
    };

    // WORK/SOLO_EXECUTE 단계에서 같은 directive의 과거 실패 에피소드에서 failure_kind를 추출해 경보 주입 (Phase 8).
    let failure_hints_str: Option<String> = if stage == "WORK" || stage == "SOLO_EXECUTE" {
        if let Some(directive_id) = active_task.directive_id.as_deref() {
            let failed = super::experience_store::load_failed_episodes_by_directive(
                workdir,
                directive_id,
                3,
            )
            .await;
            format_failure_hints_block(&failed)
        } else {
            None
        }
    } else {
        None
    };

    // Phase 14: PLAN/SOLO_EXECUTE 단계에서 학습된 검증 명령어 주입
    let learned_verifications_str: Option<String> = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        let cmds = super::experience_store::load_learned_verifications(workdir).await;
        format_learned_verifications_block(&cmds)
    } else {
        None
    };

    // Phase 15: PLAN/SOLO_EXECUTE 단계에서 유사 directive 과거 교훈 주입
    let cross_directive_str: Option<String> = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        let similar = super::experience_store::find_similar_directive_episodes(
            workdir,
            &active_task.title,
            active_task.directive_id.as_deref(),
            3,
        )
        .await;
        format_cross_directive_block(&similar)
    } else {
        None
    };

    // Phase 36: PLAN 복잡도 기반 워크스트림 구조 힌트
    let workstream_template_str: Option<String> = if stage == "PLAN" {
        build_workstream_complexity_block(active_task)
    } else {
        None
    };

    // Phase 37: REVIEW diff stat 전용 블록
    let diff_stat_str: Option<String> = if stage == "REVIEW" {
        read_diff_stat_summary(&workdir_path).await
    } else {
        None
    };

    // Phase R3: REVIEW Deep Analysis — 리뷰 전 계획-구현 gap 분석
    let review_checklist_str = if stage == "REVIEW" {
        // plan_context와 diff_content를 사용해 사전 분석 수행
        let diff_for_analysis = diff_stat_str
            .as_deref()
            .unwrap_or("");
        let plan_for_analysis = plan_context
            .as_deref()
            .unwrap_or("");

        let pre_analysis = super::reasoning_engine::execute_review_pre_analysis(
            plan_for_analysis,
            diff_for_analysis,
            active_task,
            code_context_excerpt.as_deref(),
            execution_settings,
        )
        .await;

        if let Some(ref analysis) = pre_analysis {
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                &init_request_id,
                "system",
                format!(
                    "[Phase R3] REVIEW 사전 분석 완료: coverage={}%, risks={}, provider={}",
                    analysis.plan_coverage_pct,
                    analysis.risk_items.len(),
                    analysis.provider_used,
                ),
            );
        }

        // 기존 review_checklist에 R3 분석 결과를 합산
        let r3_block = pre_analysis
            .as_ref()
            .map(super::reasoning_engine::format_review_pre_analysis_block);

        match (review_checklist_str, r3_block) {
            (Some(existing), Some(r3)) => Some(format!("{}\n\n{}", existing, r3)),
            (Some(existing), None) => Some(existing),
            (None, Some(r3)) => Some(r3),
            (None, None) => None,
        }
    } else {
        review_checklist_str
    };

    // 프로젝트 구조 컨텍스트 (init 시 저장된 project-context.json)
    let mut project_context_summary = project_analyzer::load_project_context(&workdir_path)
        .await
        .map(|ctx| ctx.to_prompt_summary());
    let mut context_load_diagnostics = build_context_load_diagnostics(
        stage,
        active_task,
        rag_excerpt.as_deref(),
        code_context_excerpt.as_deref(),
        plan_context.as_deref(),
        project_context_summary.as_deref(),
    );
    let initial_context_reason_codes = context_load_diagnostics
        .iter()
        .map(|item| item.code.as_str().to_string())
        .collect::<Vec<_>>();

    let mut recovery_actions = Vec::<String>::new();
    let mut recovered_codes = Vec::<String>::new();
    let mut rag_reindex_attempted = false;
    let needs_recovery = context_load_diagnostics.iter().any(|item| {
        matches!(
            item.code,
            ContextDegradedReasonCode::RagContextMissing
                | ContextDegradedReasonCode::ProjectContextMissing
        )
    });
    let _recovery_guard = if needs_recovery {
        Some(acquire_context_recovery_lock(&workdir_string).await)
    } else {
        None
    };
    if context_load_diagnostics
        .iter()
        .any(|item| item.code == ContextDegradedReasonCode::RagContextMissing)
    {
        let (should_attempt, cooldown_remaining) = should_attempt_context_recovery(
            &workdir_string,
            ContextDegradedReasonCode::RagContextMissing,
        )
        .await;
        if !should_attempt {
            recovery_actions.push(format!(
                "RAG reindex cooldown {}s 감지: RagContextMissing 자동복구 정책으로 이번 실행에서 1회 강제 재시도",
                cooldown_remaining
            ));
        }
        rag_reindex_attempted = true;
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &init_request_id,
            "system",
            "컨텍스트 자동 복구: RAG 인덱스 재생성 후 1회 재조회합니다.".to_string(),
        );
        match super::rag_context::reindex_rag_knowledge_base(
            rag_engine_root,
            workdir,
            &paths.company_dir,
        )
        .await
        {
            Ok(summary) => {
                recovery_actions.push(format!(
                    "RAG reindex 성공: {}",
                    truncate_with_ellipsis(&summary, 200)
                ));
                rag_excerpt = super::rag_context::search_rag_context_excerpt(
                    rag_engine_root,
                    workdir,
                    &paths.company_dir,
                    stage,
                    selected_agent.org_level.as_str(),
                    active_task,
                )
                .await;
                if rag_excerpt
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_some()
                {
                    recovered_codes.push(
                        ContextDegradedReasonCode::RagContextMissing
                            .as_str()
                            .to_string(),
                    );
                }
            }
            Err(err) => {
                recovery_actions.push(format!(
                    "RAG reindex 실패: {}",
                    truncate_with_ellipsis(err.as_str(), 200)
                ));
            }
        }
    }
    if context_load_diagnostics
        .iter()
        .any(|item| item.code == ContextDegradedReasonCode::ProjectContextMissing)
    {
        let (should_attempt, cooldown_remaining) = should_attempt_context_recovery(
            &workdir_string,
            ContextDegradedReasonCode::ProjectContextMissing,
        )
        .await;
        if !should_attempt {
            recovery_actions.push(format!(
                "project-context 재분석 생략(cooldown {}s 남음)",
                cooldown_remaining
            ));
        } else {
            let analyzed = project_analyzer::analyze_project(&workdir_path).await;
            match project_analyzer::save_project_context(&workdir_path, &analyzed).await {
                Ok(()) => {
                    project_context_summary = Some(analyzed.to_prompt_summary());
                    recovered_codes.push(
                        ContextDegradedReasonCode::ProjectContextMissing
                            .as_str()
                            .to_string(),
                    );
                    recovery_actions
                        .push("project-context.json 재분석/저장을 완료했습니다.".to_string());
                }
                Err(err) => {
                    recovery_actions.push(format!(
                        "project-context 재분석 실패: {}",
                        truncate_with_ellipsis(err.to_string().as_str(), 200)
                    ));
                }
            }
        }
    }
    if !recovery_actions.is_empty() {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &init_request_id,
            "system",
            format!("컨텍스트 자동 복구 결과: {}", recovery_actions.join(" | ")),
        );
        let _ = super::reporting::append_metrics_event(
            paths,
            json!({
                "eventType": "context.recovery",
                "timestamp": chrono::Utc::now().to_rfc3339(),
                "workdir": workdir_string.as_str(),
                "workId": active_task.work_id.as_str(),
                "stage": stage,
                "agent": selected_agent.id.as_str(),
                "orgLevel": selected_agent.org_level.as_str(),
                "reasonCodes": initial_context_reason_codes.clone(),
                "ragReindexAttempted": rag_reindex_attempted,
                "actions": recovery_actions.clone(),
                "recoveredReasonCodes": recovered_codes.clone(),
            }),
            metrics_max_entries,
        )
        .await;
    }
    context_load_diagnostics = build_context_load_diagnostics(
        stage,
        active_task,
        rag_excerpt.as_deref(),
        code_context_excerpt.as_deref(),
        plan_context.as_deref(),
        project_context_summary.as_deref(),
    );
    let context_reason_codes = context_load_diagnostics
        .iter()
        .map(|item| item.code.as_str().to_string())
        .collect::<Vec<_>>();
    let context_failure_kind =
        derive_context_failure_kind(&context_reason_codes).map(str::to_string);
    let rag_context_missing_after_recovery = context_reason_codes
        .iter()
        .any(|value| value == ContextDegradedReasonCode::RagContextMissing.as_str());
    let context_messages = context_load_diagnostics
        .iter()
        .map(|item| item.message.clone())
        .collect::<Vec<_>>();
    let context_diagnostics_prompt = if context_messages.is_empty() {
        None
    } else {
        Some(format!("- {}", context_messages.join("\n- ")))
    };
    if !context_messages.is_empty() {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &init_request_id,
            "system",
            format!(
                "컨텍스트 일부 누락(degraded mode): {}",
                context_messages.join(" | ")
            ),
        );
        let _ = super::reporting::append_metrics_event(
            paths,
            json!({
                "eventType": "context.degraded",
                "timestamp": chrono::Utc::now().to_rfc3339(),
                "workdir": workdir_string.as_str(),
                "workId": active_task.work_id.as_str(),
                "stage": stage,
                "agent": selected_agent.id.as_str(),
                "orgLevel": selected_agent.org_level.as_str(),
                "reasonCode": context_reason_codes.first().cloned(),
                "reasonCodes": context_reason_codes.clone(),
                "failureKind": context_failure_kind.clone(),
                "reasons": context_messages.clone(),
            }),
            metrics_max_entries,
        )
        .await;
    }
    if rag_context_missing_after_recovery {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &init_request_id,
            "system",
            "RagContextMissing 지속 감지: 재인덱싱 후에도 context가 비어 있어 stage 자동실행 재시도를 1회 추가합니다."
                .to_string(),
        );
    }

    // Phase R1: Deep Reasoning Pre-Pass (PLAN/SOLO_EXECUTE only)
    let reasoning_result = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        super::reasoning_engine::execute_reasoning_pre_pass(
            active_task,
            selected_agent,
            stage,
            project_context_summary.as_deref(),
            rag_excerpt.as_deref(),
            code_context_excerpt.as_deref(),
            past_insights_str.as_deref(),
            directive_history_str.as_deref(),
            execution_settings,
        )
        .await
    } else {
        None
    };
    if let Some(ref result) = reasoning_result {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &init_request_id,
            "system",
            format!(
                "[Phase R1] 사전 추론 완료: confidence={}/100, provider={}, risks={}",
                result.confidence_score,
                result.provider_used,
                result.key_risks.len(),
            ),
        );
    }
    let reasoning_pre_pass_str = reasoning_result.as_ref().map(|r| r.reasoning_document.as_str());

    let pre_worktree_snapshot = {
        if let Some(paths) = read_git_changed_paths(&workdir_path).await {
            let fingerprints = read_git_changed_path_fingerprints(&workdir_path, &paths).await;
            Some((paths, fingerprints))
        } else {
            None
        }
    };
    let is_work_like = stage == "WORK" || stage == "SOLO_EXECUTE";
    let pre_output_artifact_snapshot = if is_work_like && enforce_work_change {
        Some(read_work_output_artifact_fingerprints(&workdir_path, &active_task.work_id).await)
    } else {
        None
    };
    let pre_git_branch = read_git_current_branch(&workdir_path).await;
    // Phase 32: COMPOUND/SOLO_EXECUTE 단계에서도 커밋 전후 비교를 위해 pre_head_commit 캡처
    let pre_head_commit = if (is_work_like && enforce_work_change) || stage == "COMPOUND" {
        read_git_head_commit(&workdir_path).await
    } else {
        None
    };

    let base_timeout_ms = super::resolve_cli_timeout_ms(execution_settings);
    // Phase 51: WORK/SOLO_EXECUTE 단계에서 PLAN 신뢰도 기반 타임아웃 조정
    let timeout_ms = if is_work_like {
        adjust_timeout_for_confidence(base_timeout_ms, workdir, &active_task.work_id).await
    } else {
        base_timeout_ms
    };
    let risk_level = super::normalize_task_risk(active_task);
    let stdout_capture_path = work_output_dir.join(RUNTIME_STDOUT_CAPTURE_FILE);

    // --- Retry loop: PLAN도 1회 재시도 허용, WORK+enforce는 3회 ---
    // RagContextMissing이 복구되지 않으면 재인덱싱 이후 1회 추가 재시도한다.
    // Phase 12: PLAN 단계는 directive 과거 실패 횟수에 따라 동적으로 시도 횟수를 늘린다.
    let adaptive_plan_base: u32 = if stage == "PLAN" {
        let past_failure_count = if let Some(directive_id) = active_task.directive_id.as_deref() {
            super::experience_store::load_failed_episodes_by_directive(workdir, directive_id, 20)
                .await
                .len()
        } else {
            0
        };
        super::experience_store::compute_adaptive_plan_attempts(past_failure_count, 2)
    } else {
        2 // PLAN이 아닌 경우 이 값은 사용되지 않음
    };
    let base_attempts: u32 = match stage {
        "WORK" if enforce_work_change => 3,
        "SOLO_EXECUTE" => 3, // Solo는 WORK와 동일하게 3회 시도
        "PLAN" => adaptive_plan_base,
        "COMPOUND" => 2, // Phase 32: COMPOUND는 커밋 미생성 시 1회 재시도 허용
        _ => 1,
    };
    let max_attempts = base_attempts + u32::from(rag_context_missing_after_recovery);
    let mut retry_context: Option<String> = None;
    let mut last_outcome =
        super::CommandExecutionOutcome::failed("자동 실행이 시작되지 않았습니다.".to_string());

    // Phase 20: WORK/SOLO_EXECUTE Context Scoring — 착수 전 컨텍스트 품질 점수를 계산해 로깅
    if is_work_like {
        let ctx_score = score_work_context(
            rag_excerpt.as_deref(),
            plan_context.as_deref(),
            code_context_excerpt.as_deref(),
        );
        let rag_pts: u32 = if rag_excerpt.is_some() { 30 } else { 0 };
        let plan_pts: u32 = if plan_context.is_some() { 40 } else { 0 };
        let code_pts: u32 = if code_context_excerpt.is_some() {
            30
        } else {
            0
        };
        let score_msg = format!(
            "WORK 컨텍스트 품질: score={}/100 (RAG+{} plan+{} code+{})",
            ctx_score, rag_pts, plan_pts, code_pts
        );
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-context-scorer",
            "system",
            score_msg,
        );
        if ctx_score < 40 {
            // 컨텍스트가 부족한 경우 초기 retry_context에 경고 삽입
            let warning = format!(
                "컨텍스트 품질 경고 (score={}/100): RAG 검색 결과와 PLAN 산출물이 부족합니다. \
                 git ls-files로 파일 목록을 직접 확인하고 targetFiles 경로를 명시적으로 검증하세요.",
                ctx_score
            );
            retry_context = Some(warning);
        }
    }

    // Phase 41: WORK/SOLO_EXECUTE 착수 전 target_files 경로 실존 검증
    if is_work_like && !active_task.target_files.is_empty() {
        let git_ls_out = Command::new("git")
            .args(["ls-files"])
            .current_dir(&workdir_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .await;
        let tracked_files: std::collections::HashSet<String> = git_ls_out
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .collect()
            })
            .unwrap_or_default();

        let mut missing_paths: Vec<String> = Vec::new();
        for target in &active_task.target_files {
            let target_path = if std::path::Path::new(target.as_str()).is_absolute() {
                std::path::PathBuf::from(target.as_str())
            } else {
                workdir_path.join(target.as_str())
            };
            let in_git = tracked_files.contains(target.as_str());
            let on_disk = target_path.exists();
            if !in_git && !on_disk {
                missing_paths.push(target.clone());
            }
        }

        if !missing_paths.is_empty() {
            let missing_summary = missing_paths
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let warning = format!(
                "[Phase 41] targetFiles 경로 검증 경고: 다음 경로가 git ls-files에도 디스크에도 없습니다 → {}. \
                git ls-files로 실제 경로를 재확인하거나 새 파일이면 경로가 정확한지 검증 후 작성하세요.",
                missing_summary
            );
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-path-validator",
                "system",
                warning.clone(),
            );
            // retry_context에 경고 추가 (기존 컨텍스트가 없으면 새로 설정)
            retry_context = Some(match retry_context.take() {
                Some(existing) => format!("{}\n\n{}", warning, existing),
                None => warning,
            });
        }
    }

    // Phase 58: WORK/SOLO_EXECUTE 단계 첫 시도 전 이전 실행 스냅샷을 로드한다.
    // 재시도 시 이전 실행의 stdout 내용을 프롬프트에 주입해 컨텍스트를 보강한다.
    let initial_snapshot_context: Option<String> = if is_work_like {
        load_last_work_snapshot(workdir, &active_task.work_id).await
    } else {
        None
    };
    let mut snapshot_context_str: Option<String> = initial_snapshot_context;

    'attempt_loop: for attempt in 0..max_attempts {
        if attempt > 0 {
            let reason = retry_context.as_deref().unwrap_or("알 수 없는 오류");
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                &init_request_id,
                "system",
                format!(
                    "자동 재시도 (attempt={}/{}): 이전 실패={}",
                    attempt + 1,
                    max_attempts,
                    reason
                ),
            );
        }

        let request_id = format!("auto-{}", uuid::Uuid::new_v4());

        let raw_command = super::build_auto_stage_command(
            active_task,
            stage,
            selected_agent,
            operating_mode,
            policy_hash,
            &output_dir_str,
            rag_excerpt.as_deref(),
            code_context_excerpt.as_deref(),
            plan_context.as_deref(),
            retry_context.as_deref(),
            project_context_summary.as_deref(),
            context_diagnostics_prompt.as_deref(),
            past_insights_str.as_deref(),
            directive_history_str.as_deref(),
            failure_hints_str.as_deref(),
            review_checklist_str.as_deref(),
            learned_verifications_str.as_deref(),
            cross_directive_str.as_deref(),
            workstream_template_str.as_deref(), // param 19 — Phase 36
            diff_stat_str.as_deref(),           // param 20 — Phase 37
            agentic_plan_ctx.as_deref(),        // param 21 — Phase 46
            snapshot_context_str.as_deref(),    // param 22 — Phase 58 WORK 스냅샷
            reasoning_pre_pass_str,              // param 23 — Phase R1 사전 추론 분석
            uncertainty_warning_str.as_deref(),   // param 24 — Phase R5 불확실성 경고
            evo_modifiers_str.as_deref(),          // param 25 — Layer 4 프롬프트 진화 genome modifier
        );
        let command_with_language = build_agent_instruction(
            &raw_command,
            InstructionPolicyContext {
                org_level: selected_agent.org_level.as_str(),
                stage,
                language: Some("한국어"),
                agent_type: Some(selected_agent.r#type.as_str()),
            },
        );
        let estimated_input_tokens =
            super::reporting::estimate_input_tokens(&command_with_language);
        let prompt_chars = command_with_language.chars().count();

        if let Err(error) = super::reporting::append_stage_input_token_metric(
            paths,
            &workdir_string,
            &active_task.work_id,
            stage,
            &selected_agent.id,
            &selected_agent.org_level,
            &provider_binary,
            operating_mode,
            &risk_level,
            policy_hash,
            estimated_input_tokens,
            prompt_chars,
            metrics_max_entries,
        )
        .await
        {
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                &request_id,
                "stderr",
                format!("stage input telemetry 기록 실패: {}", error),
            );
        }

        // Phase 27: claude 전용 동적 system prompt 빌드 (에이전트 persona + 과거 실패 패턴 반영)
        let dynamic_system_prompt: Option<String> = if provider_binary == "claude" {
            let recent_eps = super::experience_store::load_recent_episodes(workdir, 20).await;
            let agent_eps: Vec<_> = recent_eps
                .iter()
                .filter(|ep| ep.assignee == selected_agent.id)
                .cloned()
                .collect();
            let failure_kinds = super::experience_store::extract_failure_kinds(&agent_eps);
            Some(super::build_claude_system_prompt_dynamic(
                Some(selected_agent),
                if failure_kinds.is_empty() {
                    None
                } else {
                    Some(failure_kinds.as_slice())
                },
                Some(stage),
            ))
        } else {
            None
        };

        // Phase 52 + 56: PLAN 단계 model override — claude 전용 --model 플래그 주입
        // Phase 52: plan_model_override 수동 설정 시 항상 사용
        // Phase 56: auto_plan_model_scaling=true + complexity>=30 이면 opus-4-6 자동 선택
        // Phase 59: 에이전트별 model_override 또는 역할 기반 자동 모델 선택
        let plan_model_settings_storage: RuntimeExecutionSettings;
        let effective_execution_settings: &RuntimeExecutionSettings = {
            // Priority: agent.model_override > plan_model_override (PLAN only) > auto scaling (PLAN only) > role-based (claude only)
            let agent_model_override: Option<String> = selected_agent
                .model_override
                .as_deref()
                .filter(|m| !m.trim().is_empty())
                .map(str::to_string);

            let model_to_inject: Option<(String, &str)> = if provider_binary == "claude" {
                if let Some(ref model) = agent_model_override {
                    // Phase 59: agent-level model override — highest priority, all stages
                    Some((model.clone(), "에이전트 수동 override (Phase 59)"))
                } else if stage == "PLAN" {
                    let explicit_model: Option<String> = execution_settings
                        .plan_model_override
                        .as_deref()
                        .filter(|m| !m.is_empty())
                        .map(str::to_string);
                    let auto_model: Option<String> = if explicit_model.is_none()
                        && execution_settings.auto_plan_model_scaling
                    {
                        let complexity =
                            super::organization_routing::compute_task_complexity_score(active_task);
                        if complexity >= 30 {
                            Some("claude-opus-4-6".to_string())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(m) = explicit_model {
                        Some((m, "PLAN 수동 override (Phase 52)"))
                    } else if let Some(m) = auto_model {
                        Some((m, "PLAN 자동 선택·복잡도 (Phase 56)"))
                    } else {
                        // Phase 59: role-based auto-selection for claude PLAN
                        let role_model = match selected_agent.org_level.as_str() {
                            "orchestrator" | "chief" => Some((
                                "claude-opus-4-6".to_string(),
                                "역할 자동 선택 orchestrator (Phase 59)",
                            )),
                            _ => None, // worker uses CLI default (haiku)
                        };
                        role_model
                    }
                } else {
                    // Phase 59: role-based auto-selection for non-PLAN stages
                    match selected_agent.org_level.as_str() {
                        "orchestrator" | "chief" => Some((
                            "claude-opus-4-6".to_string(),
                            "역할 자동 선택 orchestrator (Phase 59)",
                        )),
                        _ => None, // worker uses CLI default (haiku)
                    }
                }
            } else if provider_binary == "codex" || provider_binary == "gemini" {
                // Phase 59: for codex/gemini, only inject if agent has explicit model_override
                agent_model_override.map(|m| (m, "에이전트 model_override"))
            } else {
                None
            };

            if let Some((ref model, source)) = model_to_inject {
                let new_extra = match provider_binary.as_str() {
                    "claude" => format!(
                        "{} --model {}",
                        execution_settings.claude_extra_args.trim(),
                        model
                    ),
                    "codex" => {
                        // codex: extra args are inserted after "exec", before prompt
                        // existing extra args already have -s danger-full-access; append --model
                        format!(
                            "{} --model {}",
                            execution_settings.codex_extra_args.trim(),
                            model
                        )
                    }
                    "gemini" => format!(
                        "{} --model {}",
                        execution_settings.gemini_extra_args.trim(),
                        model
                    ),
                    _ => String::new(),
                };
                plan_model_settings_storage = match provider_binary.as_str() {
                    "claude" => RuntimeExecutionSettings {
                        claude_extra_args: new_extra,
                        plan_model_override: None,
                        auto_plan_model_scaling: false,
                        ..execution_settings.clone()
                    },
                    "codex" => RuntimeExecutionSettings {
                        codex_extra_args: new_extra,
                        ..execution_settings.clone()
                    },
                    "gemini" => RuntimeExecutionSettings {
                        gemini_extra_args: new_extra,
                        ..execution_settings.clone()
                    },
                    _ => execution_settings.clone(),
                };
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    &request_id,
                    "system",
                    format!("[Phase 59] 모델 선택: --model {model} (근거: {source})",),
                );
                &plan_model_settings_storage
            } else {
                execution_settings
            }
        };

        let cli_args = match super::resolve_cli_args(
            &provider_binary,
            &command_with_language,
            effective_execution_settings,
            dynamic_system_prompt,
        ) {
            Ok(value) => value,
            Err(error) => {
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    &request_id,
                    "stderr",
                    format!("자동 실행 명령 생성 실패: {}", error),
                );
                return super::CommandExecutionOutcome::failed(tagged_failure(
                    RuntimeFailureKind::Unknown,
                    format!("자동 실행 명령 생성 실패: {}", error).as_str(),
                ));
            }
        };

        let (cancel_tx, cancel_rx) = oneshot::channel::<String>();
        {
            let mut state = execution_state.lock().await;
            state.active_commands.insert(
                request_id.clone(),
                super::ActiveCommand {
                    runtime_workdir: workdir.to_path_buf(),
                    work_id: Some(active_task.work_id.clone()),
                    agent: selected_agent.id.clone(),
                    cancel_tx: Some(cancel_tx),
                },
            );
        }

        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &request_id,
            "system",
            format!(
                "자동 실행 준비: stage={} workId={} agent={} provider={} timeoutMs={} enforceWorkChange={} outputDir={} attempt={}/{}",
                stage,
                active_task.work_id,
                selected_agent.id,
                provider_binary,
                timeout_ms,
                enforce_work_change,
                output_dir_str,
                attempt + 1,
                max_attempts,
            ),
        );

        let provider_for_telemetry = provider_binary.clone();
        let outcome = super::command_execution::execute_agent_command(
            super::command_execution::ExecuteAgentCommandArgs {
                push_tx: push_tx.clone(),
                workdir: workdir_path.clone(),
                stream_agent: selected_agent.id.clone(),
                command_label: format!("auto-stage:{}:{}", stage, active_task.work_id),
                provider_binary: provider_binary.clone(),
                request_id: request_id.clone(),
                cli_args,
                timeout_ms,
                cancel_rx,
                execution_state: execution_state.clone(),
                stdout_capture_path: Some(stdout_capture_path.clone()),
                log_tail_path: log_tail_path.clone(),
                token_telemetry: Some(super::command_execution::CommandTokenTelemetry {
                    paths: paths.clone(),
                    workdir: workdir_string.clone(),
                    work_id: active_task.work_id.clone(),
                    stage: stage.trim().to_uppercase(),
                    agent_id: selected_agent.id.clone(),
                    org_level: selected_agent.org_level.clone(),
                    provider: provider_for_telemetry,
                    operating_mode: operating_mode.to_string(),
                    risk_level: risk_level.clone(),
                    policy_hash: policy_hash.to_string(),
                    estimated_input_tokens,
                    prompt_chars,
                    metrics_max_entries,
                }),
            },
        )
        .await;

        let stage_duration_ms = stage_started_at.elapsed().as_millis();
        let outcome_detail = outcome
            .message()
            .map(|value| truncate_with_ellipsis(value, 220))
            .unwrap_or_else(|| "ok".to_string());
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &request_id,
            "system",
            format!(
                "자동 실행 완료: stage={} workId={} agent={} status={} durationMs={} attempt={}/{} detail={}",
                stage,
                active_task.work_id,
                selected_agent.id,
                if outcome.is_success() {
                    "success"
                } else {
                    "failed"
                },
                stage_duration_ms,
                attempt + 1,
                max_attempts,
                outcome_detail
            ),
        );

        if !outcome.is_success() {
            let reason = outcome
                .message()
                .map(|m| m.to_string())
                .unwrap_or_else(|| "CLI 실행 실패".to_string());
            let reason_with_context = attach_reason_codes(&reason, &context_reason_codes);
            let failure_kind = detect_failure_kind(&reason_with_context);
            let normalized_reason = tagged_failure(failure_kind, &reason_with_context);
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                &request_id,
                "system",
                format!(
                    "실패 원인 분류: failureKind={} stage={} attempt={}/{}",
                    failure_kind.as_str(),
                    stage,
                    attempt + 1,
                    max_attempts,
                ),
            );
            retry_context = Some(build_retry_context(&normalized_reason, failure_kind));
            // Phase 48: COMPOUND/SOLO_EXECUTE 단계 병합 충돌 자동 감지 — 충돌이 있으면 retry_context에 힌트 추가
            if stage == "COMPOUND" || stage == "SOLO_EXECUTE" {
                let stdout_content = tokio::fs::read_to_string(&stdout_capture_path)
                    .await
                    .unwrap_or_default();
                if let Some(conflict_hint) =
                    detect_and_hint_merge_conflicts(&workdir_path, &stdout_content).await
                {
                    let updated = match retry_context.take() {
                        Some(existing) => format!("{}\n\n{}", existing, conflict_hint),
                        None => conflict_hint,
                    };
                    retry_context = Some(updated);
                }
            }
            // Phase 58: WORK/SOLO_EXECUTE 실패 시 stdout 스냅샷 저장 → 재시도 시 컨텍스트로 활용
            if is_work_like {
                save_work_snapshot(workdir, &active_task.work_id, &stdout_capture_path).await;
                // 다음 attempt에서 로드할 수 있도록 즉시 반영
                snapshot_context_str = load_last_work_snapshot(workdir, &active_task.work_id).await;
            }
            last_outcome = super::CommandExecutionOutcome::failed(normalized_reason);
            continue 'attempt_loop;
        }

        // --- Branch guard ---
        if let Some(before_branch) = pre_git_branch.as_deref() {
            let after_git_branch = read_git_current_branch(&workdir_path).await;
            if after_git_branch.as_deref() != Some(before_branch) {
                let after_branch_label = after_git_branch
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or("(detached-or-unknown)");
                let reason = format!(
                    "브랜치 변경 감지 ({} -> {}). git switch/checkout/worktree 없이 현재 브랜치에서만 작업하세요.",
                    before_branch, after_branch_label
                );
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "git-branch-guard",
                    "stderr",
                    format!("자동 실행 결과 반려: {}", reason),
                );
                let failed = super::CommandExecutionOutcome::failed(tagged_failure(
                    RuntimeFailureKind::BranchChanged,
                    format!(
                        "자동 실행 중 git 브랜치 변경이 감지되었습니다 ({} -> {}).",
                        before_branch, after_branch_label
                    )
                    .as_str(),
                ));
                retry_context = Some(build_retry_context(
                    &reason,
                    RuntimeFailureKind::BranchChanged,
                ));
                last_outcome = failed;
                continue 'attempt_loop;
            }
        }

        // --- Forbidden template check (pre-WORK-enforce check) ---
        let post_worktree_paths_after_check = read_git_changed_paths(&workdir_path).await;
        if let (Some((before_paths, before_fingerprints)), Some(after_paths)) = (
            pre_worktree_snapshot.as_ref(),
            post_worktree_paths_after_check.as_ref(),
        ) {
            let (new_source_paths, _, _) = classify_new_work_changes_with_fingerprints(
                &workdir_path,
                before_paths,
                after_paths,
                before_fingerprints,
                &active_task.work_id,
            )
            .await;
            let forbidden_template_paths =
                collect_forbidden_template_source_paths(&new_source_paths);
            if !forbidden_template_paths.is_empty() {
                let forbidden_summary = summarize_paths(&forbidden_template_paths, 8);
                let reason = format!(
                    "루트 템플릿 경로 수정 금지. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
                    forbidden_summary
                );
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "work-change-verifier",
                    "stderr",
                    format!(
                        "자동 실행 결과 반려: 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                        forbidden_summary
                    ),
                );
                let failed = super::CommandExecutionOutcome::failed(tagged_failure(
                    RuntimeFailureKind::ForbiddenTemplate,
                    reason.as_str(),
                ));
                retry_context = Some(build_retry_context(
                    &reason,
                    RuntimeFailureKind::ForbiddenTemplate,
                ));
                last_outcome = failed;
                continue 'attempt_loop;
            }
        }

        // --- P2: PLAN 단계 — execution-plan.md 생성 여부 검증 후 재시도 ---
        if stage == "PLAN" {
            let plan_file = work_output_dir.join("execution-plan.md");
            let plan_exists = tokio::fs::try_exists(&plan_file).await.unwrap_or(false);
            if !plan_exists {
                let reason = "PLAN 산출물(execution-plan.md)이 outputDir에 없습니다. \
                    git ls-files로 파일 목록을 확인하고 execution-plan.md를 반드시 작성하세요."
                    .to_string();
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-output-verifier",
                    "stderr",
                    format!(
                        "PLAN 결과 반려: failureKind=PlanArtifactMissing attempt={}/{} {}",
                        attempt + 1,
                        max_attempts,
                        reason
                    ),
                );
                retry_context = Some(build_retry_context(
                    &reason,
                    RuntimeFailureKind::PlanArtifactMissing,
                ));
                last_outcome = super::CommandExecutionOutcome::failed(tagged_failure(
                    RuntimeFailureKind::PlanArtifactMissing,
                    "execution-plan.md 산출물이 누락되었습니다.",
                ));
                continue 'attempt_loop;
            }

            // --- Phase 17+R2: PLAN Quality Gate — semantic 평가 (fallback: keyword scoring) ---
            let plan_content = tokio::fs::read_to_string(&plan_file)
                .await
                .unwrap_or_default();
            let reasoning_trace_for_gate = tokio::fs::read_to_string(
                work_output_dir.join("reasoning-trace.md"),
            )
            .await
            .unwrap_or_default();
            let plan_score = match super::reasoning_engine::evaluate_plan_quality_semantic(
                &plan_content,
                &reasoning_trace_for_gate,
                active_task,
                execution_settings,
            )
            .await
            {
                Some(result) => {
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "plan-quality-gate",
                        "system",
                        format!(
                            "[Phase R2] Semantic PLAN 평가: score={}/100, provider={}, feedback={}",
                            result.score,
                            result.provider_used,
                            result.feedback.chars().take(120).collect::<String>(),
                        ),
                    );
                    result.score
                }
                None => score_plan_quality(&plan_content), // keyword fallback
            };
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "plan-quality-gate",
                "system",
                format!(
                    "PLAN 품질 점수: score={}/100 attempt={}/{}",
                    plan_score,
                    attempt + 1,
                    max_attempts,
                ),
            );
            if plan_score < 50 {
                let reason = format!(
                    "execution-plan.md 품질 점수({}/100)가 기준(50) 미만입니다. \
                    Workstream 테이블, 검증 명령어, 목표 파일, DoD 섹션을 모두 포함하세요.",
                    plan_score
                );
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-quality-gate",
                    "stderr",
                    format!(
                        "PLAN 결과 반려: failureKind=PlanQualityLow score={} attempt={}/{}",
                        plan_score,
                        attempt + 1,
                        max_attempts,
                    ),
                );
                retry_context = Some(build_retry_context(
                    &reason,
                    RuntimeFailureKind::PlanArtifactMissing,
                ));
                last_outcome = super::CommandExecutionOutcome::failed(tagged_failure(
                    RuntimeFailureKind::PlanArtifactMissing,
                    &format!("PLAN 품질 부족 (score={}/100)", plan_score),
                ));
                continue 'attempt_loop;
            }

            // --- Phase 26: reasoning-trace.md 품질 게이트 ---
            let reasoning_trace_file = work_output_dir.join("reasoning-trace.md");
            let reasoning_content = tokio::fs::read_to_string(&reasoning_trace_file)
                .await
                .unwrap_or_default();
            let reasoning_exists = !reasoning_content.trim().is_empty();

            if !reasoning_exists {
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-reasoning-gate",
                    "system",
                    format!(
                        "[Phase 26] reasoning-trace.md 없음 — 추론 단계 없이 진행. \
                        접근법 비교·선택 근거를 reasoning-trace.md에 기록하면 WORK 성공률이 향상됩니다. \
                        (attempt={}/{})",
                        attempt + 1,
                        max_attempts,
                    ),
                );
            } else {
                let rt_score = score_reasoning_trace(&reasoning_content);
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-reasoning-gate",
                    "system",
                    format!(
                        "[Phase 26] reasoning-trace 품질: score={}/100 attempt={}/{}",
                        rt_score,
                        attempt + 1,
                        max_attempts,
                    ),
                );

                // 품질 점수 40 미만이면 재시도 (마지막 시도가 아닌 경우)
                if rt_score < 40 && attempt + 1 < max_attempts {
                    let reason = format!(
                        "reasoning-trace.md 품질 점수({}/100)가 기준(40) 미만입니다. \
                        목표 요약, 접근법 비교(표 형식 권장), 선택한 접근법과 근거, 예상 리스크 섹션을 모두 포함하세요.",
                        rt_score
                    );
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "plan-reasoning-gate",
                        "stderr",
                        format!(
                            "[Phase 26] PLAN 결과 반려: reasoning-trace 품질 부족 score={} attempt={}/{}",
                            rt_score,
                            attempt + 1,
                            max_attempts,
                        ),
                    );
                    retry_context = Some(build_retry_context(
                        &reason,
                        RuntimeFailureKind::PlanArtifactMissing,
                    ));
                    last_outcome = super::CommandExecutionOutcome::failed(tagged_failure(
                        RuntimeFailureKind::PlanArtifactMissing,
                        &format!("reasoning-trace 품질 부족 (score={}/100)", rt_score),
                    ));
                    continue 'attempt_loop;
                }

                // Phase 29: 신뢰도 점수 로깅
                let confidence_score = score_plan_confidence(&reasoning_content);
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-confidence-score",
                    "system",
                    format!(
                        "[Phase 29] PLAN 신뢰도: confidence={}/100 (증거기반 탐색 평가) attempt={}/{}",
                        confidence_score,
                        attempt + 1,
                        max_attempts,
                    ),
                );

                // Phase 51 + R5: 신뢰도 점수 + 불확실성 영역을 저장 (WORK 타임아웃 조정 + 불확실성 경고용)
                {
                    let conf_path = workdir
                        .join(".agentCompany")
                        .join("work")
                        .join(&active_task.work_id)
                        .join("plan-confidence.json");
                    // Phase R5: R1 pre-pass의 key_risks를 uncertainty_areas로 사용
                    let uncertainty_areas: Vec<String> = reasoning_result
                        .as_ref()
                        .map(|r| r.key_risks.clone())
                        .unwrap_or_default();
                    let recent_episodes = super::experience_store::load_recent_episodes(workdir, 20).await;
                    let calibration = super::reasoning_engine::compute_calibration_factor(&recent_episodes);
                    let calibrated = ((confidence_score as f64) * calibration).round().min(100.0) as u32;
                    let conf_json = serde_json::json!({
                        "confidenceScore": confidence_score,
                        "uncertaintyAreas": uncertainty_areas,
                        "calibratedConfidence": calibrated,
                    }).to_string();
                    let _ = tokio::fs::write(&conf_path, conf_json).await;
                }
            }

            // Phase 31: Workstream 품질 검증 — execution-plan.md에 Owner + 파일 범위 명시 여부
            if let Some(ws_issue) = validate_workstream_quality(&plan_content) {
                if attempt + 1 < max_attempts {
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "plan-workstream-gate",
                        "stderr",
                        format!(
                            "[Phase 31] PLAN 결과 반려: failureKind=WorkstreamInvalid attempt={}/{} {}",
                            attempt + 1,
                            max_attempts,
                            ws_issue
                        ),
                    );
                    retry_context = Some(format!(
                        "Workstream 테이블 수정 필요: {}. \
                        | Workstream | Owner | 파일 범위 | 형식 표를 execution-plan.md에 포함하세요.",
                        ws_issue
                    ));
                    last_outcome = super::CommandExecutionOutcome::failed(tagged_failure(
                        RuntimeFailureKind::PlanArtifactMissing,
                        &format!("Workstream 구조 미비: {}", ws_issue),
                    ));
                    continue 'attempt_loop;
                }
                // 마지막 시도에서는 경고만 출력하고 통과
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-workstream-gate",
                    "system",
                    format!(
                        "[Phase 31] Workstream 경고 (마지막 시도 — 통과): {}",
                        ws_issue
                    ),
                );
            } else {
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-workstream-gate",
                    "system",
                    "[Phase 31] Workstream 구조 검증 통과".to_string(),
                );
            }

            // Phase 35: PLAN 산출물에서 DoD(완료 조건) 항목 추출 → dod-from-plan.json 저장
            let extracted_dod = extract_dod_from_plan(&plan_content);
            if !extracted_dod.is_empty() {
                let dod_path = work_output_dir.join("dod-from-plan.json");
                let dod_json = serde_json::to_string_pretty(&extracted_dod).unwrap_or_default();
                if let Err(e) = tokio::fs::write(&dod_path, dod_json).await {
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "plan-dod-extractor",
                        "stderr",
                        format!("[Phase 35] dod-from-plan.json 저장 실패: {}", e),
                    );
                } else {
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "plan-dod-extractor",
                        "system",
                        format!(
                            "[Phase 35] DoD {} 항목 추출 완료 → dod-from-plan.json",
                            extracted_dod.len()
                        ),
                    );
                }
            }

            // Phase 43 + 55: execution-plan.md의 Structured Plan YAML 블록을 파싱 → parsed-plan.json 저장
            // Phase 55: 파싱 실패 시 재시도 (마지막 시도가 아닌 경우)
            let structured_plan = parse_structured_plan(&plan_content);
            if let Some(ref parsed) = structured_plan {
                let parsed_path = work_output_dir.join("parsed-plan.json");
                let parsed_json = serde_json::to_string_pretty(parsed).unwrap_or_default();
                match tokio::fs::write(&parsed_path, parsed_json).await {
                    Ok(()) => {
                        super::push_agent_stream_message(
                            push_tx,
                            &workdir_string,
                            &selected_agent.id,
                            "plan-yaml-parser",
                            "system",
                            format!(
                                "[Phase 43] Structured Plan 파싱 완료: target_files={}, verification={}, workstreams={} → parsed-plan.json",
                                parsed.target_files.len(),
                                parsed.verification.len(),
                                parsed.workstreams.len(),
                            ),
                        );
                        // Phase 49: parsed-plan.json → chief-brief.md 자동 생성
                        let chief_brief =
                            generate_chief_brief_from_parsed(parsed, &active_task.title);
                        let brief_path = work_output_dir.join("chief-brief.md");
                        match tokio::fs::write(&brief_path, chief_brief).await {
                            Ok(()) => {
                                super::push_agent_stream_message(
                                    push_tx,
                                    &workdir_string,
                                    &selected_agent.id,
                                    "chief-brief-generator",
                                    "system",
                                    "[Phase 49] chief-brief.md 자동 생성 완료".to_string(),
                                );
                            }
                            Err(e) => {
                                super::push_agent_stream_message(
                                    push_tx,
                                    &workdir_string,
                                    &selected_agent.id,
                                    "chief-brief-generator",
                                    "stderr",
                                    format!("[Phase 49] chief-brief.md 저장 실패: {}", e),
                                );
                            }
                        }
                    }
                    Err(e) => {
                        super::push_agent_stream_message(
                            push_tx,
                            &workdir_string,
                            &selected_agent.id,
                            "plan-yaml-parser",
                            "stderr",
                            format!("[Phase 43] parsed-plan.json 저장 실패: {}", e),
                        );
                    }
                }
            }

            // Phase 55: Structured Plan YAML 블록이 없으면 재시도 (마지막 시도가 아닌 경우)
            if structured_plan.is_none() {
                let gate_msg = "execution-plan.md에 '## Structured Plan' 섹션과 ```yaml ... ``` 블록이 없습니다. \
                    target_files / verification / workstreams 를 포함한 YAML 블록을 반드시 추가하세요.";
                if attempt + 1 < max_attempts {
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "plan-structured-gate",
                        "stderr",
                        format!(
                            "[Phase 55] Structured Plan 누락 — 재시도 attempt={}/{}: {}",
                            attempt + 1,
                            max_attempts,
                            gate_msg,
                        ),
                    );
                    retry_context = Some(gate_msg.to_string());
                    last_outcome = super::CommandExecutionOutcome::failed(tagged_failure(
                        RuntimeFailureKind::PlanArtifactMissing,
                        "Structured Plan YAML 블록 누락",
                    ));
                    continue 'attempt_loop;
                }
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "plan-structured-gate",
                    "system",
                    format!(
                        "[Phase 55] Structured Plan 누락 경고 (마지막 시도 — 통과): {}",
                        gate_msg,
                    ),
                );
            }

            // Phase R4: Self-Critique Loop — 악마의 대변인 비판
            // 마지막 시도가 아닌 경우에만 실행 (무한 재시도 방지)
            if attempt + 1 < max_attempts {
                if let Some(critique_result) = super::reasoning_engine::execute_self_critique(
                    &plan_content,
                    &reasoning_content,
                    active_task,
                    execution_settings,
                ).await {
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "self-critique",
                        "system",
                        format!(
                            "[Phase R4] Self-Critique: fatal_flaws={}, provider={}",
                            critique_result.fatal_flaws.len(),
                            critique_result.provider_used,
                        ),
                    );
                    if critique_result.has_fatal_flaw {
                        let flaw_summary = critique_result.fatal_flaws.join("; ");
                        retry_context = Some(format!(
                            "[Self-Critique 결함 발견] {}\n\n개선 제안:\n{}",
                            flaw_summary,
                            critique_result.improvement_suggestions.join("\n"),
                        ));
                        last_outcome = super::CommandExecutionOutcome::failed(tagged_failure(
                            RuntimeFailureKind::PlanArtifactMissing,
                            &format!("Self-Critique 치명적 결함: {}", flaw_summary),
                        ));
                        continue 'attempt_loop;
                    }
                }
            }

            // Phase 47 (formerly 45): 고복잡도 지시 자동 후속 분할 — phase-plan.md 생성 제안
            {
                let complexity =
                    super::organization_routing::compute_task_complexity_score(active_task);
                if complexity >= 30 {
                    // 고복잡도: phase-plan.md 파일이 있으면 후속 지시 초안으로 등록
                    let phase_plan_path = work_output_dir.join("phase-plan.md");
                    if let Ok(phase_content) = tokio::fs::read_to_string(&phase_plan_path).await {
                        if !phase_content.trim().is_empty() {
                            // phase-plan.md를 cycle report의 followUpDirectiveDraft로 저장
                            let followup_path = workdir
                                .join(".agentCompany")
                                .join("work")
                                .join(&active_task.work_id)
                                .join("phase-plan-followup.md");
                            let _ = tokio::fs::write(&followup_path, &phase_content).await;
                            super::push_agent_stream_message(
                                push_tx,
                                &workdir_string,
                                &selected_agent.id,
                                "phase-plan-detector",
                                "system",
                                format!(
                                    "[Phase 47] 고복잡도 지시(score={}) 감지: phase-plan.md를 발견했습니다. \
                                    이 사이클 완료 후 자동으로 후속 지시를 제안합니다.",
                                    complexity
                                ),
                            );
                        }
                    } else {
                        super::push_agent_stream_message(
                            push_tx,
                            &workdir_string,
                            &selected_agent.id,
                            "phase-plan-detector",
                            "system",
                            format!(
                                "[Phase 47] 고복잡도 지시(score={}) 감지: 이번 작업을 두 단계로 나눌 것을 권장합니다. \
                                execution-plan.md와 함께 phase-plan.md(2단계 지시 초안)를 outputDir에 작성해 주세요.",
                                complexity
                            ),
                        );
                    }
                }
            }

            return outcome;
        }

        // Phase 32: COMPOUND/SOLO_EXECUTE 단계 커밋 검증 — 실제 git 커밋이 생성됐는지 확인
        if stage == "COMPOUND" || stage == "SOLO_EXECUTE" {
            let post_commit = read_git_head_commit(&workdir_path).await;
            let commit_changed = match (pre_head_commit.as_deref(), post_commit.as_deref()) {
                (Some(before), Some(after)) => before != after,
                (None, Some(_)) => true,  // 새 커밋 생성됨
                (Some(_), None) => false, // 비정상
                (None, None) => false,
            };
            if !commit_changed {
                let reason = format!(
                    "COMPOUND 단계 종료 후 git 커밋이 생성되지 않았습니다. \
                    작업 내용을 git add && git commit으로 반드시 커밋하세요. \
                    (pre={}, post={:?})",
                    pre_head_commit.as_deref().unwrap_or("none"),
                    post_commit.as_deref()
                );
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "compound-commit-verifier",
                    "stderr",
                    format!(
                        "[Phase 32] COMPOUND 결과 반려: failureKind=CommitMissing attempt={}/{} — {}",
                        attempt + 1,
                        max_attempts,
                        reason
                    ),
                );
                retry_context = Some(
                    "커밋 누락: COMPOUND 단계에서 git add && git commit을 실행해 모든 변경사항을 커밋하세요."
                        .to_string(),
                );
                last_outcome = super::CommandExecutionOutcome::failed(tagged_failure(
                    RuntimeFailureKind::Unknown,
                    "COMPOUND 단계에서 git 커밋이 생성되지 않았습니다.",
                ));
                continue 'attempt_loop;
            }
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "compound-commit-verifier",
                "system",
                format!(
                    "[Phase 32] COMPOUND 커밋 확인: pre={} → post={}",
                    pre_head_commit.as_deref().unwrap_or("none"),
                    post_commit.as_deref().unwrap_or("none")
                ),
            );
            return outcome;
        }

        if stage == "WORK" && (selected_agent.org_level == "lead") {
            // Legacy: lead handoff validation (no-op in 2-tier model)
            if let Err(issues) = validate_lead_work_handoff_artifacts(&work_output_dir).await {
                let issue_summary = truncate_with_ellipsis(&issues.join(" | "), 600);
                let reason = format!("lead handoff 산출물 포맷 검증 실패: {}", issue_summary);
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "lead-handoff-verifier",
                    "stderr",
                    format!(
                        "WORK 결과 반려: failureKind=LeadHandoffInvalid {}",
                        issue_summary
                    ),
                );
                let failed = super::CommandExecutionOutcome::failed(tagged_failure(
                    RuntimeFailureKind::LeadHandoffInvalid,
                    &reason,
                ));
                retry_context = Some(build_retry_context(
                    &reason,
                    RuntimeFailureKind::LeadHandoffInvalid,
                ));
                last_outcome = failed;
                continue 'attempt_loop;
            }
        }

        // --- For non-WORK/SOLO_EXECUTE or non-enforced: return immediately ---
        if !is_work_like || !enforce_work_change {
            return outcome;
        }

        // --- WORK source-change enforcement ---
        let post_worktree_paths = post_worktree_paths_after_check;

        let output_artifact_changes = if let Some(before_output_artifact_snapshot) =
            pre_output_artifact_snapshot.as_ref()
        {
            let after_output_artifact_snapshot =
                read_work_output_artifact_fingerprints(&workdir_path, &active_task.work_id).await;
            classify_changed_paths_by_fingerprints(
                before_output_artifact_snapshot,
                &after_output_artifact_snapshot,
            )
        } else {
            Vec::new()
        };

        let Some((before_paths, before_fingerprints)) = pre_worktree_snapshot.as_ref() else {
            let artifact_summary = summarize_paths(&output_artifact_changes, 8);
            let reason = format!(
                "소스 변경 검증에 필요한 git 실행 전 상태를 읽지 못했습니다. output artifact changes={}",
                artifact_summary
            );
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-change-verifier",
                "stderr",
                format!("WORK 결과 반려: {}", reason),
            );
            return super::CommandExecutionOutcome::failed(tagged_failure(
                RuntimeFailureKind::Unknown,
                "WORK는 프로젝트 소스 파일 변경이 필수지만 git 상태를 읽지 못해 검증에 실패했습니다.",
            ));
        };

        let Some(after_paths) = post_worktree_paths.as_ref() else {
            let artifact_summary = summarize_paths(&output_artifact_changes, 8);
            let reason = format!(
                "소스 변경 검증에 필요한 git 실행 후 상태를 읽지 못했습니다. output artifact changes={}",
                artifact_summary
            );
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-change-verifier",
                "stderr",
                format!("WORK 결과 반려: {}", reason),
            );
            return super::CommandExecutionOutcome::failed(tagged_failure(
                RuntimeFailureKind::Unknown,
                "WORK는 프로젝트 소스 파일 변경이 필수지만 git 상태를 읽지 못해 검증에 실패했습니다.",
            ));
        };

        let (new_source_paths, new_artifact_paths, new_runtime_internal_paths) =
            classify_new_work_changes_with_fingerprints(
                &workdir_path,
                before_paths,
                after_paths,
                before_fingerprints,
                &active_task.work_id,
            )
            .await;
        let post_head_commit = read_git_head_commit(&workdir_path).await;
        let (committed_source_paths, committed_artifact_paths, committed_runtime_internal_paths) =
            classify_committed_work_changes(
                &workdir_path,
                pre_head_commit.as_deref(),
                post_head_commit.as_deref(),
                &active_task.work_id,
            )
            .await;
        let mut all_source_paths = new_source_paths.into_iter().collect::<HashSet<_>>();
        all_source_paths.extend(committed_source_paths);
        let mut all_source_paths = all_source_paths.into_iter().collect::<Vec<_>>();
        all_source_paths.sort();
        let mut all_artifact_paths = new_artifact_paths.into_iter().collect::<HashSet<_>>();
        all_artifact_paths.extend(committed_artifact_paths);
        all_artifact_paths.extend(output_artifact_changes);
        let mut all_artifact_paths = all_artifact_paths.into_iter().collect::<Vec<_>>();
        all_artifact_paths.sort();
        let mut all_runtime_internal_paths = new_runtime_internal_paths
            .into_iter()
            .collect::<HashSet<_>>();
        all_runtime_internal_paths.extend(committed_runtime_internal_paths);
        let mut all_runtime_internal_paths =
            all_runtime_internal_paths.into_iter().collect::<Vec<_>>();
        all_runtime_internal_paths.sort();

        if all_source_paths.is_empty() {
            let runtime_summary = summarize_paths(&all_runtime_internal_paths, 6);
            let artifact_summary = summarize_paths(&all_artifact_paths, 8);
            let committed_summary =
                summarize_head_range(pre_head_commit.as_deref(), post_head_commit.as_deref(), 12);
            let reason = format!(
                "소스 변경 없음(.agentCompany/ 밖 파일 1개 이상 필수). artifact={} internal={} commits={}",
                artifact_summary, runtime_summary, committed_summary
            );
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-change-verifier",
                "stderr",
                format!(
                    "WORK 결과 반려: 프로젝트 소스 변경(.agentCompany/ 밖) 1개 이상이 필수입니다. \
output artifact changes={}, 신규 내부 상태 변경={}, commit range={}",
                    artifact_summary, runtime_summary, committed_summary
                ),
            );
            let failed = super::CommandExecutionOutcome::failed(tagged_failure(
                RuntimeFailureKind::ArtifactOnly,
                "유효한 WORK 소스 변경이 감지되지 않았습니다. 프로젝트 소스 파일 1개 이상을 수정하세요.",
            ));
            retry_context = Some(build_retry_context(
                &reason,
                RuntimeFailureKind::ArtifactOnly,
            ));
            last_outcome = failed;
            continue 'attempt_loop;
        }

        let forbidden_template_paths = collect_forbidden_template_source_paths(&all_source_paths);
        if !forbidden_template_paths.is_empty() {
            let forbidden_summary = summarize_paths(&forbidden_template_paths, 8);
            let reason = format!(
                "루트 템플릿 경로 수정 금지(knowledge-base/, rag-agent-core/). 감지된 변경={}",
                forbidden_summary
            );
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-change-verifier",
                "stderr",
                format!(
                    "WORK 결과 반려: 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                    forbidden_summary
                ),
            );
            let failed = super::CommandExecutionOutcome::failed(tagged_failure(
                RuntimeFailureKind::ForbiddenTemplate,
                format!(
                    "루트 템플릿 경로는 수정할 수 없습니다. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
                    forbidden_summary
                )
                .as_str(),
            ));
            retry_context = Some(build_retry_context(
                &reason,
                RuntimeFailureKind::ForbiddenTemplate,
            ));
            last_outcome = failed;
            continue 'attempt_loop;
        }

        let out_of_scope_paths =
            collect_out_of_scope_source_paths(&all_source_paths, &active_task.target_files);
        if !out_of_scope_paths.is_empty() {
            let out_of_scope_summary = summarize_paths(&out_of_scope_paths, 8);
            let scope_summary = summarize_paths(&active_task.target_files, 8);
            let reason = format!(
                "targetFiles 범위 밖 소스 변경 감지. outOfScope={} allowedScope={}",
                out_of_scope_summary, scope_summary
            );
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-scope-verifier",
                "stderr",
                format!(
                    "WORK 결과 반려: failureKind=ScopeViolation outOfScope={} allowedScope={}",
                    out_of_scope_summary, scope_summary
                ),
            );
            let failed = super::CommandExecutionOutcome::failed(tagged_failure(
                RuntimeFailureKind::ScopeViolation,
                format!(
                    "targetFiles 범위를 벗어난 변경이 감지되었습니다: {}",
                    out_of_scope_summary
                )
                .as_str(),
            ));
            retry_context = Some(build_retry_context(
                &reason,
                RuntimeFailureKind::ScopeViolation,
            ));
            last_outcome = failed;
            continue 'attempt_loop;
        }

        let target_file_hit_ratio =
            compute_target_file_hit_ratio(&active_task.target_files, &all_source_paths);
        if work_target_file_hit_ratio_threshold > 0.0
            && target_file_hit_ratio + f64::EPSILON < work_target_file_hit_ratio_threshold
        {
            let reason = format!(
                "targetFiles 적중률 미달. ratio={:.2} threshold={:.2}",
                target_file_hit_ratio, work_target_file_hit_ratio_threshold
            );
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-coverage-verifier",
                "stderr",
                format!("WORK 결과 반려: {}", reason),
            );
            let failed = super::CommandExecutionOutcome::failed(tagged_failure(
                RuntimeFailureKind::TargetFileCoverageLow,
                format!(
                    "targetFiles 적중률이 기준보다 낮습니다. ratio={:.2} threshold={:.2}",
                    target_file_hit_ratio, work_target_file_hit_ratio_threshold
                )
                .as_str(),
            ));
            retry_context = Some(build_retry_context(
                &reason,
                RuntimeFailureKind::TargetFileCoverageLow,
            ));
            last_outcome = failed;
            continue 'attempt_loop;
        }

        if let Err(reason) = run_work_verification_commands(
            push_tx,
            &workdir_string,
            selected_agent,
            "verification-gate",
            &workdir_path,
            active_task,
            timeout_ms,
        )
        .await
        {
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "verification-gate",
                "stderr",
                format!("WORK 결과 반려: {}", reason),
            );
            let failure_kind = detect_failure_kind(&reason);
            let failed = super::CommandExecutionOutcome::failed(reason.clone());
            retry_context = Some(build_retry_context(&reason, failure_kind));
            last_outcome = failed;
            continue 'attempt_loop;
        }

        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "system",
            format!(
                "WORK 소스 변경 확인: {}",
                summarize_paths(&all_source_paths, 8)
            ),
        );

        // P7: correctFileModified 계측 — target_files 중 실제 수정된 비율을 metrics.ndjson에 기록
        let correct_ratio = target_file_hit_ratio;
        let _ = super::reporting::append_work_file_accuracy_metric(
            paths,
            &workdir_string,
            &active_task.work_id,
            &selected_agent.id,
            &selected_agent.org_level,
            correct_ratio,
            active_task.target_files.len(),
            all_source_paths.len(),
            metrics_max_entries,
        )
        .await;

        // Phase 30: 추론 일관성 검증 — chief 추론 접근법 vs 실제 변경 파일 매칭률 확인
        if let Some(consistency_warning) = check_reasoning_consistency(
            workdir,
            &active_task.work_id,
            &all_source_paths,
            &selected_agent.id,
        )
        .await
        {
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "reasoning-consistency-check",
                "system",
                consistency_warning,
            );
        }

        // Phase 38: 성공 시 stdout에서 검증 명령 추출해 학습 저장 (백그라운드)
        {
            let learn_workdir = workdir.to_path_buf();
            let learn_stdout_path = stdout_capture_path.clone();
            let learn_base_cmds = active_task.verification_commands.clone();
            tokio::spawn(async move {
                let stdout_content = tokio::fs::read_to_string(&learn_stdout_path)
                    .await
                    .unwrap_or_default();
                let cmds = extract_verified_commands_from_stdout(&stdout_content, &learn_base_cmds);
                if !cmds.is_empty() {
                    super::experience_store::save_learned_verifications(&learn_workdir, &cmds)
                        .await;
                }
            });
        }

        // Phase 40: WORK stdout 진행률 이벤트 스트리밍
        emit_work_progress_events(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &stdout_capture_path,
        )
        .await;

        // Phase 47: WORK stdout 의미 있는 라인 스트리밍 (work:stdout-stream 이벤트)
        stream_work_stdout_lines(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &stdout_capture_path,
        )
        .await;

        // Phase 60: WORK/SOLO_EXECUTE stdout에서 진행률 패턴 감지 → RuntimeLog level=progress 이벤트 방출
        if is_work_like {
            emit_progress_events_from_stdout(
                push_tx,
                &workdir_string,
                &active_task.work_id,
                &stdout_capture_path,
            )
            .await;
        }

        // Phase 43+R2: REVIEW 단계 완료 시 품질 점수 계산 (semantic → keyword fallback) 및 metrics 기록
        if stage == "REVIEW" {
            let review_report_path = workdir
                .join(".agentCompany")
                .join("work")
                .join(&active_task.work_id)
                .join("review")
                .join(&selected_agent.id)
                .join("review-report.md");
            let review_content = tokio::fs::read_to_string(&review_report_path)
                .await
                .unwrap_or_default();
            let plan_for_review = plan_context.as_deref().unwrap_or("");

            let quality_score = match super::reasoning_engine::evaluate_review_quality_semantic(
                &review_content,
                plan_for_review,
                diff_stat_str.as_deref(),
                active_task,
                execution_settings,
            )
            .await
            {
                Some(result) => {
                    super::push_agent_stream_message(
                        push_tx,
                        &workdir_string,
                        &selected_agent.id,
                        "review-quality-scorer",
                        "system",
                        format!(
                            "[Phase R2] Semantic REVIEW 평가: score={}/100, provider={}, feedback={}",
                            result.score,
                            result.provider_used,
                            result.feedback.chars().take(120).collect::<String>(),
                        ),
                    );
                    Some(result.score)
                }
                None => {
                    compute_review_quality_score(workdir, &active_task.work_id, &selected_agent.id)
                        .await
                }
            };
            if let Some(quality_score) = quality_score {
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    "review-quality-scorer",
                    "system",
                    format!(
                        "[Phase 43] REVIEW 품질 점수: {}/100 (workId={})",
                        quality_score, active_task.work_id
                    ),
                );
                let _ = super::reporting::append_metrics_event(
                    paths,
                    serde_json::json!({
                        "eventType": "work.review_score",
                        "timestamp": chrono::Utc::now().to_rfc3339(),
                        "workdir": workdir_string.as_str(),
                        "workId": active_task.work_id.as_str(),
                        "stage": "REVIEW",
                        "agent": selected_agent.id.as_str(),
                        "orgLevel": selected_agent.org_level.as_str(),
                        "reviewQualityScore": quality_score,
                    }),
                    metrics_max_entries,
                )
                .await;
            }
        }

        return outcome;
    }

    // 모든 시도 소진 후 실패 — 실패 EpisodeRecord를 백그라운드로 저장한다.
    // (반성 엔진은 다음 CYCLE_END에서 recent_episodes를 통해 이 에피소드를 포함하여 분석한다.)
    if !last_outcome.is_success() {
        let fail_reason = last_outcome
            .message()
            .unwrap_or("max_attempts 소진")
            .to_string();
        let ep_workdir = workdir.to_path_buf();
        let ep_work_id = active_task.work_id.clone();
        let ep_title = active_task.title.clone();
        let ep_assignee = active_task.assignee.clone();
        let ep_directive_id = active_task.directive_id.clone();
        let ep_execution_mode = active_task.execution_mode.clone();
        tokio::spawn(async move {
            let episode = super::experience_store::EpisodeRecord {
                work_id: ep_work_id,
                directive_id: ep_directive_id,
                task_title: ep_title,
                assignee: ep_assignee,
                outcome: super::experience_store::EpisodeOutcome::Failed {
                    reason: fail_reason,
                },
                file_accuracy: None,
                verification_passed: Some(false),
                insights: Vec::new(),
                kb_patches: Vec::new(),
                changed_files: Vec::new(),
                execution_mode: ep_execution_mode,
                pre_confidence: None,
                post_confidence: Some(0), // Phase R5: 실패 → post_confidence=0
                uncertainty_areas: Vec::new(),
                created_at: chrono::Utc::now().to_rfc3339(),
            };
            let _ = super::experience_store::save_episode(&ep_workdir, &episode).await;
        });
    }

    last_outcome
}

pub(super) async fn read_work_output_artifact_fingerprints(
    workdir: &Path,
    work_id: &str,
) -> HashMap<String, u64> {
    let mut fingerprints = HashMap::new();
    let root = workdir.join(".agentCompany").join("work").join(work_id);
    let mut pending = vec![root];

    while let Some(directory) = pending.pop() {
        let mut entries = match fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(_) => continue,
        };

        while let Ok(Some(entry)) = entries.next_entry().await {
            let entry_path = entry.path();
            let metadata = match entry.metadata().await {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };

            if metadata.is_dir() {
                pending.push(entry_path);
                continue;
            }

            if !metadata.is_file() {
                continue;
            }

            if entry_path
                .file_name()
                .is_some_and(|name| name == RUNTIME_STDOUT_CAPTURE_FILE)
            {
                continue;
            }

            let Ok(relative_path) = entry_path.strip_prefix(workdir) else {
                continue;
            };
            let relative_path = relative_path.to_string_lossy().replace('\\', "/");
            let fingerprint = compute_path_fingerprint(workdir, &relative_path).await;
            fingerprints.insert(relative_path, fingerprint);
        }
    }

    fingerprints
}

pub(super) fn classify_changed_paths_by_fingerprints(
    before: &HashMap<String, u64>,
    after: &HashMap<String, u64>,
) -> Vec<String> {
    let mut changed_paths = HashSet::new();

    for (path, after_fingerprint) in after {
        match before.get(path) {
            Some(before_fingerprint) if before_fingerprint == after_fingerprint => {}
            _ => {
                changed_paths.insert(path.clone());
            }
        }
    }

    for path in before.keys() {
        if !after.contains_key(path) {
            changed_paths.insert(path.clone());
        }
    }

    let mut changed_paths = changed_paths.into_iter().collect::<Vec<_>>();
    changed_paths.sort();
    changed_paths
}

fn sanitize_git_segment(raw: &str) -> String {
    let mut value = raw
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    while value.contains("--") {
        value = value.replace("--", "-");
    }
    value = value.trim_matches('-').to_string();
    if value.is_empty() {
        "work".to_string()
    } else {
        value
    }
}

fn build_runtime_worktree_path(workdir: &Path, key: &str) -> PathBuf {
    workdir.join(WORKTREE_ROOT_DIR).join(key)
}

fn normalize_runtime_worktree_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

async fn run_git_output(workdir: &Path, args: &[String]) -> Result<std::process::Output, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|error| format!("git {} 실행 실패: {}", args.join(" "), error))?;

    Ok(output)
}

async fn run_git_checked(workdir: &Path, args: &[String]) -> Result<(), String> {
    let output = run_git_output(workdir, args).await?;
    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let preview = truncate_with_ellipsis(stderr.trim(), 240);
    Err(format!(
        "git {} 실패(code={}): {}",
        args.join(" "),
        output.status.code().unwrap_or(-1),
        if preview.is_empty() {
            "원인 미상".to_string()
        } else {
            preview
        }
    ))
}

async fn run_git_capture(workdir: &Path, args: &[String]) -> Result<String, String> {
    let output = run_git_output(workdir, args).await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let preview = truncate_with_ellipsis(stderr.trim(), 240);
        return Err(format!(
            "git {} 실패(code={}): {}",
            args.join(" "),
            output.status.code().unwrap_or(-1),
            if preview.is_empty() {
                "원인 미상".to_string()
            } else {
                preview
            }
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

async fn git_ref_exists(workdir: &Path, ref_name: &str) -> bool {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(["show-ref", "--verify", "--quiet", ref_name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await;
    matches!(output, Ok(result) if result.status.success())
}

async fn remove_worktree_if_exists(workdir: &Path, worktree_path: &Path) -> Result<(), String> {
    if fs::metadata(worktree_path).await.is_err() {
        return Ok(());
    }

    let path_str = worktree_path.to_string_lossy().to_string();
    let _ = run_git_checked(
        workdir,
        &[
            "worktree".to_string(),
            "remove".to_string(),
            "--force".to_string(),
            path_str.clone(),
        ],
    )
    .await;

    if let Err(error) = fs::remove_dir_all(worktree_path).await
        && fs::metadata(worktree_path).await.is_ok()
    {
        return Err(format!(
            "기존 worktree 디렉터리 정리 실패({}): {}",
            path_str, error
        ));
    }

    Ok(())
}

async fn resolve_base_ref(workdir: &Path, base_branch: &str) -> Result<String, String> {
    let normalized = if base_branch.trim().is_empty() {
        "main".to_string()
    } else {
        base_branch.trim().to_string()
    };

    let _ = run_git_checked(
        workdir,
        &[
            "fetch".to_string(),
            "origin".to_string(),
            normalized.clone(),
        ],
    )
    .await;

    if git_ref_exists(workdir, format!("refs/heads/{normalized}").as_str()).await {
        return Ok(normalized);
    }

    let remote_ref = format!("refs/remotes/origin/{normalized}");
    if git_ref_exists(workdir, remote_ref.as_str()).await {
        return Ok(format!("origin/{normalized}"));
    }

    Err(format!(
        "기준 브랜치 `{}`를 찾지 못했습니다. (local/origin 모두 없음)",
        normalized
    ))
}

async fn ensure_local_base_branch(workdir: &Path, base_branch: &str) -> Result<(), String> {
    if git_ref_exists(workdir, format!("refs/heads/{base_branch}").as_str()).await {
        return Ok(());
    }

    let remote_ref = format!("refs/remotes/origin/{base_branch}");
    if !git_ref_exists(workdir, remote_ref.as_str()).await {
        return Err(format!(
            "기준 브랜치 `{}`를 찾지 못했습니다. (local/origin 모두 없음)",
            base_branch
        ));
    }

    run_git_checked(
        workdir,
        &[
            "branch".to_string(),
            base_branch.to_string(),
            format!("origin/{base_branch}"),
        ],
    )
    .await
}

async fn ensure_merge_ready_worktree(workdir: &Path, base_branch: &str) -> Result<(), String> {
    let current_branch = read_git_current_branch(workdir).await;
    if current_branch.as_deref() != Some(base_branch) {
        return Err(format!(
            "현재 워킹디렉터리가 기준 브랜치 `{}`에 있지 않습니다 (current={})",
            base_branch,
            current_branch.unwrap_or_else(|| "(detached-or-unknown)".to_string())
        ));
    }
    Ok(())
}

async fn read_git_conflict_paths(workdir: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(["diff", "--name-only", "--diff-filter=U"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await;

    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    let mut values = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.replace('\\', "/"))
        .collect::<Vec<_>>();
    values.sort();
    values
}

async fn read_git_tracked_changed_paths(workdir: &Path) -> Result<Vec<String>, String> {
    let output = run_git_capture(
        workdir,
        &[
            "status".to_string(),
            "--porcelain".to_string(),
            "--untracked-files=no".to_string(),
        ],
    )
    .await?;

    let mut values = output
        .lines()
        .filter_map(normalize_git_status_path)
        .collect::<Vec<_>>();
    values.sort();
    values.dedup();
    Ok(values)
}

async fn checkpoint_tracked_changes_before_merge(
    target_worktree_path: &Path,
    source_branch: &str,
) -> Result<Option<String>, String> {
    let tracked_paths = read_git_tracked_changed_paths(target_worktree_path).await?;
    if tracked_paths.is_empty() {
        return Ok(None);
    }

    run_git_checked(target_worktree_path, &["add".to_string(), "-u".to_string()]).await?;

    let staged_paths = run_git_capture(
        target_worktree_path,
        &[
            "diff".to_string(),
            "--cached".to_string(),
            "--name-only".to_string(),
        ],
    )
    .await?;
    if staged_paths.trim().is_empty() {
        return Ok(None);
    }

    let commit_message = format!(
        "merge-prep: checkpoint tracked changes before merging {}",
        sanitize_git_segment(source_branch)
    );
    run_git_checked(
        target_worktree_path,
        &[
            "commit".to_string(),
            "-m".to_string(),
            commit_message.to_string(),
        ],
    )
    .await?;

    let commit = run_git_capture(
        target_worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await?;
    Ok(Some(commit))
}

async fn auto_resolve_merge_conflicts(
    target_worktree_path: &Path,
    source_branch: &str,
    conflicts: &[String],
) -> Result<String, String> {
    if conflicts.is_empty() {
        return Err("자동 충돌 해소 대상 파일이 없습니다.".to_string());
    }

    let mut resolved_with_ours = Vec::<String>::new();
    let mut resolved_with_theirs = Vec::<String>::new();
    let mut unresolved = Vec::<String>::new();

    for path in conflicts {
        let prefer_ours = path.starts_with(".agentCompany/");
        let preferred_side = if prefer_ours { "--ours" } else { "--theirs" };
        let fallback_side = if prefer_ours { "--theirs" } else { "--ours" };

        let checkout_result = run_git_checked(
            target_worktree_path,
            &[
                "checkout".to_string(),
                preferred_side.to_string(),
                "--".to_string(),
                path.to_string(),
            ],
        )
        .await;

        let used_side = if checkout_result.is_ok() {
            preferred_side
        } else {
            let fallback = run_git_checked(
                target_worktree_path,
                &[
                    "checkout".to_string(),
                    fallback_side.to_string(),
                    "--".to_string(),
                    path.to_string(),
                ],
            )
            .await;
            if fallback.is_ok() {
                fallback_side
            } else {
                unresolved.push(path.to_string());
                continue;
            }
        };

        if run_git_checked(
            target_worktree_path,
            &["add".to_string(), "--".to_string(), path.to_string()],
        )
        .await
        .is_err()
        {
            unresolved.push(path.to_string());
            continue;
        }

        if used_side == "--ours" {
            resolved_with_ours.push(path.to_string());
        } else {
            resolved_with_theirs.push(path.to_string());
        }
    }

    if !unresolved.is_empty() {
        return Err(format!(
            "자동 충돌 해소 실패(unresolved={}): {}",
            unresolved.len(),
            summarize_paths(&unresolved, 8)
        ));
    }

    run_git_checked(
        target_worktree_path,
        &[
            "commit".to_string(),
            "-m".to_string(),
            format!(
                "merge: auto-resolved conflicts for {} (ours={}, theirs={})",
                sanitize_git_segment(source_branch),
                resolved_with_ours.len(),
                resolved_with_theirs.len()
            ),
        ],
    )
    .await?;

    run_git_capture(
        target_worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await
}

pub(super) async fn list_runtime_worktrees(
    workdir: &Path,
) -> Result<Vec<RuntimeWorktreeInfo>, String> {
    let root = workdir.join(WORKTREE_ROOT_DIR);
    if fs::metadata(&root).await.is_err() {
        return Ok(Vec::new());
    }

    let mut entries = fs::read_dir(&root)
        .await
        .map_err(|error| format!("worktree 루트 조회 실패({}): {}", root.display(), error))?;
    let mut items = Vec::new();

    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let metadata = match entry.metadata().await {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !metadata.is_dir() {
            continue;
        }

        let key = entry.file_name().to_string_lossy().to_string();
        let branch = read_git_current_branch(&path).await;
        let head = run_git_capture(
            &path,
            &[
                "rev-parse".to_string(),
                "--short".to_string(),
                "HEAD".to_string(),
            ],
        )
        .await
        .ok()
        .filter(|value| !value.trim().is_empty());

        items.push(RuntimeWorktreeInfo {
            key,
            path,
            branch,
            head,
        });
    }

    items.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(items)
}

pub(super) async fn remove_runtime_worktree_by_key(
    workdir: &Path,
    key: &str,
) -> Result<String, String> {
    let normalized_key = normalize_runtime_worktree_key(key)
        .ok_or_else(|| format!("유효하지 않은 worktree key입니다: {}", key))?;
    let path = build_runtime_worktree_path(workdir, &normalized_key);
    if fs::metadata(&path).await.is_err() {
        return Err(format!(
            "요청한 worktree가 존재하지 않습니다: {}",
            path.display()
        ));
    }

    let branch = read_git_current_branch(&path).await;
    remove_worktree_if_exists(workdir, &path).await?;

    if let Some(branch) = branch {
        let trimmed = branch.trim();
        if !trimmed.is_empty()
            && git_ref_exists(workdir, format!("refs/heads/{trimmed}").as_str()).await
        {
            let _ = run_git_checked(
                workdir,
                &["branch".to_string(), "-D".to_string(), trimmed.to_string()],
            )
            .await;
        }
    }

    Ok(format!(
        "key={} path={}",
        normalized_key,
        path.to_string_lossy()
    ))
}

pub(super) async fn prepare_runtime_worktree(
    workdir: &Path,
    base_branch: &str,
    work_id: &str,
) -> Result<RuntimeWorktreeSession, String> {
    run_git_checked(
        workdir,
        &["rev-parse".to_string(), "--is-inside-work-tree".to_string()],
    )
    .await?;

    let normalized_base = if base_branch.trim().is_empty() {
        "main".to_string()
    } else {
        base_branch.trim().to_string()
    };
    let base_ref = resolve_base_ref(workdir, &normalized_base).await?;

    let slug = sanitize_git_segment(work_id);
    let branch = format!("agent/work/{slug}");
    let worktree_path = build_runtime_worktree_path(workdir, &slug);
    if let Some(parent) = worktree_path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("worktree 상위 디렉터리 생성 실패: {}", error))?;
    }

    let _ = run_git_checked(workdir, &["worktree".to_string(), "prune".to_string()]).await;
    remove_worktree_if_exists(workdir, &worktree_path).await?;

    if git_ref_exists(workdir, format!("refs/heads/{branch}").as_str()).await {
        run_git_checked(
            workdir,
            &["branch".to_string(), "-D".to_string(), branch.clone()],
        )
        .await?;
    }

    run_git_checked(
        workdir,
        &[
            "worktree".to_string(),
            "add".to_string(),
            "-b".to_string(),
            branch.clone(),
            worktree_path.to_string_lossy().to_string(),
            base_ref.clone(),
        ],
    )
    .await?;

    Ok(RuntimeWorktreeSession {
        path: worktree_path,
        branch,
        base_branch: normalized_base,
        base_ref,
    })
}

pub(super) async fn recover_runtime_worktree_session(
    workdir: &Path,
    base_branch: &str,
    work_id: &str,
) -> Result<Option<RuntimeWorktreeSession>, String> {
    let slug = sanitize_git_segment(work_id);
    let expected_branch = format!("agent/work/{slug}");
    let worktree_path = build_runtime_worktree_path(workdir, &slug);
    if fs::metadata(&worktree_path).await.is_err() {
        return Ok(None);
    }

    run_git_checked(
        &worktree_path,
        &["rev-parse".to_string(), "--is-inside-work-tree".to_string()],
    )
    .await?;

    let mut branch = read_git_current_branch(&worktree_path)
        .await
        .unwrap_or_else(|| expected_branch.clone());
    if branch.trim().is_empty() {
        branch = expected_branch.clone();
    }

    if !git_ref_exists(workdir, format!("refs/heads/{branch}").as_str()).await {
        if git_ref_exists(workdir, format!("refs/heads/{expected_branch}").as_str()).await {
            branch = expected_branch.clone();
        } else {
            return Err(format!(
                "복구 가능한 task worktree branch를 찾지 못했습니다: {}",
                branch
            ));
        }
    }

    let normalized_base = if base_branch.trim().is_empty() {
        "main".to_string()
    } else {
        base_branch.trim().to_string()
    };
    let base_ref = resolve_base_ref(workdir, &normalized_base)
        .await
        .unwrap_or_else(|_| normalized_base.clone());

    Ok(Some(RuntimeWorktreeSession {
        path: worktree_path,
        branch,
        base_branch: normalized_base,
        base_ref,
    }))
}

pub(super) async fn cleanup_runtime_worktree(
    workdir: &Path,
    session: &RuntimeWorktreeSession,
) -> Result<(), String> {
    let mut issues = Vec::new();
    if let Err(error) = remove_worktree_if_exists(workdir, &session.path).await {
        issues.push(error);
    }

    if git_ref_exists(workdir, format!("refs/heads/{}", session.branch).as_str()).await
        && let Err(error) = run_git_checked(
            workdir,
            &[
                "branch".to_string(),
                "-D".to_string(),
                session.branch.clone(),
            ],
        )
        .await
    {
        issues.push(error);
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join(" | "))
    }
}

pub(super) async fn checkpoint_runtime_worktree_commit(
    worktree_path: &Path,
    message: &str,
) -> Result<Option<String>, String> {
    run_git_checked(worktree_path, &["add".to_string(), "-A".to_string()]).await?;

    let staged_paths = run_git_capture(
        worktree_path,
        &[
            "diff".to_string(),
            "--cached".to_string(),
            "--name-only".to_string(),
        ],
    )
    .await?;
    if staged_paths.trim().is_empty() {
        return Ok(None);
    }

    run_git_checked(
        worktree_path,
        &["commit".to_string(), "-m".to_string(), message.to_string()],
    )
    .await?;

    let commit = run_git_capture(
        worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await?;
    Ok(Some(commit))
}

pub(super) async fn merge_runtime_branch_into_worktree(
    target_worktree_path: &Path,
    source_branch: &str,
) -> Result<String, String> {
    let branch = source_branch.trim();
    if branch.is_empty() {
        return Err("병합 대상 branch가 비어 있습니다.".to_string());
    }

    let pre_merge_checkpoint =
        checkpoint_tracked_changes_before_merge(target_worktree_path, branch).await?;

    let merge_result = run_git_checked(
        target_worktree_path,
        &[
            "merge".to_string(),
            "--no-ff".to_string(),
            "--no-edit".to_string(),
            branch.to_string(),
        ],
    )
    .await;

    if let Err(error) = merge_result {
        let conflicts = read_git_conflict_paths(target_worktree_path).await;
        if !conflicts.is_empty() {
            match auto_resolve_merge_conflicts(target_worktree_path, branch, &conflicts).await {
                Ok(commit) => return Ok(commit),
                Err(resolve_error) => {
                    let _ = run_git_checked(
                        target_worktree_path,
                        &["merge".to_string(), "--abort".to_string()],
                    )
                    .await;
                    let checkpoint_info = pre_merge_checkpoint
                        .as_deref()
                        .map(|value| format!("preMergeCheckpoint={value}"))
                        .unwrap_or_else(|| "preMergeCheckpoint=-".to_string());
                    return Err(format!(
                        "branch 병합 실패({}) + 자동 충돌 해소 실패: {} (충돌 파일={} {})",
                        branch,
                        resolve_error,
                        summarize_paths(&conflicts, 8),
                        checkpoint_info
                    ));
                }
            }
        }

        let conflict_summary = if conflicts.is_empty() {
            "conflict 파일을 판독하지 못했습니다.".to_string()
        } else {
            format!("충돌 파일={}", summarize_paths(&conflicts, 8))
        };
        let checkpoint_info = pre_merge_checkpoint
            .as_deref()
            .map(|value| format!("preMergeCheckpoint={value}"))
            .unwrap_or_else(|| "preMergeCheckpoint=-".to_string());
        return Err(format!(
            "branch 병합 실패({}): {} ({}, {})",
            branch, error, conflict_summary, checkpoint_info
        ));
    }

    run_git_capture(
        target_worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await
}

pub(super) async fn finalize_runtime_worktree_merge(
    workdir: &Path,
    session: &RuntimeWorktreeSession,
    work_id: &str,
) -> Result<String, String> {
    let commit_message = format!(
        "work({}): stage execution result",
        sanitize_git_segment(work_id)
    );
    let task_commit =
        match checkpoint_runtime_worktree_commit(&session.path, &commit_message).await? {
            Some(commit) => commit,
            None => {
                run_git_capture(
                    &session.path,
                    &["rev-parse".to_string(), "HEAD".to_string()],
                )
                .await?
            }
        };

    ensure_local_base_branch(workdir, &session.base_branch).await?;

    let root_on_base_branch =
        read_git_current_branch(workdir).await.as_deref() == Some(session.base_branch.as_str());
    let (merged_commit, merge_mode) = if root_on_base_branch {
        if let Err(error) = ensure_merge_ready_worktree(workdir, &session.base_branch).await {
            let _ = cleanup_runtime_worktree(workdir, session).await;
            return Err(format!(
                "기준 브랜치 직접 병합 준비 실패(base={}): {}",
                session.base_branch, error
            ));
        }
        let merged_commit = match merge_runtime_branch_into_worktree(workdir, &session.branch).await
        {
            Ok(commit) => commit,
            Err(error) => {
                let _ = cleanup_runtime_worktree(workdir, session).await;
                return Err(format!(
                    "기준 브랜치 직접 병합 실패(base={} branch={}): {}",
                    session.base_branch, session.branch, error
                ));
            }
        };
        cleanup_runtime_worktree(workdir, session).await?;
        (merged_commit, "direct-root-branch")
    } else {
        let merge_key = format!("merge-{}", sanitize_git_segment(work_id));
        let merge_path = build_runtime_worktree_path(workdir, &merge_key);
        if let Some(parent) = merge_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|error| format!("merge worktree 상위 디렉터리 생성 실패: {}", error))?;
        }
        remove_worktree_if_exists(workdir, &merge_path).await?;

        run_git_checked(
            workdir,
            &[
                "worktree".to_string(),
                "add".to_string(),
                merge_path.to_string_lossy().to_string(),
                session.base_branch.clone(),
            ],
        )
        .await?;

        let merged_commit =
            match merge_runtime_branch_into_worktree(&merge_path, &session.branch).await {
                Ok(commit) => commit,
                Err(error) => {
                    let _ = remove_worktree_if_exists(workdir, &merge_path).await;
                    let _ = cleanup_runtime_worktree(workdir, session).await;
                    return Err(format!(
                        "worktree 병합 실패(base={} branch={} baseRef={}): {}",
                        session.base_branch, session.branch, session.base_ref, error
                    ));
                }
            };
        remove_worktree_if_exists(workdir, &merge_path).await?;
        cleanup_runtime_worktree(workdir, session).await?;
        (merged_commit, "merge-worktree")
    };

    Ok(format!(
        "baseBranch={} baseRef={} workBranch={} taskCommit={} mergedCommit={} mergeMode={}",
        session.base_branch,
        session.base_ref,
        session.branch,
        task_commit,
        merged_commit,
        merge_mode
    ))
}

pub(super) async fn read_git_changed_paths(workdir: &Path) -> Option<HashSet<String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("status")
        .arg("--porcelain")
        .arg("--untracked-files=all")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let mut paths = HashSet::new();
    for line in raw.lines() {
        let Some(path) = normalize_git_status_path(line) else {
            continue;
        };
        paths.insert(path);
    }

    Some(paths)
}

pub(super) async fn read_git_head_commit(workdir: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("rev-parse")
        .arg("HEAD")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let head = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if head.is_empty() { None } else { Some(head) }
}

pub(super) async fn read_git_current_branch(workdir: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("branch")
        .arg("--show-current")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if branch.is_empty() {
        None
    } else {
        Some(branch)
    }
}

/// Phase 23: REVIEW 단계용 git diff 컨텍스트를 읽는다.
/// `git diff HEAD~1 --stat` + 주요 변경 내용을 `max_chars`로 제한해 반환한다.
async fn read_review_diff_context(workdir: &Path, max_chars: usize) -> Option<String> {
    // --stat 요약
    let stat_out = Command::new("git")
        .args(["diff", "HEAD~1", "--stat", "--no-color"])
        .current_dir(workdir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !stat_out.status.success() {
        return None;
    }
    let stat_str = String::from_utf8_lossy(&stat_out.stdout);
    if stat_str.trim().is_empty() {
        return None;
    }

    // unified diff (처음 부분)
    let diff_out = Command::new("git")
        .args(["diff", "HEAD~1", "--unified=2", "--no-color"])
        .current_dir(workdir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    let diff_str = String::from_utf8_lossy(&diff_out.stdout);

    // stat + diff 결합, 최대 max_chars 제한
    let combined = format!(
        "## Diff stat\n{}\n## Diff content\n{}",
        stat_str.trim(),
        diff_str.trim()
    );
    Some(truncate_with_ellipsis(&combined, max_chars).to_string())
}

pub(super) async fn classify_committed_work_changes(
    workdir: &Path,
    before_head: Option<&str>,
    after_head: Option<&str>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let Some(before_head) = before_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let Some(after_head) = after_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    if before_head == after_head {
        return (Vec::new(), Vec::new(), Vec::new());
    }

    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("diff")
        .arg("--name-only")
        .arg("--find-renames")
        .arg("--diff-filter=ACDMRTUXB")
        .arg(before_head)
        .arg(after_head)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await;

    let Ok(output) = output else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    if !output.status.success() {
        return (Vec::new(), Vec::new(), Vec::new());
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let mut source_paths = HashSet::new();
    let mut artifact_paths = HashSet::new();
    let mut runtime_internal_paths = HashSet::new();
    for raw_line in raw.lines() {
        let path = raw_line.trim();
        if path.is_empty() {
            continue;
        }
        classify_work_change_path(
            path,
            work_id,
            &mut source_paths,
            &mut artifact_paths,
            &mut runtime_internal_paths,
        );
    }

    finalize_classified_paths(source_paths, artifact_paths, runtime_internal_paths)
}

fn summarize_head_range(
    before_head: Option<&str>,
    after_head: Option<&str>,
    short_len: usize,
) -> String {
    let Some(before_head) = before_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return "-".to_string();
    };
    let Some(after_head) = after_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return "-".to_string();
    };
    if before_head == after_head {
        return "unchanged".to_string();
    }

    let short = |value: &str| value.chars().take(short_len.max(4)).collect::<String>();
    format!("{}..{}", short(before_head), short(after_head))
}

pub(super) async fn read_git_changed_path_fingerprints(
    workdir: &Path,
    paths: &HashSet<String>,
) -> HashMap<String, u64> {
    let mut fingerprints = HashMap::with_capacity(paths.len());
    for path in paths {
        let fingerprint = compute_path_fingerprint(workdir, path).await;
        fingerprints.insert(path.clone(), fingerprint);
    }
    fingerprints
}

pub(super) fn classify_new_work_changes(
    before: &HashSet<String>,
    after: &HashSet<String>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut source_paths = HashSet::new();
    let mut artifact_paths = HashSet::new();
    let mut runtime_internal_paths = HashSet::new();

    for path in after.difference(before) {
        classify_work_change_path(
            path,
            work_id,
            &mut source_paths,
            &mut artifact_paths,
            &mut runtime_internal_paths,
        );
    }

    finalize_classified_paths(source_paths, artifact_paths, runtime_internal_paths)
}

pub(super) async fn classify_new_work_changes_with_fingerprints(
    workdir: &Path,
    before: &HashSet<String>,
    after: &HashSet<String>,
    before_fingerprints: &HashMap<String, u64>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (base_source_paths, base_artifact_paths, base_runtime_internal_paths) =
        classify_new_work_changes(before, after, work_id);

    let mut source_paths = base_source_paths.into_iter().collect::<HashSet<_>>();
    let mut artifact_paths = base_artifact_paths.into_iter().collect::<HashSet<_>>();
    let mut runtime_internal_paths = base_runtime_internal_paths
        .into_iter()
        .collect::<HashSet<_>>();

    for path in before.intersection(after) {
        let before_fingerprint = before_fingerprints.get(path).copied().unwrap_or_default();
        let after_fingerprint = compute_path_fingerprint(workdir, path).await;
        if before_fingerprint == after_fingerprint {
            continue;
        }

        classify_work_change_path(
            path,
            work_id,
            &mut source_paths,
            &mut artifact_paths,
            &mut runtime_internal_paths,
        );
    }

    finalize_classified_paths(source_paths, artifact_paths, runtime_internal_paths)
}

pub(super) fn summarize_paths(paths: &[String], max_items: usize) -> String {
    if paths.is_empty() {
        return "-".to_string();
    }

    let shown = paths
        .iter()
        .take(max_items)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if paths.len() <= max_items {
        return shown;
    }

    format!("{shown} ... (+{} more)", paths.len() - max_items)
}

pub(super) fn collect_forbidden_template_source_paths(paths: &[String]) -> Vec<String> {
    let mut forbidden_paths = paths
        .iter()
        .filter(|path| is_forbidden_template_source_path(path))
        .cloned()
        .collect::<Vec<_>>();
    forbidden_paths.sort();
    forbidden_paths.dedup();
    forbidden_paths
}

fn normalize_git_status_path(line: &str) -> Option<String> {
    let trimmed = line.trim_end();
    if trimmed.len() < 4 {
        return None;
    }

    let mut candidate = trimmed[3..].trim();
    if candidate.is_empty() {
        return None;
    }

    if let Some((_, renamed_to)) = candidate.rsplit_once(" -> ") {
        candidate = renamed_to.trim();
    }

    let normalized = candidate.trim_matches('"').trim();
    if normalized.is_empty() {
        return None;
    }

    Some(normalized.to_string())
}

fn classify_work_change_path(
    path: &str,
    work_id: &str,
    source_paths: &mut HashSet<String>,
    artifact_paths: &mut HashSet<String>,
    runtime_internal_paths: &mut HashSet<String>,
) {
    if is_runtime_internal_mutation_path(path) {
        runtime_internal_paths.insert(path.to_string());
        return;
    }

    if is_runtime_internal_output_capture_path(path, work_id) {
        runtime_internal_paths.insert(path.to_string());
        return;
    }

    if is_work_output_artifact_path(path, work_id) {
        artifact_paths.insert(path.to_string());
        return;
    }

    if path.starts_with(".agentCompany/") {
        return;
    }

    source_paths.insert(path.to_string());
}

fn finalize_classified_paths(
    source_paths: HashSet<String>,
    artifact_paths: HashSet<String>,
    runtime_internal_paths: HashSet<String>,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut source_paths = source_paths.into_iter().collect::<Vec<_>>();
    let mut artifact_paths = artifact_paths.into_iter().collect::<Vec<_>>();
    let mut runtime_internal_paths = runtime_internal_paths.into_iter().collect::<Vec<_>>();

    source_paths.sort();
    artifact_paths.sort();
    runtime_internal_paths.sort();

    (source_paths, artifact_paths, runtime_internal_paths)
}

async fn compute_path_fingerprint(workdir: &Path, relative_path: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    relative_path.hash(&mut hasher);

    let full_path = workdir.join(relative_path);
    match fs::read(&full_path).await {
        Ok(content) => {
            "file".hash(&mut hasher);
            content.hash(&mut hasher);
            hasher.finish()
        }
        Err(_) => match fs::symlink_metadata(&full_path).await {
            Ok(metadata) => {
                "meta".hash(&mut hasher);
                metadata.len().hash(&mut hasher);
                metadata.file_type().is_dir().hash(&mut hasher);
                metadata.file_type().is_symlink().hash(&mut hasher);
                let modified = metadata
                    .modified()
                    .ok()
                    .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
                    .map(|value| value.as_nanos())
                    .unwrap_or_default();
                modified.hash(&mut hasher);
                hasher.finish()
            }
            Err(_) => {
                "missing".hash(&mut hasher);
                hasher.finish()
            }
        },
    }
}

fn is_runtime_internal_mutation_path(path: &str) -> bool {
    path.starts_with(".agentCompany/state/")
        || path.starts_with(".agentCompany/logs/")
        || path.starts_with(".agentCompany/tasks/")
}

fn is_work_output_artifact_path(path: &str, work_id: &str) -> bool {
    path.starts_with(&format!(".agentCompany/work/{}/", work_id))
}

fn is_runtime_internal_output_capture_path(path: &str, work_id: &str) -> bool {
    path.starts_with(&format!(".agentCompany/work/{}/", work_id))
        && path.ends_with(&format!("/{}", RUNTIME_STDOUT_CAPTURE_FILE))
}

fn is_forbidden_template_source_path(path: &str) -> bool {
    FORBIDDEN_TEMPLATE_SOURCE_PREFIXES.iter().any(|prefix| {
        if let Some(root) = prefix.strip_suffix('/') {
            path == root || path.starts_with(prefix)
        } else {
            path == *prefix || path.starts_with(prefix)
        }
    })
}

/// P4: 실패 메시지에서 원인 종류를 분류한다.
fn detect_failure_kind(reason: &str) -> RuntimeFailureKind {
    if let Some(kind) = parse_failure_kind(reason) {
        return kind;
    }
    for reason_code in parse_reason_codes(reason) {
        if let Some(kind) = normalize_failure_kind_value(&reason_code) {
            return kind;
        }
    }

    let lowered = reason.to_lowercase();
    if lowered.contains("rag context") && (lowered.contains("누락") || lowered.contains("비어"))
    {
        RuntimeFailureKind::RagContextMissing
    } else if lowered.contains("범위 밖") || lowered.contains("outofscope") {
        RuntimeFailureKind::ScopeViolation
    } else if lowered.contains("적중률 미달") {
        RuntimeFailureKind::TargetFileCoverageLow
    } else if lowered.contains("검증 명령을 확인할 수 없습니다") {
        RuntimeFailureKind::VerificationCommandMissing
    } else if lowered.contains("검증 명령 실행 준비 실패") {
        RuntimeFailureKind::VerificationCommandSpawnFailed
    } else if lowered.contains("검증 타임아웃") {
        RuntimeFailureKind::VerificationCommandTimeout
    } else if lowered.contains("검증 명령 실행 실패") || lowered.contains("검증 실패") {
        RuntimeFailureKind::VerificationCommandFailed
    } else if lowered.contains("lead handoff") {
        RuntimeFailureKind::LeadHandoffInvalid
    } else if lowered.contains("structured fields 누락") {
        RuntimeFailureKind::DirectiveFieldMissing
    } else if lowered.contains("execution-plan.md") {
        RuntimeFailureKind::PlanArtifactMissing
    } else if lowered.contains("브랜치 변경") || lowered.contains("branch changed") {
        RuntimeFailureKind::BranchChanged
    } else if lowered.contains("루트 템플릿")
        || lowered.contains("knowledge-base/")
        || lowered.contains("rag-agent-core/")
    {
        RuntimeFailureKind::ForbiddenTemplate
    } else if lowered.contains("소스 파일") && lowered.contains("artifact") {
        RuntimeFailureKind::ArtifactOnly
    } else {
        RuntimeFailureKind::Unknown
    }
}

/// 최근 에피소드들의 insights를 최신성 가중치 랭킹으로 조합한다 (Phase 22).
/// - dedup + 최신성 가중치(≤7d×1.0, ≤30d×0.7, >30d×0.3)
/// - insights가 모두 비어있으면 None 반환
/// - 500자 상한 적용
fn format_past_insights_block(
    episodes: &[super::experience_store::EpisodeRecord],
) -> Option<String> {
    let ranked = super::experience_store::ranked_insights_with_decay(episodes, 10);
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
fn format_directive_history_block(
    episodes: &[super::experience_store::EpisodeRecord],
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
fn format_review_checklist_block(
    episodes: &[super::experience_store::EpisodeRecord],
) -> Option<String> {
    if episodes.is_empty() {
        return None;
    }
    let kinds = super::experience_store::extract_failure_kinds(episodes);
    if kinds.is_empty() {
        return None;
    }
    let items = super::experience_store::failure_kinds_to_review_checklist(&kinds);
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
fn format_failure_hints_block(
    episodes: &[super::experience_store::EpisodeRecord],
) -> Option<String> {
    if episodes.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = Vec::new();
    for ep in episodes {
        // failure_kind 추출 (tagged_failure 형식 "failureKind=XYZ ...")
        let kind = if let super::experience_store::EpisodeOutcome::Failed { reason } = &ep.outcome {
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

/// Phase 20: WORK 단계 컨텍스트 품질을 0-100으로 채점한다.
/// - RAG excerpt 있음: +30
/// - PLAN context 있음: +40
/// - Code context 있음: +30
fn score_work_context(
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
fn score_plan_quality(content: &str) -> u32 {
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

/// PLAN 단계에서 유사 directive 에피소드의 교훈을 포맷 (Phase 15 + Phase 21).
fn format_cross_directive_block(
    episodes: &[super::experience_store::EpisodeRecord],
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
fn format_learned_verifications_block(commands: &[String]) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::{
        RuntimeFailureKind, classify_changed_paths_by_fingerprints,
        collect_forbidden_template_source_paths, collect_out_of_scope_source_paths,
        compute_target_file_hit_ratio, detect_failure_kind, parse_reason_codes, tagged_failure,
    };
    use std::collections::HashMap;

    #[test]
    fn classify_changed_paths_by_fingerprints_detects_added_modified_and_removed() {
        let before = HashMap::from([
            ("a.txt".to_string(), 1_u64),
            ("b.txt".to_string(), 2_u64),
            ("c.txt".to_string(), 3_u64),
        ]);
        let after = HashMap::from([
            ("b.txt".to_string(), 5_u64),
            ("c.txt".to_string(), 3_u64),
            ("d.txt".to_string(), 7_u64),
        ]);

        let changed = classify_changed_paths_by_fingerprints(&before, &after);
        assert_eq!(
            changed,
            vec![
                "a.txt".to_string(),
                "b.txt".to_string(),
                "d.txt".to_string()
            ]
        );
    }

    #[test]
    fn classify_changed_paths_by_fingerprints_returns_empty_when_identical() {
        let before = HashMap::from([("x.log".to_string(), 10_u64), ("y.log".to_string(), 11_u64)]);
        let after = HashMap::from([("x.log".to_string(), 10_u64), ("y.log".to_string(), 11_u64)]);

        let changed = classify_changed_paths_by_fingerprints(&before, &after);
        assert!(changed.is_empty());
    }

    #[test]
    fn collect_forbidden_template_source_paths_detects_root_templates_only() {
        let paths = vec![
            "src/main.rs".to_string(),
            ".agentCompany/knowledge-base/history/plans/a.md".to_string(),
            "knowledge-base".to_string(),
            "knowledge-base/history/plans/work-a.md".to_string(),
            "rag-agent-core/context-model/query-patterns.md".to_string(),
            "knowledge-base/technical/ops.md".to_string(),
        ];

        let forbidden = collect_forbidden_template_source_paths(&paths);
        assert_eq!(
            forbidden,
            vec![
                "knowledge-base".to_string(),
                "knowledge-base/history/plans/work-a.md".to_string(),
                "knowledge-base/technical/ops.md".to_string(),
                "rag-agent-core/context-model/query-patterns.md".to_string()
            ]
        );
    }

    #[test]
    fn collect_out_of_scope_source_paths_matches_glob_and_exact_paths() {
        let changed = vec![
            "web/src/app/routes/dashboard.tsx".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "README.md".to_string(),
        ];
        let scope = vec![
            "web/src/**".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
        ];
        let out = collect_out_of_scope_source_paths(&changed, &scope);
        assert_eq!(out, vec!["README.md".to_string()]);
    }

    #[test]
    fn collect_out_of_scope_source_paths_detects_runtime_control_web_deviation() {
        let changed = vec![
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "web/src/features/runtime-control/api/runtime-api.ts".to_string(),
            "web/src/features/runtime-control/model/runtime-types.ts".to_string(),
        ];
        let scope = vec![
            "mcp-server/src/application/dto/runtime.rs".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "mcp-server/src/application/usecases/runtime_control/auto_stage_executor.rs"
                .to_string(),
            "mcp-server/src/application/usecases/runtime_control/reporting.rs".to_string(),
        ];

        let out = collect_out_of_scope_source_paths(&changed, &scope);
        assert_eq!(
            out,
            vec![
                "web/src/features/runtime-control/api/runtime-api.ts".to_string(),
                "web/src/features/runtime-control/model/runtime-types.ts".to_string()
            ]
        );
    }

    #[test]
    fn detect_failure_kind_recognizes_scope_and_verification_markers() {
        assert_eq!(
            detect_failure_kind(
                "failureKind=RagContextMissing reasonCodes=[RagContextMissing] RAG context 누락",
            ),
            super::RuntimeFailureKind::RagContextMissing
        );
        assert_eq!(
            detect_failure_kind("failureKind=ScopeViolation targetFiles 범위를 벗어난 변경"),
            super::RuntimeFailureKind::ScopeViolation
        );
        assert_eq!(
            detect_failure_kind("failureKind=VerificationCommandFailed command=`cargo test`"),
            super::RuntimeFailureKind::VerificationCommandFailed
        );
        assert_eq!(
            detect_failure_kind("failureKind=LeadHandoffInvalid work-breakdown.md 필수 포맷 누락"),
            super::RuntimeFailureKind::LeadHandoffInvalid
        );
        assert_eq!(
            detect_failure_kind("failureKind=verification_command_failed detail=exit=1"),
            super::RuntimeFailureKind::VerificationCommandFailed
        );
        assert_eq!(
            detect_failure_kind("reasonCodes=[ragmissing] context 누락"),
            super::RuntimeFailureKind::RagContextMissing
        );
    }

    #[test]
    fn parse_reason_codes_normalizes_aliases_and_deduplicates() {
        let reason =
            "검증 실패 reasonCodes=[ragmissing,RagContextMissing,out_of_scope_path] detail=...";
        let reason_codes = parse_reason_codes(reason);
        assert_eq!(
            reason_codes,
            vec![
                "RagContextMissing".to_string(),
                "OutOfScopePath".to_string()
            ]
        );
    }

    #[test]
    fn parse_reason_codes_reads_singular_reason_code_marker() {
        let reason = "검증 실패 reasonCode=followup_auto_submit_failed detail=timeout";
        let reason_codes = parse_reason_codes(reason);
        assert_eq!(
            reason_codes,
            vec!["FollowUpDirectiveSubmitFailed".to_string()]
        );
    }

    #[test]
    fn tagged_failure_preserves_scope_violation_reason_code() {
        let reason = tagged_failure(
            RuntimeFailureKind::ScopeViolation,
            "targetFiles 범위를 벗어난 변경 감지. outOfScope=web/src/features/runtime-control/api/runtime-api.ts",
        );
        let reason_codes = parse_reason_codes(&reason);
        assert!(reason.contains("failureKind=ScopeViolation"));
        assert_eq!(reason_codes, vec!["ScopeViolation".to_string()]);
    }

    #[test]
    fn compute_target_file_hit_ratio_supports_glob_patterns() {
        let changed = vec![
            "web/src/app/routes/dashboard.tsx".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
        ];
        let targets = vec![
            "web/src/**".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "web/src/features/runtime-control/**".to_string(),
        ];
        let ratio = compute_target_file_hit_ratio(&targets, &changed);
        assert!((ratio - (2.0 / 3.0)).abs() < f64::EPSILON);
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

// ── Phase 36: PLAN 복잡도 기반 워크스트림 구조 힌트 ──────────────────────────

/// 작업 복잡도를 분석해 PLAN 단계 워크스트림 구조 힌트 블록을 반환한다 (Phase 36).
/// 파일 수 + DoD 수 + 목표 단어 수 기반으로 권장 workstream 수를 제안한다.
pub(super) fn build_workstream_complexity_block(task: &WorkTask) -> Option<String> {
    let file_count = task.target_files.len();
    let dod_count = task.dod.len();
    let goal_words = task
        .goal
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .count();
    let title_words = task.title.split_whitespace().count();
    let score = file_count * 3 + dod_count * 4 + (title_words + goal_words) / 8;

    if score < 8 {
        // 단순 작업 — 워크스트림 힌트 불필요
        return None;
    }

    let ws_count = if score >= 20 { 3 } else { 2 };
    let template = if ws_count == 3 {
        "작업 복잡도가 높습니다 — 3개 병렬 Workstream을 권장합니다.\n\
| Workstream | Owner | 파일 범위 |\n\
|---|---|---|\n\
| WS-1 [백엔드/API] | `backend-member` | src/api/ 또는 backend/ |\n\
| WS-2 [프론트엔드/UI] | `frontend-member` | src/ui/ 또는 web/ |\n\
| WS-3 [테스트/검증] | `quality-member` | tests/ 또는 src/tests/ |\n\
실제 git ls-files 결과 기반으로 경로를 조정하세요."
    } else {
        "작업이 두 영역으로 분리 가능합니다 — 2개 병렬 Workstream을 권장합니다.\n\
| Workstream | Owner | 파일 범위 |\n\
|---|---|---|\n\
| WS-1 [구현] | `impl-member` | 핵심 구현 파일 경로 |\n\
| WS-2 [검증] | `quality-member` | 테스트/검증 파일 경로 |\n\
Owner는 git ls-files로 확인한 실제 경로를 기반으로 조정하세요."
    };

    Some(format!(
        "복잡도 분석: 파일수={file_count} DoD수={dod_count} 점수={score}/40\n{template}"
    ))
}

// ── Phase 37: REVIEW diff stat 전용 블록 ────────────────────────────────────

/// `git diff HEAD~1 --numstat` 결과를 파일별 +lines/-lines 통계로 반환한다 (Phase 37).
/// Phase 23의 전체 diff와 달리 숫자 통계만 반환해 REVIEW 프롬프트 최상단에 주입한다.
pub(super) async fn read_diff_stat_summary(workdir: &Path) -> Option<String> {
    let numstat_out = Command::new("git")
        .args(["diff", "HEAD~1", "--numstat", "--no-color"])
        .current_dir(workdir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;

    if !numstat_out.status.success() {
        return None;
    }

    let numstat = String::from_utf8_lossy(&numstat_out.stdout);
    let mut total_added: u64 = 0;
    let mut total_removed: u64 = 0;
    let mut file_lines: Vec<String> = Vec::new();

    for line in numstat.lines().take(30) {
        let parts: Vec<&str> = line.splitn(3, '\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let added = parts[0].parse::<u64>().unwrap_or(0);
        let removed = parts[1].parse::<u64>().unwrap_or(0);
        let file_path = parts[2].trim();
        total_added += added;
        total_removed += removed;
        file_lines.push(format!("  +{added} -{removed}  {file_path}"));
    }

    if file_lines.is_empty() {
        return None;
    }

    Some(format!(
        "총 {}개 파일 변경 | 추가 +{total_added}줄 / 삭제 -{total_removed}줄\n{}",
        file_lines.len(),
        file_lines.join("\n")
    ))
}

// ── Phase 38: WORK stdout 검증 명령 자동 추출 ────────────────────────────────

/// WORK 단계 stdout에서 실행된 검증 명령어를 패턴 매칭으로 추출한다 (Phase 38).
/// `task.verification_commands`와 합산해 `save_learned_verifications`에 전달한다.
pub(super) fn extract_verified_commands_from_stdout(
    stdout: &str,
    base_commands: &[String],
) -> Vec<String> {
    // 알려진 테스트/빌드 커맨드 prefix 목록
    const CMD_PREFIXES: &[&str] = &[
        "cargo test",
        "cargo check",
        "cargo build",
        "cargo clippy",
        "npm test",
        "npm run test",
        "npm run build",
        "npm run check",
        "yarn test",
        "yarn build",
        "pytest",
        "python -m pytest",
        "make test",
        "make build",
        "uv run",
        "bun test",
        "bun run",
        "go test",
        "deno test",
    ];

    let mut found: Vec<String> = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.len() > 200 {
            continue;
        }
        // 쉘 프롬프트나 로그 접두사 제거 후 실제 명령어 추출
        let raw_cmd = trimmed.trim_start_matches(['$', '>', '#']).trim();
        for prefix in CMD_PREFIXES {
            if raw_cmd.starts_with(prefix) {
                let cmd = raw_cmd.to_string();
                if !found.contains(&cmd) {
                    found.push(cmd);
                }
                break;
            }
        }
        if found.len() >= 5 {
            break;
        }
    }

    // base_commands(task.verification_commands)도 포함
    for cmd in base_commands {
        let cmd = cmd.trim().to_string();
        if !cmd.is_empty() && !found.contains(&cmd) {
            found.push(cmd);
        }
    }

    found.truncate(10);
    found
}

// ── Phase 40: WORK 진행률 이벤트 스트리밍 ────────────────────────────────────

/// WORK 단계 완료 후 stdout 캡처 파일을 분석해 진행 이벤트를 WebSocket으로 방출한다 (Phase 40).
/// 파일 변경·테스트 결과·오류 감지 패턴을 인식해 summary 이벤트를 전송한다.
pub(super) async fn emit_work_progress_events(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir_string: &str,
    agent_id: &str,
    stdout_capture_path: &Path,
) {
    let Ok(content) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };

    if content.trim().is_empty() {
        return;
    }

    let mut file_events: Vec<String> = Vec::new();
    let mut test_events: Vec<String> = Vec::new();
    let mut error_events: Vec<String> = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // 파일 생성/수정 감지
        if (trimmed.contains("Writing")
            || trimmed.contains("Created")
            || trimmed.contains("Modified")
            || trimmed.contains("Wrote")
            || trimmed.contains("Saved"))
            && (trimmed.contains('/') || trimmed.contains('.'))
        {
            let summary = truncate_with_ellipsis(trimmed, 100).to_string();
            if !file_events.contains(&summary) {
                file_events.push(summary);
            }
        }
        // 테스트 통과 감지
        else if trimmed.contains("test result: ok")
            || trimmed.contains("tests passed")
            || trimmed.contains("All tests passed")
            || trimmed.contains("PASSED")
            || (trimmed.contains("✓") && !trimmed.contains("error"))
        {
            let summary = truncate_with_ellipsis(trimmed, 100).to_string();
            if !test_events.contains(&summary) {
                test_events.push(summary);
            }
        }
        // 오류 감지
        else if trimmed.starts_with("error[")
            || trimmed.starts_with("error:")
            || trimmed.contains("FAILED")
            || (trimmed.contains("✗") && !trimmed.is_empty())
        {
            let summary = truncate_with_ellipsis(trimmed, 100).to_string();
            if !error_events.contains(&summary) {
                error_events.push(summary);
            }
        }

        if file_events.len() + test_events.len() + error_events.len() >= 20 {
            break;
        }
    }

    // 파일 변경 이벤트 (최대 5개 요약)
    if !file_events.is_empty() {
        let summary = format!(
            "[Phase 40] 파일 변경 {} 건: {}",
            file_events.len(),
            file_events
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ")
        );
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            agent_id,
            "work-progress",
            "system",
            summary,
        );
    }

    // 테스트 결과 이벤트
    if !test_events.is_empty() {
        let summary = format!(
            "[Phase 40] 테스트 통과 {} 건: {}",
            test_events.len(),
            test_events.first().map(|s| s.as_str()).unwrap_or("")
        );
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            agent_id,
            "work-progress",
            "system",
            summary,
        );
    }

    // 오류 이벤트 (있는 경우)
    if !error_events.is_empty() {
        let summary = format!(
            "[Phase 40] 오류 감지 {} 건: {}",
            error_events.len(),
            error_events.first().map(|s| s.as_str()).unwrap_or("")
        );
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            agent_id,
            "work-progress",
            "system",
            summary,
        );
    }
}

// ── Phase 47: WORK stdout 라인 스트리밍 ───────────────────────────────────────

/// WORK 단계 완료 후 stdout 캡처에서 의미 있는 라인을 필터링해 WebSocket으로 전송한다 (Phase 47).
/// 함수/타입 선언, 오류, 경고, 테스트 결과, 빌드 명령 관련 라인을 최대 30개 추출한다.
pub(super) async fn stream_work_stdout_lines(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir: &str,
    agent_id: &str,
    stdout_capture_path: &Path,
) {
    let Ok(stdout) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };

    if stdout.trim().is_empty() {
        return;
    }

    let mut meaningful_lines: Vec<String> = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        // skip blank / very short
        if trimmed.len() < 5 {
            continue;
        }
        // meaningful content keywords / extensions
        let is_meaningful = trimmed.contains("fn ")
            || trimmed.contains("pub ")
            || trimmed.contains("impl ")
            || trimmed.contains("struct ")
            || trimmed.contains("mod ")
            || trimmed.contains("use ")
            || trimmed.to_lowercase().contains("error")
            || trimmed.to_lowercase().contains("warning")
            || trimmed.to_lowercase().contains("test")
            || trimmed.contains("PASS")
            || trimmed.contains("FAIL")
            || trimmed.eq_ignore_ascii_case("ok")
            || trimmed.to_lowercase().contains("cargo")
            || trimmed.to_lowercase().contains("npm")
            || trimmed.to_lowercase().contains("pytest")
            || trimmed.ends_with(".rs")
            || trimmed.ends_with(".ts")
            || trimmed.ends_with(".tsx")
            || trimmed.ends_with(".py")
            || trimmed.contains(".rs:")
            || trimmed.contains(".ts:")
            || trimmed.contains(".tsx:")
            || trimmed.contains(".py:");

        if is_meaningful {
            meaningful_lines.push(truncate_with_ellipsis(trimmed, 120).to_string());
        }
        if meaningful_lines.len() >= 30 {
            break;
        }
    }

    if meaningful_lines.is_empty() {
        return;
    }

    let payload = serde_json::json!({
        "type": "work:stdout-stream",
        "workdir": workdir,
        "agentId": agent_id,
        "lines": meaningful_lines,
        "timestamp": chrono::Utc::now().to_rfc3339(),
    });
    let _ = push_tx.send(super::WsPushEvent {
        workdir: Some(workdir.to_string()),
        payload,
    });
}

// ── Phase 48: COMPOUND 병합 충돌 자동 감지 ────────────────────────────────────

/// COMPOUND 단계에서 git status를 확인해 병합 충돌이 있으면 해결 힌트를 반환한다 (Phase 48).
/// stdout에서도 충돌 마커(<<<<<<<, =======, >>>>>>>)를 검사한다.
pub(super) async fn detect_and_hint_merge_conflicts(
    workdir: &Path,
    stdout: &str,
) -> Option<String> {
    // git status --short 실행
    let git_status = tokio::process::Command::new("git")
        .args(["status", "--short"])
        .current_dir(workdir)
        .output()
        .await
        .ok()?;

    let status_output = String::from_utf8_lossy(&git_status.stdout).to_string();

    // 충돌 파일 감지 (UU, AA, DD, AU, UA 접두사)
    let mut conflicted_files: Vec<String> = Vec::new();
    for line in status_output.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("UU ")
            || trimmed.starts_with("AA ")
            || trimmed.starts_with("DD ")
            || trimmed.starts_with("AU ")
            || trimmed.starts_with("UA ")
        {
            let file_name = trimmed[3..].trim().to_string();
            if !file_name.is_empty() {
                conflicted_files.push(file_name);
            }
        }
    }

    // stdout에서 충돌 마커 확인
    let stdout_has_conflict_markers =
        stdout.contains("<<<<<<<") || stdout.contains("=======") || stdout.contains(">>>>>>>");

    if conflicted_files.is_empty() && !stdout_has_conflict_markers {
        return None;
    }

    let files_list = if conflicted_files.is_empty() {
        "(stdout에서 충돌 마커 감지됨, 파일 불명)".to_string()
    } else {
        conflicted_files
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };

    Some(format!(
        "[병합 충돌 감지됨]\n\
        충돌 파일: {files_list}\n\
        해결 방법:\n\
        1. git checkout --theirs <file> 또는 git checkout --ours <file>\n\
        2. 충돌 마커(<<<<<<<, =======, >>>>>>>) 수동 제거\n\
        3. git add <file> && git commit -m \"fix: resolve merge conflicts\""
    ))
}

// ── Phase 43: Structured Plan YAML 파서 ──────────────────────────────────────
/// execution-plan.md의 `## Structured Plan` 섹션 아래 ```yaml 블록을 파싱한다.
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

// ── Phase 48: WORK 단계 parsed-plan.json 보강 헬퍼 ──────────────────────────
/// PLAN 단계에서 저장한 parsed-plan.json을 읽어 WORK 프롬프트 보강용 문자열을 반환한다.
/// {workdir}/.agentCompany/work/{work_id}/plan/*/parsed-plan.json 에서 검색한다.
async fn load_parsed_plan_supplement(workdir: &Path, work_id: &str) -> Option<String> {
    let plan_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let mut entries = tokio::fs::read_dir(&plan_dir).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let parsed_path = entry.path().join("parsed-plan.json");
        if let Ok(content) = tokio::fs::read_to_string(&parsed_path).await {
            if let Ok(parsed) = serde_json::from_str::<ParsedPlan>(&content) {
                let mut parts: Vec<String> = vec![
                    "[PLAN 단계 구조화 계획 — 정밀 파일 범위 및 검증 명령 (Phase 48)]".to_string(),
                ];
                if !parsed.target_files.is_empty() {
                    parts.push(format!("target_files: {}", parsed.target_files.join(", ")));
                }
                if !parsed.verification.is_empty() {
                    parts.push(format!("verification: {}", parsed.verification.join("; ")));
                }
                if !parsed.workstreams.is_empty() {
                    let ws_str: Vec<String> = parsed
                        .workstreams
                        .iter()
                        .map(|ws| {
                            format!(
                                "{} → owner={} files={}",
                                ws.id,
                                ws.owner,
                                ws.files.join(",")
                            )
                        })
                        .collect();
                    parts.push(format!("workstreams: {}", ws_str.join("; ")));
                }
                return Some(parts.join("\n"));
            }
        }
    }
    None
}

// ── Phase 49: chief-brief.md 자동 생성 헬퍼 ─────────────────────────────────
/// ParsedPlan에서 human-readable chief-brief.md 내용을 생성한다.
fn generate_chief_brief_from_parsed(plan: &ParsedPlan, task_title: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("# Chief Brief: {}", task_title));
    lines.push(String::new());
    if !plan.target_files.is_empty() {
        lines.push("## 목표 파일 범위".to_string());
        for f in &plan.target_files {
            lines.push(format!("- `{}`", f));
        }
    }
    if !plan.verification.is_empty() {
        lines.push(String::new());
        lines.push("## 검증 명령".to_string());
        for v in &plan.verification {
            lines.push(format!("- `{}`", v));
        }
    }
    if !plan.workstreams.is_empty() {
        lines.push(String::new());
        lines.push("## Workstream 분배".to_string());
        lines.push("| ID | Owner | 파일 범위 |".to_string());
        lines.push("|---|---|---|".to_string());
        for ws in &plan.workstreams {
            lines.push(format!(
                "| {} | {} | {} |",
                ws.id,
                ws.owner,
                ws.files.join(", ")
            ));
        }
    }
    lines.push(String::new());
    lines.push("_자동 생성: Chief PLAN 산출물에서 추출 (Phase 49)_".to_string());
    lines.join("\n")
}

// ── Phase 53 + R6: lead/member용 chief-brief.md + debate-summary.md 로더 ──────
/// PLAN 단계에서 chief가 생성한 chief-brief.md를 읽어 반환한다 (Phase 53).
/// R6: debate-summary.md도 검색하여 합산한다.
/// {workdir}/.agentCompany/work/{work_id}/plan/*/chief-brief.md 를 검색한다.
async fn load_chief_brief_for_subordinate(workdir: &Path, work_id: &str) -> Option<String> {
    let plan_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let mut result_parts: Vec<String> = Vec::new();

    // 1) chief-brief.md (기존)
    if let Ok(mut entries) = tokio::fs::read_dir(&plan_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let brief_path = entry.path().join("chief-brief.md");
            if let Ok(content) = tokio::fs::read_to_string(&brief_path).await {
                if !content.trim().is_empty() {
                    result_parts.push(format!(
                        "[Chief Brief — lead/member 참조용 (Phase 53)]\n{}",
                        content.trim()
                    ));
                    break;
                }
            }
        }
    }

    // 2) debate-summary.md (R6 신규)
    let debate_path = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("debate-summary.md");
    if let Ok(debate) = tokio::fs::read_to_string(&debate_path).await {
        if !debate.trim().is_empty() {
            result_parts.push(format!(
                "[Cross-Agent Debate Summary — 합의된 접근법 (Phase R6)]\n{}",
                debate.trim()
            ));
        }
    }

    if result_parts.is_empty() {
        None
    } else {
        Some(result_parts.join("\n\n---\n\n"))
    }
}

// ── Phase R5: 불확실성 경고 로더 ─────────────────────────────────────────────
/// plan-confidence.json에서 불확실성 영역을 읽어 WORK 프롬프트용 경고 블록을 생성한다.
async fn load_uncertainty_warning(workdir: &Path, work_id: &str) -> Option<String> {
    let conf_path = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan-confidence.json");

    let raw = tokio::fs::read_to_string(&conf_path).await.ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;

    let confidence_score = val.get("confidenceScore").and_then(|v| v.as_u64()).unwrap_or(50) as u32;
    let uncertainty_areas: Vec<String> = val
        .get("uncertaintyAreas")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let calibrated_conf = val.get("calibratedConfidence").and_then(|v| v.as_u64());
    let calibration_factor = if let Some(cal) = calibrated_conf {
        if confidence_score > 0 {
            cal as f64 / confidence_score as f64
        } else {
            1.0
        }
    } else {
        1.0
    };

    let block = super::reasoning_engine::build_uncertainty_warning_block(
        confidence_score,
        &uncertainty_areas,
        calibration_factor,
    );
    if block.is_empty() {
        None
    } else {
        Some(block)
    }
}

// ── Layer 4: 프롬프트 진화 genome modifiers 로드 ─────────────────────────────

/// 프롬프트 진화 시스템에서 현재 work_id에 할당된 genome의 modifier를 로드한다.
/// genome-assignments.json에서 work_id 매핑 확인 → population.json에서 genes 조회 → modifiers 텍스트 반환.
async fn load_evo_modifiers(workdir: &std::path::Path, work_id: &str) -> Option<String> {
    let evo_dir = workdir.join(".agentCompany").join("learning-data").join("prompt-evo");

    // 1. assignments에서 genome_id 조회
    let assignments_path = evo_dir.join("genome-assignments.json");
    let raw = tokio::fs::read_to_string(&assignments_path).await.ok()?;
    let assignments: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let genome_id = assignments.get(work_id)?.as_str()?;

    // 2. population.json에서 해당 genome의 modifiers 조회
    let pop_path = evo_dir.join("population.json");
    let pop_raw = tokio::fs::read_to_string(&pop_path).await.ok()?;
    let pop: serde_json::Value = serde_json::from_str(&pop_raw).ok()?;
    let genomes = pop.get("genomes")?.as_array()?;

    let genome = genomes.iter().find(|g| {
        g.get("genome_id").and_then(|v| v.as_str()) == Some(genome_id)
    })?;

    let genes = genome.get("genes")?.as_object()?;

    // 3. genes → modifier 텍스트 변환 (간소화된 Rust 측 변환)
    let mut lines: Vec<String> = Vec::new();

    if let Some(val) = genes.get("role_framing").and_then(|v| v.as_str()) {
        match val {
            "strict_hierarchy" => lines.push("- 반드시 chief → lead → member 위계를 엄격히 지키세요.".to_string()),
            "autonomous" => lines.push("- 자율적으로 판단하여 실행하세요.".to_string()),
            _ => {} // collaborative = default, no modifier
        }
    }
    if let Some(val) = genes.get("constraint_emphasis").and_then(|v| v.as_str()) {
        match val {
            "minimal" => lines.push("- 규칙보다 결과를 우선하세요.".to_string()),
            "strict" => lines.push("- 모든 제약 조건을 엄격히 준수하세요. Non-Goals를 절대 건드리지 마세요.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("plan_detail_level").and_then(|v| v.as_str()) {
        match val {
            "concise" => lines.push("- PLAN은 핵심 변경사항만 간결하게 작성하세요.".to_string()),
            "verbose" => lines.push("- PLAN을 최대한 상세하게 작성하세요. 변경 위치, 이유, 예상 부작용, 검증 방법을 모두 포함.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("verification_emphasis").and_then(|v| v.as_str()) {
        match val {
            "light" => lines.push("- 빌드 통과 여부만 빠르게 확인하세요.".to_string()),
            "thorough" => lines.push("- 검증을 철저히 수행하세요. 빌드, 테스트, 타입 체크, 린트를 모두 실행하고 결과를 기록하세요.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("exploration_depth").and_then(|v| v.as_str()) {
        match val {
            "minimal" => lines.push("- 파일 탐색을 최소화하세요. 이미 알고 있는 파일만 수정하세요.".to_string()),
            "deep" => lines.push("- 파일 탐색을 깊이 수행하세요. 관련 파일 5개 이상을 읽은 뒤 계획을 세우세요.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("failure_avoidance_weight").and_then(|v| v.as_str()) {
        if val == "high" {
            lines.push("- [경고] 과거 실패 패턴을 최우선으로 회피하세요.".to_string());
        }
    }
    if let Some(val) = genes.get("dod_strictness").and_then(|v| v.as_str()) {
        match val {
            "flexible" => lines.push("- DoD는 가이드라인으로 참고하되 유연하게 적용하세요.".to_string()),
            "strict" => lines.push("- DoD의 모든 항목을 빠짐없이 달성하세요.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("reporting_verbosity").and_then(|v| v.as_str()) {
        match val {
            "brief" => lines.push("- 보고서는 핵심만 간결하게 작성하세요.".to_string()),
            "detailed" => lines.push("- 보고서를 상세히 작성하세요. 변경 이유, 접근법 비교, 검증 결과를 포함.".to_string()),
            _ => {}
        }
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

// ── Phase 51: PLAN 신뢰도 기반 WORK 타임아웃 조정 ────────────────────────────

/// PLAN 신뢰도 점수를 읽어 WORK 단계 타임아웃을 조정한다 (Phase 51).
/// - 신뢰도 < 40 (불확실한 계획): 기본값 × 1.5 (더 많은 시간 허용)
/// - 신뢰도 >= 70 (확실한 계획): 기본값 × 0.8 (빠른 실행)
/// - 그 외: 기본값 유지
pub(super) async fn adjust_timeout_for_confidence(
    base_ms: u64,
    workdir: &std::path::Path,
    work_id: &str,
) -> u64 {
    let conf_path = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan-confidence.json");

    let Ok(raw) = tokio::fs::read_to_string(&conf_path).await else {
        return base_ms;
    };

    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return base_ms;
    };

    let confidence = val
        .get("confidenceScore")
        .and_then(|v| v.as_u64())
        .unwrap_or(50);

    if confidence < 40 {
        // 불확실한 계획 → 여유 시간 부여 (최대 30분)
        (base_ms * 3 / 2).min(30 * 60 * 1000)
    } else if confidence >= 70 {
        // 확실한 계획 → 타임아웃 단축 (최소 30초)
        (base_ms * 4 / 5).max(30_000)
    } else {
        base_ms
    }
}

/// Phase 55: COMPOUND Auto PR Creation via `gh` CLI.
///
/// After a successful COMPOUND stage, if the workdir is a git repo and `gh` is available,
/// this function attempts to create a pull request and returns the PR URL on success.
/// All errors are silently swallowed — returns None without panicking.
pub(super) async fn maybe_create_pr(
    workdir: &Path,
    work_id: &str,
    directive_text: &str,
) -> Option<String> {
    // 1. Check that `gh` binary is available.
    let gh_check = Command::new("which").arg("gh").output().await.ok()?;
    if !gh_check.status.success() {
        return None;
    }

    // 2. Verify workdir is a git repository (look for .git).
    let git_dir = workdir.join(".git");
    if !git_dir.exists() {
        return None;
    }

    // 3. Get current branch name.
    let branch_output = Command::new("git")
        .args([
            "-C",
            &workdir.to_string_lossy(),
            "rev-parse",
            "--abbrev-ref",
            "HEAD",
        ])
        .output()
        .await
        .ok()?;
    if !branch_output.status.success() {
        return None;
    }
    let branch = String::from_utf8_lossy(&branch_output.stdout)
        .trim()
        .to_string();

    // 4. Skip if already on main/master — no PR needed.
    if branch == "main" || branch == "master" || branch.is_empty() || branch == "HEAD" {
        return None;
    }

    // 5. Build PR title from the directive text (first 60 chars).
    let title_base = directive_text
        .lines()
        .next()
        .unwrap_or(directive_text)
        .trim();
    let title = if title_base.len() > 60 {
        format!("{}...", &title_base[..57])
    } else {
        title_base.to_string()
    };
    let pr_title = format!("feat: {}", title);
    let pr_body = format!(
        "Auto-generated by agentCompany work cycle {}\n\nBranch: {}",
        work_id, branch
    );

    // 6. Run gh pr create.
    let output = Command::new("gh")
        .args([
            "pr", "create", "--title", &pr_title, "--body", &pr_body, "--head", &branch,
        ])
        .current_dir(workdir)
        .output()
        .await
        .ok()?;

    if !output.status.success() {
        return None;
    }

    // 7. Return the PR URL from stdout.
    let pr_url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if pr_url.is_empty() {
        None
    } else {
        Some(pr_url)
    }
}

// ── Phase 58: WORK 단계 중간 스냅샷 ──────────────────────────────────────────

/// Phase 58: WORK CLI 실행 후 stdout을 스냅샷 파일로 저장한다.
/// 재시도 시 이 파일을 읽어 이전 실행 컨텍스트를 프롬프트에 주입한다.
pub(super) async fn save_work_snapshot(workdir: &Path, work_id: &str, stdout_capture_path: &Path) {
    let Ok(content) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };
    if content.trim().is_empty() {
        return;
    }
    let snap_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("snapshots");
    let _ = tokio::fs::create_dir_all(&snap_dir).await;
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let path = snap_dir.join(format!("work-{}.txt", ts));
    // Truncate to last 8000 chars to avoid huge files
    let truncated = if content.len() > 8_000 {
        &content[content.len() - 8_000..]
    } else {
        &content
    };
    let _ = tokio::fs::write(&path, truncated).await;
}

/// Phase 58: 가장 최근 WORK 스냅샷을 로드하여 이전 실행 컨텍스트 블록을 반환한다.
pub(super) async fn load_last_work_snapshot(workdir: &Path, work_id: &str) -> Option<String> {
    let snap_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("snapshots");
    let mut entries = tokio::fs::read_dir(&snap_dir).await.ok()?;
    let mut files: Vec<String> = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("work-") && name.ends_with(".txt") {
            files.push(name);
        }
    }
    if files.is_empty() {
        return None;
    }
    // sort by name (timestamp prefix), take last
    files.sort();
    let last_file = files.last()?;
    let path = snap_dir.join(last_file);
    let content = tokio::fs::read_to_string(&path).await.ok()?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }
    let excerpt = truncate_with_ellipsis(trimmed, 3_000);
    Some(format!(
        "[이전 실행 스냅샷 — 마지막 WORK 출력, 재시도 참고]\n{}",
        excerpt
    ))
}

// ── Phase 60: WORK stdout 진행률 감지 ────────────────────────────────────────

/// Phase 60: stdout 라인에서 진행률 퍼센트를 추출한다.
/// 지원 패턴:
///   - "[N/M]" or "(N/M)" → N/M*100 %
///   - "Step N of M" / "step N/M" → N/M*100 %
///   - "NN%" 또는 "NN %" → NN
pub(super) fn detect_progress_percent(line: &str) -> Option<u8> {
    // Pattern: NN% or NN %
    {
        let mut last_pct: Option<u8> = None;
        for token in line.split_whitespace() {
            let token = token.trim_end_matches('%');
            if let Ok(n) = token.parse::<u8>() {
                if line.contains('%') && n <= 100 {
                    last_pct = Some(n);
                }
            }
        }
        if let Some(pct) = last_pct {
            return Some(pct);
        }
    }

    // Pattern: [N/M] or (N/M)
    for (open, close) in [('[', ']'), ('(', ')')] {
        if let Some(start) = line.find(open) {
            if let Some(end) = line[start + 1..].find(close) {
                let inner = &line[start + 1..start + 1 + end];
                if let Some((a, b)) = inner.split_once('/') {
                    if let (Ok(n), Ok(d)) = (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
                        if d > 0 && n <= d {
                            return Some(((n * 100) / d).min(100) as u8);
                        }
                    }
                }
            }
        }
    }

    // Pattern: "Step N of M" / "step N of M"
    let lower = line.to_lowercase();
    if lower.contains("step") && lower.contains(" of ") {
        let parts: Vec<&str> = lower.split_whitespace().collect();
        for i in 0..parts.len().saturating_sub(2) {
            if parts[i] == "step" {
                if let Ok(n) = parts
                    .get(i + 1)
                    .unwrap_or(&"")
                    .trim_end_matches(':')
                    .parse::<u64>()
                {
                    if parts.get(i + 2) == Some(&"of") {
                        if let Ok(d) = parts.get(i + 3).unwrap_or(&"").parse::<u64>() {
                            if d > 0 && n <= d {
                                return Some(((n * 100) / d).min(100) as u8);
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

/// Phase 60: WORK stdout에서 진행률 패턴을 감지하고 WebSocket으로 progress 이벤트를 방출한다.
/// `stream = "progress"`, `line = "PROGRESS:{pct}:{desc}"` 형식으로 `runtime:log` 이벤트를 전송한다.
/// 중복 퍼센트는 건너뛰며 최대 20개 이벤트로 제한한다.
pub(super) async fn emit_progress_events_from_stdout(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir: &str,
    work_id: &str,
    stdout_capture_path: &Path,
) {
    let Ok(stdout) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };
    if stdout.trim().is_empty() {
        return;
    }

    let mut emitted_count = 0usize;
    let mut last_pct: Option<u8> = None;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(pct) = detect_progress_percent(trimmed) {
            // Skip if same percentage as last emitted (avoid duplicate noise)
            if last_pct == Some(pct) {
                continue;
            }
            last_pct = Some(pct);

            // Truncate description to keep event compact
            let desc = truncate_with_ellipsis(trimmed, 120);
            let message = format!("PROGRESS:{}:{}", pct, desc);

            let payload = serde_json::json!({
                "type": "runtime:log",
                "data": {
                    "workdir": workdir,
                    "stream": "progress",
                    "line": message,
                    "workId": work_id,
                    "timestamp": chrono::Utc::now().to_rfc3339(),
                }
            });
            let _ = push_tx.send(super::WsPushEvent {
                workdir: Some(workdir.to_string()),
                payload,
            });

            emitted_count += 1;
            if emitted_count >= 20 {
                break;
            }
        }
    }
}
