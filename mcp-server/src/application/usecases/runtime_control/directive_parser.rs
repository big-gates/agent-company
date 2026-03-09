use std::collections::HashSet;

use super::project_analyzer::ProjectContext;
use super::text_parsing::{
    build_task_title_from_instruction, contains_any_token, contains_compact_hint,
    contains_policy_only_hint, extract_related_work_id_from_instruction,
    parse_code_change_field_line, strip_follow_up_metadata_tail, strip_instruction_list_prefix,
    strip_markdown_checkbox_prefix, strip_ordered_list_prefix, strip_policy_only_hints,
    strip_unordered_list_prefix, tokenize_alnum, translate_korean_keywords,
};
use super::{
    ARTIFACT_FOCUSED_HINTS, ARTIFACT_ONLY_OVERRIDE_HINTS, CODE_CHANGE_ACTION_HINTS,
    CODE_CHANGE_ACTIONABLE_SCOPE_HINTS, CODE_CHANGE_CONTEXT_HINTS, CODE_CHANGE_NEGATION_HINTS,
    CODE_CHANGE_SCOPE_HINTS, CODE_CHANGE_STRONG_SCOPE_HINTS, DirectiveRecord, contains_any_hint,
    is_active_directive_status_for_follow_up,
};
use crate::application::errors::ApplicationError;
use crate::domain::runtime::rag_context_policy::truncate_with_ellipsis;

use super::policy::RISK_LEVEL_HIGH;

use serde::{Deserialize, Serialize};

// ── DirectiveStructuredFields ────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::application::usecases) struct DirectiveStructuredFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) goal: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) target_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) verification_commands: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) non_goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) work_execution_mode: Option<String>,
}

impl DirectiveStructuredFields {
    pub(super) fn is_empty(&self) -> bool {
        self.goal
            .as_deref()
            .map(|value| value.trim().is_empty())
            .unwrap_or(true)
            && self.target_files.is_empty()
            && self.verification_commands.is_empty()
            && self.non_goals.is_empty()
            && self.work_execution_mode.is_none()
    }
}

// ── Directive field parsing ──────────────────────────────────────────────

pub(super) fn normalize_structured_directive_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric() || (*ch >= '가' && *ch <= '힣'))
        .collect::<String>()
}

pub(super) fn parse_structured_directive_kv_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut stripped = trimmed;
    loop {
        let normalized = strip_markdown_checkbox_prefix(strip_ordered_list_prefix(
            strip_unordered_list_prefix(stripped),
        ));
        if normalized == stripped {
            break;
        }
        stripped = normalized;
    }
    if stripped.is_empty() {
        return None;
    }

    for delimiter in ['=', ':', '：'] {
        let Some(index) = stripped.find(delimiter) else {
            continue;
        };
        let key = stripped[..index].trim();
        let value = stripped[index + delimiter.len_utf8()..].trim();
        if key.is_empty() || value.is_empty() {
            continue;
        }
        return Some((key.to_string(), value.to_string()));
    }

    None
}

pub(super) fn split_structured_directive_values(raw: &str) -> Vec<String> {
    let mut values = Vec::<String>::new();
    let mut current = String::new();
    let mut chars = raw.chars().peekable();
    let mut in_single_quote = false;
    let mut in_double_quote = false;
    let mut escaped_in_double_quote = false;

    while let Some(ch) = chars.next() {
        if escaped_in_double_quote {
            current.push(ch);
            escaped_in_double_quote = false;
            continue;
        }

        match ch {
            '\\' if in_double_quote => {
                current.push(ch);
                escaped_in_double_quote = true;
            }
            '\'' if !in_double_quote => {
                in_single_quote = !in_single_quote;
                current.push(ch);
            }
            '"' if !in_single_quote => {
                in_double_quote = !in_double_quote;
                current.push(ch);
            }
            '\n' | ',' | ';' if !in_single_quote && !in_double_quote => {
                push_split_structured_value(&mut values, &current);
                current.clear();
            }
            '|' if !in_single_quote
                && !in_double_quote
                && should_split_structured_pipe(&current, chars.peek().copied()) =>
            {
                push_split_structured_value(&mut values, &current);
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    push_split_structured_value(&mut values, &current);
    values
}

pub(super) fn should_split_structured_pipe(current: &str, next: Option<char>) -> bool {
    let prev_is_whitespace = current
        .chars()
        .last()
        .map(|ch| ch.is_whitespace())
        .unwrap_or(true);
    let next_is_whitespace = next.map(|ch| ch.is_whitespace()).unwrap_or(true);
    prev_is_whitespace || next_is_whitespace
}

pub(super) fn push_split_structured_value(values: &mut Vec<String>, raw: &str) {
    let normalized = strip_instruction_list_prefix(raw)
        .trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''))
        .trim()
        .to_string();
    if !normalized.is_empty() {
        values.push(normalized);
    }
}

pub(super) fn push_unique_structured_value(
    values: &mut Vec<String>,
    value: &str,
    max_items: usize,
    max_chars: usize,
) {
    let normalized = value.trim();
    if normalized.is_empty() {
        return;
    }
    let compacted = truncate_with_ellipsis(normalized, max_chars);
    let dedupe_key = compacted.to_lowercase();
    if values
        .iter()
        .any(|existing| existing.to_lowercase() == dedupe_key)
    {
        return;
    }
    if values.len() >= max_items {
        return;
    }
    values.push(compacted);
}

pub(super) fn is_goal_field_key(key: &str) -> bool {
    matches!(
        key,
        "goal" | "goals" | "objective" | "objectives" | "목표" | "핵심목표" | "성과목표"
    )
}

pub(super) fn is_target_files_field_key(key: &str) -> bool {
    matches!(
        key,
        "targetfiles"
            | "targetfile"
            | "files"
            | "file"
            | "scope"
            | "codechangescope"
            | "수정대상파일경로"
            | "수정대상파일"
            | "대상파일"
            | "변경범위"
            | "코드변경범위"
    )
}

pub(super) fn is_verification_field_key(key: &str) -> bool {
    matches!(
        key,
        "verificationcommands"
            | "verificationcommand"
            | "verification"
            | "verify"
            | "testcommands"
            | "testcommand"
            | "검증"
            | "검증명령"
            | "테스트명령"
            | "테스트검증명령"
    )
}

pub(super) fn is_non_goals_field_key(key: &str) -> bool {
    matches!(
        key,
        "nongoals"
            | "nongoal"
            | "outofscope"
            | "outscope"
            | "nonobjective"
            | "비범위"
            | "제외범위"
            | "비목표"
    )
}

pub(super) fn is_execution_mode_field_key(key: &str) -> bool {
    matches!(
        key,
        "workexecutionmode"
            | "executionmode"
            | "workmode"
            | "routingmode"
            | "agentmode"
            | "forcesingle"
            | "forcemulti"
            | "단일실행"
            | "멀티실행"
            | "실행모드"
    )
}

pub(super) fn is_repeat_confirmation_field_key(key: &str) -> bool {
    matches!(
        key,
        "confirmrepeat"
            | "repeatconfirm"
            | "repeatconfirmed"
            | "followupconfirm"
            | "followuprepeatconfirm"
    )
}

pub(super) fn parse_boolish(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "1" | "true" | "yes" | "y" | "on" | "확인" | "승인"
    )
}

