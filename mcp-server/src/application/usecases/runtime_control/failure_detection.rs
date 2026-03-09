use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};

use tokio::sync::Mutex;

use crate::domain::runtime::{
    entities::WorkTask,
    rag_context_policy::truncate_with_ellipsis,
};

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

    pub(super) fn retry_guide(self) -> &'static str {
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

pub(super) fn normalize_reason_token(raw: &str) -> String {
    raw.chars()
        .filter(|value| value.is_ascii_alphanumeric())
        .map(|value| value.to_ascii_lowercase())
        .collect::<String>()
}

pub(super) fn normalize_failure_kind_value(raw: &str) -> Option<RuntimeFailureKind> {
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

pub(super) fn normalize_reason_code_value(raw: &str) -> Option<String> {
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

pub(super) fn parse_failure_kind(reason: &str) -> Option<RuntimeFailureKind> {
    let marker = "failureKind=";
    let index = reason.find(marker)?;
    let suffix = &reason[index + marker.len()..];
    let token_end = suffix
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
        .unwrap_or(suffix.len());
    let token = suffix[..token_end].trim();
    normalize_failure_kind_value(token)
}

pub(super) fn parse_reason_codes(reason: &str) -> Vec<String> {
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

pub(super) fn upsert_reason_codes(reason: &str, reason_codes: &[String]) -> String {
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

pub(super) fn attach_reason_codes(reason: &str, extra_codes: &[String]) -> String {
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

pub(super) fn strip_failure_kind_prefix(reason: &str) -> String {
    let trimmed = reason.trim();
    let Some(suffix) = trimmed.strip_prefix("failureKind=") else {
        return trimmed.to_string();
    };
    let token_end = suffix
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
        .unwrap_or(suffix.len());
    suffix[token_end..].trim_start().to_string()
}

pub(super) fn tagged_failure(kind: RuntimeFailureKind, detail: &str) -> String {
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

pub(super) fn build_retry_context(reason: &str, failure_kind: RuntimeFailureKind) -> String {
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
pub(super) enum ContextDegradedReasonCode {
    RagContextMissing,
    CodeContextMissing,
    PlanContextMissing,
    ProjectContextMissing,
}

impl ContextDegradedReasonCode {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::RagContextMissing => "RagContextMissing",
            Self::CodeContextMissing => "CodeContextMissing",
            Self::PlanContextMissing => "PlanContextMissing",
            Self::ProjectContextMissing => "ProjectContextMissing",
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct ContextLoadDiagnostic {
    pub(super) code: ContextDegradedReasonCode,
    pub(super) message: String,
}

impl ContextLoadDiagnostic {
    pub(super) fn new(code: ContextDegradedReasonCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

pub(super) fn derive_context_failure_kind(context_reason_codes: &[String]) -> Option<&'static str> {
    if context_reason_codes
        .iter()
        .any(|value| value == ContextDegradedReasonCode::RagContextMissing.as_str())
    {
        Some(RuntimeFailureKind::RagContextMissing.as_str())
    } else {
        None
    }
}

pub(super) fn build_context_load_diagnostics(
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

pub(super) fn context_recovery_locks() -> &'static Mutex<HashMap<String, Arc<Mutex<()>>>> {
    CONTEXT_RECOVERY_LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn context_recovery_last_attempts() -> &'static Mutex<HashMap<String, i64>> {
    CONTEXT_RECOVERY_LAST_ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) async fn acquire_context_recovery_lock(workdir: &str) -> tokio::sync::OwnedMutexGuard<()> {
    let lock = {
        let mut locks = context_recovery_locks().lock().await;
        locks
            .entry(workdir.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    };
    lock.lock_owned().await
}

pub(super) async fn should_attempt_context_recovery(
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

pub(super) fn missing_task_structured_fields(task: &WorkTask) -> Vec<&'static str> {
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

pub(super) fn detect_failure_kind(reason: &str) -> RuntimeFailureKind {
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

#[cfg(test)]
mod tests {
    use super::{RuntimeFailureKind, detect_failure_kind, parse_reason_codes, tagged_failure};

    #[test]
    fn detect_failure_kind_recognizes_scope_and_verification_markers() {
        assert_eq!(
            detect_failure_kind(
                "failureKind=RagContextMissing reasonCodes=[RagContextMissing] RAG context 누락",
            ),
            RuntimeFailureKind::RagContextMissing
        );
        assert_eq!(
            detect_failure_kind("failureKind=ScopeViolation targetFiles 범위를 벗어난 변경"),
            RuntimeFailureKind::ScopeViolation
        );
        assert_eq!(
            detect_failure_kind("failureKind=VerificationCommandFailed command=`cargo test`"),
            RuntimeFailureKind::VerificationCommandFailed
        );
        assert_eq!(
            detect_failure_kind("failureKind=LeadHandoffInvalid work-breakdown.md 필수 포맷 누락"),
            RuntimeFailureKind::LeadHandoffInvalid
        );
        assert_eq!(
            detect_failure_kind("failureKind=verification_command_failed detail=exit=1"),
            RuntimeFailureKind::VerificationCommandFailed
        );
        assert_eq!(
            detect_failure_kind("reasonCodes=[ragmissing] context 누락"),
            RuntimeFailureKind::RagContextMissing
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
}
