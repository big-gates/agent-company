use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::{fs, process::Command, sync::broadcast};

use crate::{
    application::ports::outbound::RuntimeUserAgent,
    domain::runtime::{
        entities::WorkTask,
        rag_context_policy::truncate_with_ellipsis,
    },
};

use super::{RuntimeFailureKind, tagged_failure};
use super::project_analyzer;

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