pub(super) fn normalize_work_execution_mode(value: &str) -> Option<String> {
    let normalized = value.trim().to_lowercase();
    match normalized.as_str() {
        "single" | "single-member" | "single_member" | "singlemember" | "단일" | "단일실행" => {
            Some("single".to_string())
        }
        "multi" | "multi-agent" | "multi_agent" | "multiagent" | "병렬" | "멀티" | "멀티실행" => {
            Some("multi".to_string())
        }
        "auto" | "자동" => Some("auto".to_string()),
        _ => None,
    }
}

pub(super) fn looks_like_target_file_hint(value: &str) -> bool {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return false;
    }

    normalized.contains("src/")
        || normalized.contains("mcp-server/")
        || normalized.contains("web/src/")
        || normalized.contains("*.rs")
        || normalized.contains("*.ts")
        || normalized.contains("*.tsx")
        || normalized.contains(".rs")
        || normalized.contains(".ts")
        || normalized.contains(".tsx")
        || normalized.contains("**")
}

pub(super) fn looks_like_verification_command_hint(value: &str) -> bool {
    let normalized = value.trim();
    if normalized.is_empty() {
        return false;
    }
    let first = normalized
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    matches!(
        first.as_str(),
        "npm"
            | "pnpm"
            | "yarn"
            | "cargo"
            | "uv"
            | "pytest"
            | "python"
            | "bash"
            | "sh"
            | "go"
            | "node"
            | "./gradlew"
            | "gradle"
    ) || normalized.contains(" test")
        || normalized.contains(" typecheck")
        || normalized.contains(" lint")
        || normalized.contains("verify")
}

