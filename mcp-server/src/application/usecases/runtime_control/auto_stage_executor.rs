use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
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

use super::git_worktree::{
    read_git_changed_path_fingerprints, read_git_changed_paths, read_git_current_branch,
    read_git_head_commit,
};
use super::project_analyzer;
use super::quality_scoring::{
    check_reasoning_consistency, compute_review_quality_score, extract_dod_from_plan,
    format_cross_directive_block, format_directive_history_block, format_failure_hints_block,
    format_learned_verifications_block, format_past_insights_block, format_review_checklist_block,
    load_dod_from_plan, parse_structured_plan, score_plan_confidence, score_plan_quality,
    score_reasoning_trace, score_work_context, validate_workstream_quality,
};
use super::work_classification::{
    RUNTIME_STDOUT_CAPTURE_FILE, classify_changed_paths_by_fingerprints,
    classify_committed_work_changes, classify_new_work_changes_with_fingerprints,
    collect_forbidden_template_source_paths, collect_out_of_scope_source_paths,
    compute_target_file_hit_ratio, extract_verified_commands_from_stdout, read_diff_stat_summary,
    read_review_diff_context, read_work_output_artifact_fingerprints, summarize_head_range,
};

use super::{
    ContextDegradedReasonCode, RuntimeFailureKind, acquire_context_recovery_lock,
    attach_reason_codes, build_context_load_diagnostics, build_retry_context,
    derive_context_failure_kind, detect_failure_kind, should_attempt_context_recovery,
    tagged_failure,
};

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
        if task.target_files.is_empty() && task.verification_commands.is_empty() {
            super::push_agent_stream_message(
                push_tx,
                workdir_string,
                &selected_agent.id,
                request_id,
                "system",
                "검증 명령과 targetFiles가 모두 미지정되어 자동 검증을 건너뜁니다.".to_string(),
            );
            return Ok(());
        }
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
    let enforce_work_change = enforce_work_change
        && (!active_task.target_files.is_empty() || !active_task.verification_commands.is_empty());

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
        super::read_plan_stage_context(workdir, &active_task.work_id, selected_agent).await
    } else {
        None
    };

    // Phase 48: WORK 단계에서 parsed-plan.json의 target_files/verification을 plan_context에 보강
    let plan_context = if stage == "WORK" {
        let supplement = super::load_parsed_plan_supplement(workdir, &active_task.work_id).await;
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
    let plan_context = if stage == "WORK"
        && selected_agent.org_level != "orchestrator"
        && selected_agent.org_level != "chief"
    {
        let chief_brief =
            super::load_chief_brief_for_subordinate(workdir, &active_task.work_id).await;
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
        super::load_uncertainty_warning(workdir, &active_task.work_id).await
    } else {
        None
    };

    // Layer 4: 프롬프트 진화 genome modifier 로드
    let evo_modifiers_str: Option<String> =
        super::load_evo_modifiers(workdir, &active_task.work_id).await;

    // Phase 34: WORK/SOLO_EXECUTE 단계는 더 많은 파일·글자를 허용해 코드 컨텍스트를 강화
    let (code_ctx_max_files, code_ctx_max_chars) = if stage == "WORK" || stage == "SOLO_EXECUTE" {
        (5, 8_000)
    } else {
        (3, 5_000)
    };
    let mut code_context_excerpt = super::build_repo_code_context_excerpt(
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
        super::build_agentic_plan_context(workdir, active_task).await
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
        let diff_for_analysis = diff_stat_str.as_deref().unwrap_or("");
        let plan_for_analysis = plan_context.as_deref().unwrap_or("");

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
    let reasoning_pre_pass_str = reasoning_result
        .as_ref()
        .map(|r| r.reasoning_document.as_str());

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
        super::adjust_timeout_for_confidence(base_timeout_ms, workdir, &active_task.work_id).await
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
        super::load_last_work_snapshot(workdir, &active_task.work_id).await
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
            reasoning_pre_pass_str,             // param 23 — Phase R1 사전 추론 분석
            uncertainty_warning_str.as_deref(), // param 24 — Phase R5 불확실성 경고
            evo_modifiers_str.as_deref(),       // param 25 — Layer 4 프롬프트 진화 genome modifier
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
                    super::detect_and_hint_merge_conflicts(&workdir_path, &stdout_content).await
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
                super::save_work_snapshot(workdir, &active_task.work_id, &stdout_capture_path)
                    .await;
                // 다음 attempt에서 로드할 수 있도록 즉시 반영
                snapshot_context_str =
                    super::load_last_work_snapshot(workdir, &active_task.work_id).await;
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
            let reasoning_trace_for_gate =
                tokio::fs::read_to_string(work_output_dir.join("reasoning-trace.md"))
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
                    let recent_episodes =
                        super::experience_store::load_recent_episodes(workdir, 20).await;
                    let calibration =
                        super::reasoning_engine::compute_calibration_factor(&recent_episodes);
                    let calibrated =
                        ((confidence_score as f64) * calibration).round().min(100.0) as u32;
                    let conf_json = serde_json::json!({
                        "confidenceScore": confidence_score,
                        "uncertaintyAreas": uncertainty_areas,
                        "calibratedConfidence": calibrated,
                    })
                    .to_string();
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
                            super::generate_chief_brief_from_parsed(parsed, &active_task.title);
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
                )
                .await
                {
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
            if let Err(issues) = super::validate_lead_work_handoff_artifacts(&work_output_dir).await
            {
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
        super::emit_work_progress_events(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &stdout_capture_path,
        )
        .await;

        // Phase 47: WORK stdout 의미 있는 라인 스트리밍 (work:stdout-stream 이벤트)
        super::stream_work_stdout_lines(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &stdout_capture_path,
        )
        .await;

        // Phase 60: WORK/SOLO_EXECUTE stdout에서 진행률 패턴 감지 → RuntimeLog level=progress 이벤트 방출
        if is_work_like {
            super::emit_progress_events_from_stdout(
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
