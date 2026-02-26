/// 프로젝트 컨텍스트 분석기
///
/// `init_workspace` 호출 시 workdir 전체를 스캔해 언어·빌드툴·디렉토리 구조를
/// `.agentCompany/project-context.json`에 저장한다.
/// 이후 verification command 추론, PLAN 프롬프트 등에서 이 파일을 읽어 사용한다.
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::OnceLock,
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{fs, sync::Mutex};

pub const CONTEXT_FILE_PATH: &str = ".agentCompany/project-context.json";

/// `.git`, `node_modules` 등 분석에서 제외할 디렉토리
const IGNORED_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".agentCompany",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    ".next",
    "build",
    ".cache",
    ".ruff_cache",
    "coverage",
    ".pytest_cache",
    ".turbo",
    ".output",
];

// ────────────────────────────────────────────────────────────────────────────
// 데이터 모델
// ────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CargoPackage {
    pub name: String,
    /// workdir 기준 상대 경로 (workspace root인 경우 ".")
    pub path: String,
    pub has_tests: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RustContext {
    pub is_workspace: bool,
    pub members: Vec<CargoPackage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NodePackage {
    /// workdir 기준 상대 경로 ("" = workdir 루트)
    pub path: String,
    pub name: String,
    /// package.json scripts 섹션 (key: script명, value: 실제 명령)
    pub scripts: HashMap<String, String>,
    pub framework: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PythonPackage {
    /// workdir 기준 상대 경로 ("" = workdir 루트)
    pub path: String,
    /// "uv" | "poetry" | "python"
    pub runner: String,
    pub has_pytest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectContext {
    pub analyzed_at: String,
    pub project_root: String,
    /// 최상위 디렉토리 목록 + 언어 어노테이션 (예: "web/  [Node]")
    pub directory_tree: Vec<String>,
    /// 감지된 언어 목록 (예: ["rust", "typescript", "python"])
    pub languages: Vec<String>,
    pub rust: Option<RustContext>,
    pub node: Vec<NodePackage>,
    pub python: Vec<PythonPackage>,
}

impl ProjectContext {
    // ────────────────────────────────────────────────────────────────────────
    // 프롬프트용 요약
    // ────────────────────────────────────────────────────────────────────────

    /// PLAN 단계 프롬프트에 포함할 프로젝트 구조 요약 (한국어)
    pub fn to_prompt_summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();

        parts.push("## 프로젝트 구조 분석 결과".to_string());
        parts.push(format!("Root: `{}`", self.project_root));
        parts.push(format!(
            "언어: {}",
            if self.languages.is_empty() {
                "(감지 안 됨)".to_string()
            } else {
                self.languages.join(", ")
            }
        ));
        parts.push(String::new());

        if !self.directory_tree.is_empty() {
            parts.push("### 디렉토리 구조".to_string());
            for entry in &self.directory_tree {
                parts.push(format!("  {entry}"));
            }
            parts.push(String::new());
        }

        if let Some(rust) = &self.rust {
            if rust.is_workspace {
                parts.push("### Rust Workspace".to_string());
                for m in &rust.members {
                    parts.push(format!(
                        "  - `{}` ({}{})",
                        m.name,
                        m.path,
                        if m.has_tests { ", tests 있음" } else { "" }
                    ));
                }
            } else if let Some(m) = rust.members.first() {
                parts.push(format!("### Rust 패키지: `{}`", m.name));
            }
            parts.push(String::new());
        }

        for node in &self.node {
            let scripts_str = {
                let mut keys: Vec<&str> = node.scripts.keys().map(|k| k.as_str()).collect();
                keys.sort();
                keys.join(", ")
            };
            parts.push(format!(
                "### Node 패키지: `{}` (경로: {})\n  사용 가능한 scripts: [{}]{}",
                node.name,
                if node.path.is_empty() {
                    "."
                } else {
                    &node.path
                },
                if scripts_str.is_empty() {
                    "(없음)".to_string()
                } else {
                    scripts_str
                },
                node.framework
                    .as_deref()
                    .map(|fw| format!("\n  framework: {fw}"))
                    .unwrap_or_default(),
            ));
            parts.push(String::new());
        }

        for py in &self.python {
            parts.push(format!(
                "### Python 패키지 (경로: {})\n  runner: {}, pytest: {}",
                if py.path.is_empty() { "." } else { &py.path },
                py.runner,
                if py.has_pytest { "있음" } else { "없음" }
            ));
            parts.push(String::new());
        }

        parts.join("\n")
    }

    // ────────────────────────────────────────────────────────────────────────
    // Verification command 추론
    // ────────────────────────────────────────────────────────────────────────

    /// 저장된 프로젝트 컨텍스트를 바탕으로 target_files에 맞는 검증 명령을 반환한다.
    pub fn infer_verification_commands(
        &self,
        abs_targets: &[PathBuf],
        workdir: &Path,
    ) -> Vec<String> {
        let mut commands: Vec<String> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        let has_rs = abs_targets
            .iter()
            .any(|p| p.extension().is_some_and(|e| e == "rs"));
        let has_ts = abs_targets.iter().any(|p| {
            matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("ts" | "tsx" | "js" | "jsx" | "css" | "vue" | "svelte")
            )
        });
        let has_py = abs_targets
            .iter()
            .any(|p| p.extension().is_some_and(|e| e == "py"));

        if has_rs {
            if let Some(cmd) = self.infer_cargo_command(abs_targets, workdir) {
                if seen.insert(cmd.clone()) {
                    commands.push(cmd);
                }
            }
        }
        if has_ts {
            if let Some(cmd) = self.infer_node_command(abs_targets, workdir) {
                if seen.insert(cmd.clone()) {
                    commands.push(cmd);
                }
            }
        }
        if has_py {
            if let Some(cmd) = self.infer_python_command(abs_targets, workdir) {
                if seen.insert(cmd.clone()) {
                    commands.push(cmd);
                }
            }
        }
        commands
    }

    fn infer_cargo_command(&self, abs_targets: &[PathBuf], workdir: &Path) -> Option<String> {
        let rust = self.rust.as_ref()?;

        if !rust.is_workspace || rust.members.len() <= 1 {
            return Some(match rust.members.first() {
                Some(m) => format!("cargo test --quiet -p {}", m.name),
                None => "cargo test --quiet".to_string(),
            });
        }

        // workspace: 타겟 파일이 속한 member 패키지를 경로 기반으로 찾는다
        let mut matched: Vec<String> = Vec::new();
        for target in abs_targets {
            for member in &rust.members {
                let member_abs = if member.path == "." {
                    workdir.to_path_buf()
                } else {
                    workdir.join(&member.path)
                };
                if target.starts_with(&member_abs) && !matched.contains(&member.name) {
                    matched.push(member.name.clone());
                }
            }
        }

        Some(match matched.len() {
            1 => format!("cargo test --quiet -p {}", matched[0]),
            _ => "cargo test --quiet --workspace".to_string(),
        })
    }

    fn infer_node_command(&self, abs_targets: &[PathBuf], workdir: &Path) -> Option<String> {
        const PRIORITY: &[&str] = &["typecheck", "type-check", "tsc", "check", "test"];

        // 경로가 더 깊은(더 구체적인) 패키지를 우선 탐색
        let mut packages = self.node.clone();
        packages.sort_by(|a, b| b.path.len().cmp(&a.path.len()));

        for pkg in &packages {
            let pkg_dir = if pkg.path.is_empty() {
                workdir.to_path_buf()
            } else {
                workdir.join(&pkg.path)
            };
            // 타겟 파일이 이 패키지 디렉토리 아래에 있는지 확인
            if !abs_targets.iter().any(|t| t.starts_with(&pkg_dir)) {
                continue;
            }
            for &script_name in PRIORITY {
                if pkg.scripts.contains_key(script_name) {
                    return Some(if pkg.path.is_empty() {
                        format!("npm run {script_name}")
                    } else {
                        format!("npm -C {} run {script_name}", pkg.path)
                    });
                }
            }
        }
        None
    }

    fn infer_python_command(&self, abs_targets: &[PathBuf], workdir: &Path) -> Option<String> {
        let mut packages = self.python.clone();
        packages.sort_by(|a, b| b.path.len().cmp(&a.path.len()));

        for pkg in &packages {
            let pkg_dir = if pkg.path.is_empty() {
                workdir.to_path_buf()
            } else {
                workdir.join(&pkg.path)
            };
            if !abs_targets.iter().any(|t| t.starts_with(&pkg_dir)) {
                continue;
            }
            if pkg.has_pytest {
                return Some(if pkg.path.is_empty() {
                    "python -m pytest --tb=short -q".to_string()
                } else {
                    format!("python -m pytest {} --tb=short -q", pkg.path)
                });
            }
        }
        None
    }
}

// ────────────────────────────────────────────────────────────────────────────
// 분석 진입점
// ────────────────────────────────────────────────────────────────────────────

/// workdir를 전체 스캔하여 `ProjectContext`를 반환한다.
pub async fn analyze_project(workdir: &Path) -> ProjectContext {
    let mut ctx = ProjectContext {
        analyzed_at: chrono::Utc::now().to_rfc3339(),
        project_root: workdir.to_string_lossy().to_string(),
        ..Default::default()
    };

    // 1. 최상위 디렉토리 트리 스캔
    ctx.directory_tree = scan_top_level_tree(workdir).await;

    // 2. Rust 분석
    let root_cargo = workdir.join("Cargo.toml");
    if let Ok(content) = fs::read_to_string(&root_cargo).await {
        ctx.rust = Some(analyze_rust(workdir, &content).await);
        push_lang(&mut ctx.languages, "rust");
    }

    // 3. Node 분석
    let node_packages = find_node_packages(workdir).await;
    if !node_packages.is_empty() {
        ctx.node = node_packages;
        push_lang(&mut ctx.languages, "typescript");
    }

    // 4. Python 분석
    let python_packages = find_python_packages(workdir).await;
    if !python_packages.is_empty() {
        ctx.python = python_packages;
        push_lang(&mut ctx.languages, "python");
    }

    ctx
}

fn push_lang(langs: &mut Vec<String>, lang: &str) {
    let s = lang.to_string();
    if !langs.contains(&s) {
        langs.push(s);
    }
}

// ────────────────────────────────────────────────────────────────────────────
// 디렉토리 트리 스캔
// ────────────────────────────────────────────────────────────────────────────

async fn scan_top_level_tree(workdir: &Path) -> Vec<String> {
    let Ok(mut dir) = fs::read_dir(workdir).await else {
        return Vec::new();
    };

    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    while let Ok(Some(entry)) = dir.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || IGNORED_DIRS.contains(&name.as_str()) {
            continue;
        }
        let Ok(ft) = entry.file_type().await else {
            continue;
        };
        if ft.is_dir() {
            entries.push((name, entry.path()));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut result = Vec::new();
    for (name, path) in entries {
        let annotation = annotate_dir(&path).await;
        result.push(if annotation.is_empty() {
            format!("{name}/")
        } else {
            format!("{name}/  [{annotation}]")
        });
    }
    result
}

async fn annotate_dir(path: &Path) -> String {
    let mut tags: Vec<&str> = Vec::new();
    if path.join("Cargo.toml").exists() {
        tags.push("Rust");
    }
    if path.join("package.json").exists() {
        tags.push("Node");
    }
    if path.join("pyproject.toml").exists() || path.join("setup.py").exists() {
        tags.push("Python");
    }
    if path.join("go.mod").exists() {
        tags.push("Go");
    }
    tags.join(", ")
}

// ────────────────────────────────────────────────────────────────────────────
// Rust 분석
// ────────────────────────────────────────────────────────────────────────────

async fn analyze_rust(workdir: &Path, root_content: &str) -> RustContext {
    let is_workspace = root_content.contains("[workspace]");

    if !is_workspace {
        let has_tests = workdir.join("tests").exists();
        let members = match extract_toml_package_name(root_content) {
            Some(name) => vec![CargoPackage {
                name,
                path: ".".to_string(),
                has_tests,
            }],
            None => vec![],
        };
        return RustContext {
            is_workspace: false,
            members,
        };
    }

    // workspace members 파싱
    let member_dirs = parse_workspace_members(workdir, root_content).await;
    let mut members = Vec::new();
    for member_dir in member_dirs {
        let cargo_path = workdir.join(&member_dir).join("Cargo.toml");
        if let Ok(content) = fs::read_to_string(&cargo_path).await {
            if let Some(name) = extract_toml_package_name(&content) {
                let has_tests = workdir.join(&member_dir).join("tests").exists();
                members.push(CargoPackage {
                    name,
                    path: member_dir,
                    has_tests,
                });
            }
        }
    }
    RustContext {
        is_workspace: true,
        members,
    }
}

/// Cargo.toml `[workspace] members = [...]` 파싱 (glob 지원)
async fn parse_workspace_members(workdir: &Path, content: &str) -> Vec<String> {
    let mut in_workspace = false;
    let mut in_members = false;
    let mut members: Vec<String> = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "[workspace]" {
            in_workspace = true;
            in_members = false;
            continue;
        }
        if trimmed.starts_with('[') {
            in_workspace = false;
            in_members = false;
            continue;
        }
        if !in_workspace {
            continue;
        }
        if trimmed.starts_with("members") {
            in_members = true;
        }
        if !in_members {
            continue;
        }

        // 따옴표로 감싼 값 추출
        let mut s = trimmed;
        while let Some(start) = s.find('"') {
            s = &s[start + 1..];
            let Some(end) = s.find('"') else { break };
            let member = s[..end].to_string();
            s = &s[end + 1..];

            if member.contains('*') {
                // glob 처리: "crates/*" → crates/ 하위 디렉토리 열거
                let base = member.trim_end_matches("/*").trim_end_matches('*');
                let glob_dir = workdir.join(base);
                if let Ok(mut entries) = fs::read_dir(&glob_dir).await {
                    while let Ok(Some(entry)) = entries.next_entry().await {
                        if let Ok(ft) = entry.file_type().await {
                            if ft.is_dir() {
                                if let Ok(rel) = entry.path().strip_prefix(workdir) {
                                    members.push(rel.to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                }
            } else {
                members.push(member);
            }
        }

        if trimmed.ends_with(']') {
            in_members = false;
        }
    }
    members
}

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
        if in_package && trimmed.starts_with("name") {
            if let Some(eq) = trimmed.find('=') {
                let val = trimmed[eq + 1..].trim().trim_matches('"').to_string();
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

// ────────────────────────────────────────────────────────────────────────────
// Node 분석
// ────────────────────────────────────────────────────────────────────────────

/// workdir 아래의 모든 package.json을 BFS로 탐색 (최대 depth 3)
async fn find_node_packages(workdir: &Path) -> Vec<NodePackage> {
    let mut packages = Vec::new();
    // (디렉토리, depth) 큐
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::from([(workdir.to_path_buf(), 0)]);

    while let Some((dir, depth)) = queue.pop_front() {
        if depth > 3 {
            continue;
        }
        let pkg_json = dir.join("package.json");
        if let Ok(content) = fs::read_to_string(&pkg_json).await {
            packages.push(parse_node_package(workdir, &dir, &content));
            // 이 패키지 디렉토리 내부는 더 이상 탐색하지 않는다
            continue;
        }
        let Ok(mut entries) = fs::read_dir(&dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            if IGNORED_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            if let Ok(ft) = entry.file_type().await {
                if ft.is_dir() {
                    queue.push_back((entry.path(), depth + 1));
                }
            }
        }
    }
    packages
}

fn parse_node_package(workdir: &Path, dir: &Path, content: &str) -> NodePackage {
    let path = dir
        .strip_prefix(workdir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let parsed = serde_json::from_str::<Value>(content).ok();

    let name = parsed
        .as_ref()
        .and_then(|value| extract_json_string_field(value, "name"))
        .unwrap_or_else(|| {
            if path.is_empty() {
                "root".to_string()
            } else {
                path.clone()
            }
        });

    let scripts = parsed
        .as_ref()
        .map(extract_json_scripts)
        .unwrap_or_default();
    let framework = detect_node_framework(parsed.as_ref(), content);

    NodePackage {
        path,
        name,
        scripts,
        framework,
    }
}

fn extract_json_string_field(value: &Value, field: &str) -> Option<String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(|raw| raw.to_string())
}

fn extract_json_scripts(value: &Value) -> HashMap<String, String> {
    value
        .get("scripts")
        .and_then(Value::as_object)
        .map(|scripts| {
            scripts
                .iter()
                .filter_map(|(name, command)| {
                    command
                        .as_str()
                        .map(|command_text| (name.clone(), command_text.to_string()))
                })
                .collect::<HashMap<String, String>>()
        })
        .unwrap_or_default()
}

fn has_package_dependency(value: &Value, dep_name: &str) -> bool {
    const DEP_FIELDS: [&str; 4] = [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ];
    DEP_FIELDS.iter().any(|field| {
        value
            .get(field)
            .and_then(Value::as_object)
            .is_some_and(|deps| deps.contains_key(dep_name))
    })
}

fn detect_node_framework(package_json: Option<&Value>, content: &str) -> Option<String> {
    let has_dep = |name: &str| {
        package_json.is_some_and(|value| has_package_dependency(value, name))
            || content.contains(&format!("\"{name}\""))
    };

    let mut fw: Vec<&str> = Vec::new();
    if has_dep("next") {
        fw.push("Next.js");
    } else if has_dep("react") {
        fw.push("React");
    }
    if has_dep("vite") {
        fw.push("Vite");
    }
    if has_dep("vue") {
        fw.push("Vue");
    }
    if has_dep("nuxt") {
        fw.push("Nuxt");
    }
    if has_dep("svelte") {
        fw.push("Svelte");
    }
    if fw.is_empty() {
        None
    } else {
        Some(fw.join("+"))
    }
}

// ────────────────────────────────────────────────────────────────────────────
// Python 분석
// ────────────────────────────────────────────────────────────────────────────

/// workdir 아래의 Python 패키지를 BFS로 탐색 (최대 depth 3)
async fn find_python_packages(workdir: &Path) -> Vec<PythonPackage> {
    let mut packages = Vec::new();
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::from([(workdir.to_path_buf(), 0)]);

    while let Some((dir, depth)) = queue.pop_front() {
        if depth > 3 {
            continue;
        }
        let has_pyproject = dir.join("pyproject.toml").exists();
        let has_setup = dir.join("setup.py").exists() || dir.join("setup.cfg").exists();
        let has_pytest_ini = dir.join("pytest.ini").exists();

        if has_pyproject || has_setup || has_pytest_ini {
            let path = dir
                .strip_prefix(workdir)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();

            let pyproject_content = fs::read_to_string(dir.join("pyproject.toml"))
                .await
                .unwrap_or_default();

            let runner = detect_python_runner(&dir, &pyproject_content).await;
            let has_pytest = pyproject_content.contains("pytest")
                || has_pytest_ini
                || dir.join("tests").exists()
                || dir.join("test").exists();

            packages.push(PythonPackage {
                path,
                runner,
                has_pytest,
            });
            continue; // 이 패키지 내부는 더 이상 탐색하지 않는다
        }

        let Ok(mut entries) = fs::read_dir(&dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().to_string();
            if IGNORED_DIRS.contains(&name.as_str()) || name.starts_with('.') {
                continue;
            }
            if let Ok(ft) = entry.file_type().await {
                if ft.is_dir() {
                    queue.push_back((entry.path(), depth + 1));
                }
            }
        }
    }
    packages
}

async fn detect_python_runner(dir: &Path, pyproject_content: &str) -> String {
    if dir.join("uv.lock").exists() || pyproject_content.contains("[tool.uv]") {
        return "uv".to_string();
    }
    if pyproject_content.contains("[tool.poetry]") || dir.join("poetry.lock").exists() {
        return "poetry".to_string();
    }
    "python".to_string()
}

// ────────────────────────────────────────────────────────────────────────────
// 저장 / 로드
// ────────────────────────────────────────────────────────────────────────────

pub async fn save_project_context(workdir: &Path, ctx: &ProjectContext) -> std::io::Result<()> {
    let path = workdir.join(CONTEXT_FILE_PATH);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let json = serde_json::to_string_pretty(ctx)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    fs::write(&path, json).await?;
    project_context_cache().lock().await.remove(&path);
    Ok(())
}

#[derive(Clone, Debug)]
struct ProjectContextCacheEntry {
    modified_at: Option<SystemTime>,
    value: Option<ProjectContext>,
    last_accessed_at: Instant,
}

fn project_context_cache() -> &'static Mutex<HashMap<PathBuf, ProjectContextCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, ProjectContextCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

const PROJECT_CONTEXT_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const PROJECT_CONTEXT_CACHE_MAX_ENTRIES: usize = 64;

fn prune_project_context_cache(
    cache: &mut HashMap<PathBuf, ProjectContextCacheEntry>,
    now: Instant,
) {
    cache.retain(|_, entry| {
        now.saturating_duration_since(entry.last_accessed_at) <= PROJECT_CONTEXT_CACHE_TTL
    });

    if cache.len() <= PROJECT_CONTEXT_CACHE_MAX_ENTRIES {
        return;
    }

    let mut entries = cache
        .iter()
        .map(|(path, entry)| (path.clone(), entry.last_accessed_at))
        .collect::<Vec<_>>();
    entries.sort_by_key(|(_, accessed_at)| *accessed_at);

    let overflow = entries
        .len()
        .saturating_sub(PROJECT_CONTEXT_CACHE_MAX_ENTRIES);
    for (path, _) in entries.into_iter().take(overflow) {
        cache.remove(&path);
    }
}

pub async fn load_project_context(workdir: &Path) -> Option<ProjectContext> {
    let path = workdir.join(CONTEXT_FILE_PATH);
    let now = Instant::now();
    let metadata = match fs::metadata(&path).await {
        Ok(value) => value,
        Err(_) => {
            project_context_cache().lock().await.remove(&path);
            return None;
        }
    };
    let modified_at = metadata.modified().ok();

    {
        let mut cache = project_context_cache().lock().await;
        prune_project_context_cache(&mut cache, now);
        if let Some(entry) = cache.get_mut(&path)
            && entry.modified_at == modified_at
        {
            entry.last_accessed_at = now;
            return entry.value.clone();
        }
    }

    let loaded = fs::read_to_string(&path)
        .await
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok());

    {
        let mut cache = project_context_cache().lock().await;
        cache.insert(
            path,
            ProjectContextCacheEntry {
                modified_at,
                value: loaded.clone(),
                last_accessed_at: now,
            },
        );
        prune_project_context_cache(&mut cache, now);
    }

    loaded
}

#[cfg(test)]
mod tests {
    use super::parse_node_package;
    use std::path::Path;

    #[test]
    fn parse_node_package_uses_top_level_name_only() {
        let workdir = Path::new("/tmp/work");
        let dir = Path::new("/tmp/work/web");
        let content = r#"{
            "scripts": {
                "name": "nested-name-should-not-be-used",
                "test": "echo ok"
            },
            "dependencies": {
                "react": "^18.0.0"
            }
        }"#;

        let pkg = parse_node_package(workdir, dir, content);
        assert_eq!(pkg.name, "web");
        assert_eq!(pkg.scripts.get("test").map(String::as_str), Some("echo ok"));
    }

    #[test]
    fn parse_node_package_handles_escaped_json_strings() {
        let workdir = Path::new("/tmp/work");
        let dir = Path::new("/tmp/work");
        let content = r#"{
            "name": "demo \"agent\"",
            "scripts": {
                "test": "node -e \"console.log(\\\"ok\\\")\""
            }
        }"#;

        let pkg = parse_node_package(workdir, dir, content);
        assert_eq!(pkg.name, "demo \"agent\"");
        assert_eq!(
            pkg.scripts.get("test").map(String::as_str),
            Some("node -e \"console.log(\\\"ok\\\")\"")
        );
    }
}