pub(super) fn parse_directive_structured_fields(
    instruction: &str,
    task_title: &str,
) -> DirectiveStructuredFields {
    let mut fields = DirectiveStructuredFields {
        goal: None,
        target_files: Vec::new(),
        verification_commands: Vec::new(),
        non_goals: Vec::new(),
        work_execution_mode: None,
    };

    for raw_line in instruction.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some((key, value)) = parse_structured_directive_kv_line(trimmed) {
            let normalized_key = normalize_structured_directive_key(&key);
            if is_goal_field_key(&normalized_key) {
                if fields.goal.is_none() {
                    fields.goal = Some(truncate_with_ellipsis(value.trim(), 220));
                }
                continue;
            }
            if is_target_files_field_key(&normalized_key) {
                for item in split_structured_directive_values(&value) {
                    push_unique_structured_value(&mut fields.target_files, &item, 8, 160);
                }
                continue;
            }
            if is_verification_field_key(&normalized_key) {
                for item in split_structured_directive_values(&value) {
                    push_unique_structured_value(&mut fields.verification_commands, &item, 8, 180);
                }
                continue;
            }
            if is_non_goals_field_key(&normalized_key) {
                for item in split_structured_directive_values(&value) {
                    push_unique_structured_value(&mut fields.non_goals, &item, 6, 180);
                }
                continue;
            }
            if is_execution_mode_field_key(&normalized_key) {
                if normalized_key == "forcesingle" {
                    if parse_boolish(&value) {
                        fields.work_execution_mode = Some("single".to_string());
                    }
                    continue;
                }
                if normalized_key == "forcemulti" {
                    if parse_boolish(&value) {
                        fields.work_execution_mode = Some("multi".to_string());
                    }
                    continue;
                }
                if let Some(mode) = normalize_work_execution_mode(&value) {
                    fields.work_execution_mode = Some(mode);
                }
                continue;
            }
        }

        let normalized_line = strip_markdown_checkbox_prefix(strip_ordered_list_prefix(
            strip_unordered_list_prefix(trimmed),
        ))
        .trim();
        if normalized_line.is_empty() {
            continue;
        }

        if fields.goal.is_none()
            && (normalized_line.contains("목표")
                || normalized_line.to_lowercase().contains("goal")
                || normalized_line.to_lowercase().contains("objective"))
            && let Some((_, value)) = parse_structured_directive_kv_line(normalized_line)
        {
            fields.goal = Some(truncate_with_ellipsis(value.trim(), 220));
            continue;
        }

        if looks_like_target_file_hint(normalized_line) {
            push_unique_structured_value(&mut fields.target_files, normalized_line, 8, 160);
            continue;
        }

        if looks_like_verification_command_hint(normalized_line)
            && (normalized_line.to_lowercase().contains("test")
                || normalized_line.to_lowercase().contains("verify")
                || normalized_line.to_lowercase().contains("typecheck")
                || normalized_line.to_lowercase().contains("lint")
                || normalized_line.to_lowercase().contains("cargo")
                || normalized_line.to_lowercase().contains("npm")
                || normalized_line.to_lowercase().contains("pnpm"))
        {
            push_unique_structured_value(
                &mut fields.verification_commands,
                normalized_line,
                8,
                180,
            );
            continue;
        }

        let lowered = normalized_line.to_lowercase();
        if lowered.contains("비범위")
            || lowered.contains("제외")
            || lowered.contains("non-goal")
            || lowered.contains("non goal")
            || lowered.contains("out of scope")
        {
            push_unique_structured_value(&mut fields.non_goals, normalized_line, 6, 180);
        }
    }

    if fields.goal.is_none() {
        let trimmed_title = task_title.trim();
        if !trimmed_title.is_empty() && trimmed_title != "새 작업" {
            fields.goal = Some(truncate_with_ellipsis(trimmed_title, 220));
        }
    }

    fields
}

// ── Simple mode inference ────────────────────────────────────────────────

pub(super) fn infer_simple_mode_target_files(
    instruction: &str,
    file_candidates: &[String],
    project_context: Option<&ProjectContext>,
) -> Vec<String> {
    // P3: 한글 키워드를 영어로 변환한 뒤 토큰 추출 (한글은 파일 경로 contains 매칭 실패)
    let translated = translate_korean_keywords(instruction);
    let normalized = translated.to_lowercase();

    // Try to match instruction keywords against actual file paths from git
    if !file_candidates.is_empty() {
        // Extract meaningful tokens from instruction (words 3+ chars, skip common stop words)
        let stop_words = [
            "the",
            "and",
            "for",
            "with",
            "that",
            "this",
            "from",
            "into",
            "해서",
            "하고",
            "하면",
            "에서",
            "으로",
            "를",
            "을",
            "의",
            "이",
            "가",
            "하다",
            "한다",
            "했다",
            "하세요",
            "합니다",
            "있다",
            "있는",
        ];
        let tokens: Vec<&str> = normalized
            .split(|ch: char| !ch.is_alphanumeric() && ch != '-' && ch != '_' && ch != '.')
            .filter(|token| token.len() >= 3 && !stop_words.contains(token))
            .collect();

        let matched: Vec<String> = file_candidates
            .iter()
            .filter(|path| {
                let path_lower = path.to_lowercase();
                tokens.iter().any(|token| path_lower.contains(*token))
            })
            .take(8)
            .cloned()
            .collect();

        if !matched.is_empty() {
            return matched;
        }
    }

    let inferred_from_project =
        infer_target_files_from_project_context(&normalized, file_candidates, project_context);
    if !inferred_from_project.is_empty() {
        return inferred_from_project;
    }

    // Fallback: glob patterns based on keyword detection
    let frontend_tokens = [
        "frontend",
        "ui",
        "ux",
        "dashboard",
        "homepage",
        "website",
        "landing",
        "builder",
        "editor",
        "drag",
        "drop",
        "dnd",
        "block",
        "section",
        "template",
        "component",
        "react",
        "web/",
        ".tsx",
        ".ts",
        "화면",
        "페이지",
        "프론트",
    ];
    let backend_tokens = [
        "backend",
        "api",
        "server",
        "runtime",
        "mcp",
        "rust",
        ".rs",
        "도메인",
        "엔드포인트",
        "백엔드",
    ];
    let rag_tokens = [
        "rag",
        "retrieval",
        "index",
        "embedding",
        "knowledge-base",
        "knowledge base",
    ];

    let mut targets = Vec::<String>::new();
    if contains_any_token(&normalized, &backend_tokens) {
        targets.push("mcp-server/src/**".to_string());
    }
    if contains_any_token(&normalized, &frontend_tokens) {
        targets.push("web/src/**".to_string());
    }
    if contains_any_token(&normalized, &rag_tokens) {
        targets.push("rag-engine/**".to_string());
        targets.push("knowledge-base/**".to_string());
    }

    if targets.is_empty() {
        targets.push("mcp-server/src/**".to_string());
        targets.push("web/src/**".to_string());
    }

    targets
}

fn infer_target_files_from_project_context(
    normalized: &str,
    file_candidates: &[String],
    project_context: Option<&ProjectContext>,
) -> Vec<String> {
    let Some(project_context) = project_context else {
        return Vec::new();
    };

    let frontend_tokens = [
        "frontend",
        "ui",
        "ux",
        "homepage",
        "website",
        "landing",
        "page",
        "builder",
        "editor",
        "drag",
        "drop",
        "dnd",
        "block",
        "section",
        "template",
        "component",
        "design",
        "screen",
        "react",
        "vite",
    ];
    let backend_tokens = [
        "backend", "api", "server", "runtime", "mcp", "rust", "handler", "endpoint",
    ];
    let rag_tokens = [
        "rag",
        "retrieval",
        "embedding",
        "search",
        "knowledge",
        "index",
    ];
    let design_system_tokens = [
        "designsystem",
        "design system",
        "token",
        "theme",
        "typography",
    ];

    let frontend_requested = contains_any_token(normalized, &frontend_tokens);
    let backend_requested = contains_any_token(normalized, &backend_tokens);
    let rag_requested = contains_any_token(normalized, &rag_tokens);
    let design_system_requested = contains_any_token(normalized, &design_system_tokens);

    let mut targets = Vec::<String>::new();

    if frontend_requested {
        push_node_source_roots(
            &mut targets,
            project_context,
            file_candidates,
            NodePackageKind::FrontendApp,
        );
    }
    if design_system_requested {
        push_node_source_roots(
            &mut targets,
            project_context,
            file_candidates,
            NodePackageKind::DesignSystem,
        );
    }
    if backend_requested {
        push_rust_source_roots(&mut targets, project_context, file_candidates);
    }
    if rag_requested {
        push_python_source_roots(&mut targets, project_context);
    }

    if targets.is_empty()
        && project_context.node.len() == 1
        && project_context.rust.is_none()
        && project_context.python.is_empty()
    {
        if has_frontend_app_package(project_context) {
            push_node_source_roots(
                &mut targets,
                project_context,
                file_candidates,
                NodePackageKind::FrontendApp,
            );
        }
    } else if targets.is_empty()
        && project_context.node.is_empty()
        && project_context.rust.is_some()
        && project_context.python.is_empty()
    {
        push_rust_source_roots(&mut targets, project_context, file_candidates);
    } else if targets.is_empty()
        && project_context.node.is_empty()
        && project_context.rust.is_none()
        && !project_context.python.is_empty()
    {
        push_python_source_roots(&mut targets, project_context);
    }

    targets.truncate(8);
    targets
}

#[derive(Clone, Copy)]
enum NodePackageKind {
    FrontendApp,
    DesignSystem,
}

fn has_frontend_app_package(project_context: &ProjectContext) -> bool {
    project_context
        .node
        .iter()
        .any(|pkg| is_frontend_app_package(&pkg.path, &pkg.name, pkg.framework.as_deref()))
}

fn is_frontend_app_package(path: &str, name: &str, framework: Option<&str>) -> bool {
    let normalized_path = path.to_lowercase();
    let normalized_name = name.to_lowercase();
    let is_design_system = normalized_path.contains("design")
        || normalized_name.contains("design")
        || normalized_name.contains("token");

    !is_design_system
        && (framework.is_some()
            || normalized_path.contains("web")
            || normalized_name.contains("web")
            || normalized_name.contains("app"))
}

fn is_design_system_package(path: &str, name: &str) -> bool {
    let normalized_path = path.to_lowercase();
    let normalized_name = name.to_lowercase();
    normalized_path.contains("design")
        || normalized_name.contains("design")
        || normalized_name.contains("token")
}

fn push_node_source_roots(
    targets: &mut Vec<String>,
    project_context: &ProjectContext,
    file_candidates: &[String],
    kind: NodePackageKind,
) {
    for pkg in &project_context.node {
        let matches_kind = match kind {
            NodePackageKind::FrontendApp => {
                is_frontend_app_package(&pkg.path, &pkg.name, pkg.framework.as_deref())
            }
            NodePackageKind::DesignSystem => is_design_system_package(&pkg.path, &pkg.name),
        };
        if !matches_kind {
            continue;
        }

        let preferred_dirs: &[&str] = if pkg
            .framework
            .as_deref()
            .is_some_and(|framework| framework.contains("Next"))
        {
            &["app", "src", "components"]
        } else {
            &["src", "app", "components"]
        };
        if let Some(pattern) = resolve_source_pattern(&pkg.path, preferred_dirs, file_candidates) {
            push_unique_target(targets, pattern);
        }
    }
}

fn push_rust_source_roots(
    targets: &mut Vec<String>,
    project_context: &ProjectContext,
    file_candidates: &[String],
) {
    let Some(rust) = &project_context.rust else {
        return;
    };

    for member in &rust.members {
        if let Some(pattern) = resolve_source_pattern(&member.path, &["src"], file_candidates) {
            push_unique_target(targets, pattern);
        }
    }
}

fn push_python_source_roots(targets: &mut Vec<String>, project_context: &ProjectContext) {
    for pkg in &project_context.python {
        let pattern = if pkg.path.is_empty() {
            "**/*.py".to_string()
        } else {
            format!("{}/**/*.py", pkg.path)
        };
        push_unique_target(targets, pattern);
    }
}

fn resolve_source_pattern(
    base_path: &str,
    preferred_dirs: &[&str],
    file_candidates: &[String],
) -> Option<String> {
    let normalized_base = base_path.trim_matches('/');
    let mut patterns = Vec::<String>::new();

    for dir in preferred_dirs {
        let pattern = if normalized_base.is_empty() {
            format!("{dir}/**")
        } else {
            format!("{normalized_base}/{dir}/**")
        };
        patterns.push(pattern);
    }

    if !normalized_base.is_empty() {
        patterns.push(format!("{normalized_base}/**"));
    }

    for pattern in &patterns {
        let prefix = pattern.trim_end_matches("**");
        if file_candidates
            .iter()
            .any(|candidate| candidate.starts_with(prefix))
        {
            return Some(pattern.clone());
        }
    }

    patterns.into_iter().next()
}

fn push_unique_target(targets: &mut Vec<String>, candidate: String) {
    if !candidate.is_empty() && !targets.contains(&candidate) {
        targets.push(candidate);
    }
}

pub(super) fn infer_simple_mode_verification_commands(
    target_files: &[String],
    project_context: Option<&ProjectContext>,
) -> Vec<String> {
    let inferred_from_context =
        infer_verification_commands_from_project_context(target_files, project_context);
    if !inferred_from_context.is_empty() {
        return inferred_from_context;
    }

    let normalized_paths = target_files
        .iter()
        .map(|path| path.to_lowercase())
        .collect::<Vec<_>>();
    let has_backend_scope = normalized_paths
        .iter()
        .any(|path| path.contains("mcp-server/") || path.ends_with(".rs") || path.contains(".rs"));
    let has_frontend_scope = normalized_paths.iter().any(|path| {
        path.contains("web/")
            || path.ends_with(".ts")
            || path.ends_with(".tsx")
            || path.contains(".ts")
            || path.contains(".tsx")
            || path.contains(".css")
    });
    let has_rag_scope = normalized_paths
        .iter()
        .any(|path| path.contains("rag-engine/") || path.contains("knowledge-base/"));

    let mut commands = Vec::<String>::new();
    if has_backend_scope {
        commands.push("cargo test --no-fail-fast -p mcp-server".to_string());
    }
    if has_frontend_scope {
        commands.push("npm -C web run -s typecheck".to_string());
    }
    if has_rag_scope {
        commands.push("uv run --project rag-engine rag-engine/cli.py status".to_string());
    }

    if commands.is_empty() {
        commands.push("cargo test --no-fail-fast -p mcp-server".to_string());
        commands.push("npm -C web run -s typecheck".to_string());
    }

    commands
}

fn infer_verification_commands_from_project_context(
    target_files: &[String],
    project_context: Option<&ProjectContext>,
) -> Vec<String> {
    let Some(project_context) = project_context else {
        return Vec::new();
    };

    let mut commands = Vec::<String>::new();
    let mut seen = HashSet::<String>::new();
    let normalized_paths = target_files
        .iter()
        .map(|path| path.to_lowercase())
        .collect::<Vec<_>>();

    if normalized_paths.is_empty() {
        return commands;
    }

    if let Some(rust) = &project_context.rust {
        let mut matched_members = Vec::<String>::new();
        for member in &rust.members {
            let member_prefix = if member.path == "." {
                "src/".to_string()
            } else {
                format!("{}/", member.path.trim_matches('/'))
            };
            if normalized_paths.iter().any(|path| {
                path.starts_with(&member_prefix)
                    || path.starts_with(&format!("{member_prefix}src/"))
                    || path.ends_with(".rs")
            }) {
                matched_members.push(member.name.clone());
            }
        }

        let cargo_command = match matched_members.len() {
            0 => None,
            1 => Some(format!("cargo test --quiet -p {}", matched_members[0])),
            _ => Some("cargo test --quiet --workspace".to_string()),
        };
        if let Some(command) = cargo_command
            && seen.insert(command.clone())
        {
            commands.push(command);
        }
    }

    let mut node_packages = project_context.node.clone();
    node_packages.sort_by(|a, b| b.path.len().cmp(&a.path.len()));
    const NODE_SCRIPT_PRIORITY: &[&str] = &["typecheck", "type-check", "tsc", "check", "test"];

    for pkg in &node_packages {
        let normalized_pkg_path = pkg.path.to_lowercase();
        if !normalized_paths.iter().any(|path| {
            normalized_pkg_path.is_empty()
                || path.starts_with(&format!("{normalized_pkg_path}/"))
                || path == &normalized_pkg_path
        }) {
            continue;
        }

        for &script_name in NODE_SCRIPT_PRIORITY {
            if !pkg.scripts.contains_key(script_name) {
                continue;
            }
            let command = if pkg.path.is_empty() {
                format!("npm run {script_name}")
            } else {
                format!("npm -C {} run {script_name}", pkg.path)
            };
            if seen.insert(command.clone()) {
                commands.push(command);
            }
            break;
        }
    }

    for pkg in &project_context.python {
        let normalized_pkg_path = pkg.path.to_lowercase();
        if !pkg.has_pytest {
            continue;
        }
        if !normalized_paths.iter().any(|path| {
            normalized_pkg_path.is_empty()
                || path.starts_with(&format!("{normalized_pkg_path}/"))
                || path.ends_with(".py")
        }) {
            continue;
        }

        let command = if pkg.path.is_empty() {
            "python -m pytest --tb=short -q".to_string()
        } else {
            format!("python -m pytest {} --tb=short -q", pkg.path)
        };
        if seen.insert(command.clone()) {
            commands.push(command);
        }
    }

    commands
}

pub(super) fn infer_simple_mode_non_goals(risk_level: &str) -> Vec<String> {
    let mut items = vec![
        "요청 범위를 벗어난 확장 작업은 별도 합의 없이 진행하지 않는다.".to_string(),
        "결과를 만들 때 판단 근거와 남은 리스크를 함께 보고한다.".to_string(),
    ];
    if risk_level == RISK_LEVEL_HIGH {
        items.push("운영 리스크가 큰 변경은 별도 승인 없이 진행하지 않는다.".to_string());
    }
    items
}

pub(super) fn estimate_draft_minutes(
    risk_level: &str,
    target_files: &[String],
    verification_commands: &[String],
) -> u32 {
    let mut estimate = 20u32;
    estimate = estimate.saturating_add((target_files.len().min(8) as u32) * 9);
    estimate = estimate.saturating_add((verification_commands.len().min(6) as u32) * 7);

    match risk_level.trim().to_lowercase().as_str() {
        RISK_LEVEL_HIGH => estimate = estimate.saturating_add(25),
        "medium" => estimate = estimate.saturating_add(12),
        _ => {}
    }

    estimate.clamp(20, 240)
}

pub(super) fn looks_like_analysis_only_simple_mode_request(instruction: &str) -> bool {
    let normalized = instruction.to_lowercase();
    let analysis_tokens = [
        "분석",
        "조사",
        "원인",
        "확인",
        "검토",
        "진단",
        "파악",
        "리뷰",
        "설명",
        "analysis",
        "analyze",
        "investigate",
        "inspect",
        "audit",
        "review",
        "explain",
    ];

    contains_any_token(&normalized, &analysis_tokens)
        && !contains_any_hint(&normalized, &CODE_CHANGE_ACTION_HINTS)
}

fn build_simple_mode_goal_from_instruction(instruction: &str, title: &str) -> String {
    let normalized = instruction.to_lowercase();
    let bug_tokens = [
        "bug", "fix", "오류", "버그", "에러", "error", "crash", "실패", "broken",
    ];
    let feature_tokens = [
        "feature",
        "add",
        "implement",
        "추가",
        "기능",
        "구현",
        "신규",
        "new",
        "homepage",
        "website",
        "landing",
        "builder",
        "editor",
        "drag",
        "drop",
        "dnd",
        "사용자",
        "사용성",
        "ux",
        "ui",
        "쉽게",
        "간단",
        "설정",
        "구성",
        "만들",
        "경험",
    ];
    let refactor_tokens = [
        "refactor",
        "cleanup",
        "리팩토링",
        "정리",
        "개선",
        "optimize",
        "최적화",
    ];

    if contains_any_token(&normalized, &bug_tokens) {
        format!(
            "{} — 버그 재현 및 근본 원인 수정 후 테스트 통과까지 완료한다.",
            title
        )
    } else if looks_like_analysis_only_simple_mode_request(instruction) {
        format!(
            "{} — 필요한 분석과 판단 근거를 정리해 실행 가능한 결과로 마무리한다.",
            title
        )
    } else if contains_any_token(&normalized, &feature_tokens) {
        format!("{} — 기능 구현 후 빌드·타입체크 통과까지 완료한다.", title)
    } else if contains_any_token(&normalized, &refactor_tokens) {
        format!(
            "{} — 리팩토링 후 기존 테스트 통과 및 동작 보존까지 완료한다.",
            title
        )
    } else {
        "요청한 작업을 수행하고 결과와 확인 근거를 함께 보고한다.".to_string()
    }
}

fn should_generate_simple_mode_goal(
    fields: &DirectiveStructuredFields,
    instruction: &str,
    title: &str,
) -> bool {
    let Some(goal) = fields
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return true;
    };

    if goal != title.trim() {
        return false;
    }

    let normalized_goal = goal.to_lowercase();
    !contains_any_hint(&normalized_goal, &CODE_CHANGE_ACTION_HINTS)
        && !looks_like_analysis_only_simple_mode_request(instruction)
}

pub(super) fn build_simple_mode_structured_fields(
    mut fields: DirectiveStructuredFields,
    instruction: &str,
    risk_level: &str,
    file_candidates: &[String],
    project_context: Option<&ProjectContext>,
) -> (DirectiveStructuredFields, Vec<String>) {
    let mut notices = Vec::<String>::new();
    let title = build_task_title_from_instruction(instruction);

    if should_generate_simple_mode_goal(&fields, instruction, &title) {
        fields.goal = Some(build_simple_mode_goal_from_instruction(instruction, &title));
        notices.push("goal 초안을 자동 생성했습니다.".to_string());
    }

    if fields.target_files.is_empty() {
        for item in infer_simple_mode_target_files(instruction, file_candidates, project_context) {
            push_unique_structured_value(&mut fields.target_files, &item, 8, 160);
        }
        notices.push("scope(targetFiles) 초안을 자동 생성했습니다.".to_string());
    }

    if fields.verification_commands.is_empty() {
        for item in infer_simple_mode_verification_commands(&fields.target_files, project_context) {
            push_unique_structured_value(&mut fields.verification_commands, &item, 8, 180);
        }
        notices.push("verificationCommands 초안을 자동 생성했습니다.".to_string());
    }

    if fields.non_goals.is_empty() {
        for item in infer_simple_mode_non_goals(risk_level) {
            push_unique_structured_value(&mut fields.non_goals, &item, 6, 180);
        }
        notices.push("nonGoals 초안을 자동 생성했습니다.".to_string());
    }

    (fields, notices)
}

// ── Follow-up detection ──────────────────────────────────────────────────

pub(super) fn is_follow_up_instruction(instruction: &str) -> bool {
    let normalized = instruction.to_lowercase();
    normalized.contains("[follow-up:")
        || normalized.contains("후속 작업 진행 요청")
        || normalized.contains("relatedworkid")
}

pub(super) fn parse_follow_up_repeat_confirmation(instruction: &str) -> bool {
    let normalized = instruction.to_lowercase();
    if normalized.contains("[confirm-repeat]") || normalized.contains("confirm_repeat=true") {
        return true;
    }

    for raw_line in instruction.lines() {
        let Some((key, value)) = parse_structured_directive_kv_line(raw_line) else {
            continue;
        };
        let normalized_key = normalize_structured_directive_key(&key);
        if is_repeat_confirmation_field_key(&normalized_key) && parse_boolish(&value) {
            return true;
        }
    }

    false
}

pub(super) fn normalize_follow_up_similarity_title(title: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let without_related = strip_follow_up_metadata_tail(trimmed);
    let without_prefix = without_related
        .trim()
        .strip_prefix("후속 작업 진행 요청:")
        .or_else(|| without_related.trim().strip_prefix("후속 작업 진행 요청"))
        .map(str::trim)
        .unwrap_or_else(|| without_related.trim());

    let lowered = without_prefix.to_lowercase();
    let mut compact = String::new();
    for ch in lowered.chars() {
        if ch.is_alphanumeric() || (ch >= '가' && ch <= '힣') {
            compact.push(ch);
        }
    }
    compact
}

pub(super) fn follow_up_titles_are_similar(left: &str, right: &str) -> bool {
    let left_compact = normalize_follow_up_similarity_title(left);
    let right_compact = normalize_follow_up_similarity_title(right);
    if left_compact.is_empty() || right_compact.is_empty() {
        return false;
    }
    if left_compact == right_compact {
        return true;
    }
    if left_compact.contains(&right_compact) || right_compact.contains(&left_compact) {
        return true;
    }

    let left_tokens = tokenize_alnum(&left_compact);
    let right_tokens = tokenize_alnum(&right_compact);
    if left_tokens.is_empty() || right_tokens.is_empty() {
        return false;
    }

    let left_set = left_tokens.into_iter().collect::<HashSet<_>>();
    let right_set = right_tokens.into_iter().collect::<HashSet<_>>();
    let overlap = left_set.intersection(&right_set).count();
    let left_ratio = overlap as f64 / left_set.len() as f64;
    let right_ratio = overlap as f64 / right_set.len() as f64;

    left_ratio >= 0.7 && right_ratio >= 0.7
}

pub(super) fn normalize_follow_up_similarity_body(instruction: &str) -> String {
    let mut parts = Vec::<String>::new();
    for raw_line in instruction.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((key, value)) = parse_structured_directive_kv_line(trimmed) {
            let normalized_key = normalize_structured_directive_key(&key);
            if matches!(
                normalized_key.as_str(),
                "relatedworkid"
                    | "relatedtitle"
                    | "internalmarker"
                    | "confirmrepeat"
                    | "repeatconfirm"
                    | "followupconfirm"
            ) {
                continue;
            }
            parts.push(value);
            continue;
        }
        parts.push(trimmed.to_string());
    }

    let raw = if parts.is_empty() {
        instruction.to_string()
    } else {
        parts.join(" ")
    };
    let normalized = strip_policy_only_hints(&raw.to_lowercase());
    normalized
        .chars()
        .map(|ch| {
            if ch.is_alphanumeric() || (ch >= '가' && ch <= '힣') {
                ch
            } else {
                ' '
            }
        })
        .collect::<String>()
}

pub(super) fn follow_up_bodies_are_similar(left: &str, right: &str) -> bool {
    let left_tokens = tokenize_alnum(&normalize_follow_up_similarity_body(left))
        .into_iter()
        .filter(|token| token.len() >= 3)
        .collect::<HashSet<_>>();
    let right_tokens = tokenize_alnum(&normalize_follow_up_similarity_body(right))
        .into_iter()
        .filter(|token| token.len() >= 3)
        .collect::<HashSet<_>>();
    if left_tokens.is_empty() || right_tokens.is_empty() {
        return false;
    }

    let overlap = left_tokens.intersection(&right_tokens).count();
    let left_ratio = overlap as f64 / left_tokens.len() as f64;
    let right_ratio = overlap as f64 / right_tokens.len() as f64;
    left_ratio >= 0.65 && right_ratio >= 0.65
}

pub(super) fn find_repeated_follow_up_directive_id(
    directives: &[DirectiveRecord],
    candidate_instruction: &str,
    candidate_title: &str,
) -> Option<String> {
    let related = extract_related_work_id_from_instruction(candidate_instruction);

    directives
        .iter()
        .filter(|directive| is_active_directive_status_for_follow_up(&directive.status))
        .filter(|directive| is_follow_up_instruction(&directive.instruction))
        .filter(|directive| {
            if let Some(related_work_id) = related.as_deref() {
                return extract_related_work_id_from_instruction(&directive.instruction).as_deref()
                    == Some(related_work_id);
            }
            true
        })
        .find(|directive| {
            let existing_title = build_task_title_from_instruction(&directive.instruction);
            follow_up_titles_are_similar(&existing_title, candidate_title)
                && follow_up_bodies_are_similar(&directive.instruction, candidate_instruction)
        })
        .map(|directive| directive.directive_id.clone())
}

pub(super) fn is_policy_repetition_follow_up_instruction(instruction: &str) -> bool {
    if !is_follow_up_instruction(instruction) {
        return false;
    }

    let validation_source = code_change_validation_source_text(instruction);
    let normalized = validation_source.trim().to_lowercase();
    if normalized.is_empty() {
        return false;
    }

    let stripped = strip_policy_only_hints(&normalized);
    let has_actionable_scope = contains_any_hint(&stripped, &CODE_CHANGE_ACTIONABLE_SCOPE_HINTS)
        && contains_any_hint(&stripped, &CODE_CHANGE_ACTION_HINTS)
        && contains_any_hint(&stripped, &CODE_CHANGE_STRONG_SCOPE_HINTS);

    contains_policy_only_hint(&normalized) && !has_actionable_scope
}

// ── Validation ───────────────────────────────────────────────────────────

fn code_change_validation_source_text(instruction: &str) -> String {
    let mut key_field_lines: Vec<String> = Vec::new();

    for line in instruction.lines() {
        let Some((_, value)) = parse_code_change_field_line(line) else {
            continue;
        };
        key_field_lines.push(value);
    }

    if key_field_lines.is_empty() {
        instruction.to_string()
    } else {
        key_field_lines.join("\n")
    }
}

pub(super) fn validate_code_change_only_directive(
    instruction: &str,
) -> Result<(), ApplicationError> {
    let validation_source = code_change_validation_source_text(instruction);
    let normalized = validation_source.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "instruction은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    let normalized_without_policy_only_hints = strip_policy_only_hints(&normalized);
    let has_explicit_code_scope = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_SCOPE_HINTS,
    );
    let has_actionable_code_scope = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_ACTIONABLE_SCOPE_HINTS,
    );
    let has_strong_code_scope = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_STRONG_SCOPE_HINTS,
    );
    let has_code_context = has_explicit_code_scope
        || contains_any_hint(
            &normalized_without_policy_only_hints,
            &CODE_CHANGE_CONTEXT_HINTS,
        );
    let has_code_change_action = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_ACTION_HINTS,
    );
    let has_negated_code_change_action = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_NEGATION_HINTS,
    ) || contains_compact_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_NEGATION_HINTS,
    );
    let has_policy_only_language = contains_policy_only_hint(&normalized);
    let has_artifact_focused_language = contains_any_hint(&normalized, &ARTIFACT_FOCUSED_HINTS);
    let has_artifact_only_override = contains_any_hint(&normalized, &ARTIFACT_ONLY_OVERRIDE_HINTS);
    let policy_only_without_concrete_code_scope = has_policy_only_language
        && (!has_actionable_code_scope || !has_code_change_action || !has_strong_code_scope);
    if policy_only_without_concrete_code_scope {
        return Err(ApplicationError::Validation(
            "이번 사이클부터 코드 변경형 작업만 허용됩니다. instruction에 코드 변경 범위(예: 파일/모듈 수정, 구현, 테스트)를 명시해 주세요."
                .to_string(),
        ));
    }
    if has_negated_code_change_action {
        return Err(ApplicationError::Validation(
            "이번 사이클부터 코드 변경형 작업만 허용됩니다. instruction에 코드 변경 범위(예: 파일/모듈 수정, 구현, 테스트)를 명시해 주세요."
                .to_string(),
        ));
    }
    // "코드 경로/키워드만 있고 실제 변경 동작이 없는" 읽기/조사형 지시를 차단한다.
    let has_code_change_intent =
        has_code_change_action && (has_explicit_code_scope || has_code_context);
    let artifact_focused_without_actionable_code_scope = has_artifact_focused_language
        && (has_artifact_only_override
            || !has_actionable_code_scope
            || !has_code_change_action
            || !has_strong_code_scope);

    if has_code_change_intent && !artifact_focused_without_actionable_code_scope {
        return Ok(());
    }

    Err(ApplicationError::Validation(
        "이번 사이클부터 코드 변경형 작업만 허용됩니다. instruction에 코드 변경 범위(예: 파일/모듈 수정, 구현, 테스트)를 명시해 주세요."
            .to_string(),
    ))
}

/// Phase 54: Estimate directive complexity and return a warning message if it exceeds threshold.
pub(super) fn estimate_directive_complexity(instruction: &str) -> Option<String> {
    const COMPLEXITY_KEYWORDS: &[&str] = &[
        "전체",
        "모든",
        "리팩터",
        "마이그레이션",
        "리팩토링",
        "모두",
        "전면",
        "아키텍처",
        "redesign",
        "refactor",
        "migrate",
        "all",
        "entire",
        "complete overhaul",
    ];
    let word_count = instruction.split_whitespace().count();
    let keyword_hits = COMPLEXITY_KEYWORDS
        .iter()
        .filter(|kw| instruction.contains(**kw))
        .count();
    if word_count > 100 || keyword_hits >= 2 {
        Some("지시가 복잡합니다. Chief가 작업을 세분화하도록 합니다.".to_string())
    } else {
        None
    }
}
