use std::collections::HashSet;

use super::{
    context_budget_policy::{
        RuntimeOrgLevel, RuntimeStage, resolve_org_level, resolve_runtime_stage,
        runtime_context_budget,
    },
    rag_context_policy::truncate_with_ellipsis,
};

const LANGUAGE_MAX_CHARS: usize = 64;
const STREAM_CONTENT_MAX_CHARS: usize = 24_000;
const DOD_ITEM_MAX_CHARS: usize = 320;
const COLLAB_ITEM_MAX_CHARS: usize = 260;
const ARTIFACT_ITEM_MAX_CHARS: usize = 220;
const COMPACTION_MARKER: &str = "\n...\n[중간 지시 생략: 컨텍스트 압축]\n...\n";

#[derive(Debug, Clone, Copy)]
pub struct InstructionPolicyContext<'a> {
    pub org_level: &'a str,
    pub stage: &'a str,
    pub language: Option<&'a str>,
    pub agent_type: Option<&'a str>,
}

pub fn validate_optional_language(language: Option<String>) -> Result<Option<String>, String> {
    let Some(language) = language else {
        return Ok(None);
    };

    let trimmed = language.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    if trimmed.chars().count() > LANGUAGE_MAX_CHARS {
        return Err(format!(
            "language는 {}자 이하여야 합니다.",
            LANGUAGE_MAX_CHARS
        ));
    }

    Ok(Some(trimmed.to_string()))
}

pub fn build_agent_instruction(command: &str, context: InstructionPolicyContext<'_>) -> String {
    let normalized = normalize_instruction_lines(command);
    if normalized.starts_with("args:") {
        return normalized;
    }

    let compacted_dod = compact_dod_section(&normalized, dod_item_limit(context.org_level));
    let compacted_collab = compact_named_bullet_section(
        &compacted_dod,
        &["협업 규칙:"],
        collaboration_item_limit(context.org_level),
        COLLAB_ITEM_MAX_CHARS,
    );
    let compacted = compact_named_bullet_section(
        &compacted_collab,
        &["권장 산출물(현재 stage 기준):", "권장 산출물:"],
        artifact_item_limit(context.stage),
        ARTIFACT_ITEM_MAX_CHARS,
    );

    let with_language = append_language_guide(&compacted, context.language);
    truncate_preserving_edges(
        &with_language,
        command_max_chars(context.org_level, context.stage, context.agent_type),
    )
}

pub fn truncate_stream_payload(raw: &str) -> String {
    let mut output: String = raw.chars().take(STREAM_CONTENT_MAX_CHARS).collect();
    if raw.chars().count() > STREAM_CONTENT_MAX_CHARS {
        output.push_str(" ...");
    }
    output
}

fn normalize_instruction_lines(raw: &str) -> String {
    let mut lines = Vec::new();
    let mut previous_blank = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !previous_blank && !lines.is_empty() {
                lines.push(String::new());
            }
            previous_blank = true;
            continue;
        }

        lines.push(trimmed.to_string());
        previous_blank = false;
    }

    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }

    lines.join("\n")
}

fn compact_dod_section(raw: &str, max_items: usize) -> String {
    compact_named_bullet_section(raw, &["DoD:"], max_items, DOD_ITEM_MAX_CHARS)
}

fn compact_named_bullet_section(
    raw: &str,
    section_headers: &[&str],
    max_items: usize,
    max_item_chars: usize,
) -> String {
    let mut lines = Vec::new();
    let mut in_section = false;
    let mut item_count = 0usize;
    let mut previous_blank = false;
    let mut seen_items = HashSet::<String>::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if section_headers.contains(&trimmed) {
            in_section = true;
            item_count = 0;
            seen_items.clear();
            lines.push(trimmed.to_string());
            previous_blank = false;
            continue;
        }

        if in_section {
            if trimmed.is_empty() {
                in_section = false;
                if !previous_blank {
                    lines.push(String::new());
                    previous_blank = true;
                }
                continue;
            }

            if let Some(bullet) = parse_section_bullet(trimmed) {
                let normalized = normalize_inline_whitespace(&bullet);
                if normalized.is_empty() {
                    continue;
                }
                let dedupe_key = normalized.to_lowercase();
                if !seen_items.insert(dedupe_key) {
                    continue;
                }
                if item_count < max_items {
                    item_count += 1;
                    lines.push(format!(
                        "- {}",
                        truncate_with_ellipsis(&normalized, max_item_chars)
                    ));
                    previous_blank = false;
                }
                continue;
            }

            in_section = false;
        }

        if trimmed.is_empty() {
            if !previous_blank && !lines.is_empty() {
                lines.push(String::new());
            }
            previous_blank = true;
            continue;
        }

        lines.push(trimmed.to_string());
        previous_blank = false;
    }

    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }

    lines.join("\n")
}

fn parse_section_bullet(line: &str) -> Option<String> {
    let trimmed = line.trim();
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(rest.trim().to_string());
        }
    }

    if let Some((head, rest)) = trimmed.split_once(". ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        return Some(rest.trim().to_string());
    }

    if let Some((head, rest)) = trimmed.split_once(") ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        return Some(rest.trim().to_string());
    }

    None
}

fn normalize_inline_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn append_language_guide(command: &str, language: Option<&str>) -> String {
    let Some(language) = language.map(str::trim).filter(|value| !value.is_empty()) else {
        return command.to_string();
    };

    if command.is_empty() {
        return format!(
            "[Response Language]\n모든 사용자 응답은 반드시 {}로 작성하고, 코드/명령어/경로는 원문을 유지하세요.",
            language
        );
    }

    format!(
        "{}\n\n[Response Language]\n모든 사용자 응답은 반드시 {}로 작성하고, 코드/명령어/경로는 원문을 유지하세요.",
        command, language
    )
}

fn dod_item_limit(org_level: &str) -> usize {
    match resolve_org_level(org_level) {
        RuntimeOrgLevel::Chief => 14,
        RuntimeOrgLevel::Member => 10,
        RuntimeOrgLevel::Lead => 12,
    }
}

fn collaboration_item_limit(org_level: &str) -> usize {
    match resolve_org_level(org_level) {
        RuntimeOrgLevel::Chief => 6,
        RuntimeOrgLevel::Member => 4,
        RuntimeOrgLevel::Lead => 5,
    }
}

fn artifact_item_limit(stage: &str) -> usize {
    match resolve_runtime_stage(stage) {
        RuntimeStage::Plan | RuntimeStage::Review => 6,
        _ => 5,
    }
}

fn command_max_chars(org_level: &str, stage: &str, agent_type: Option<&str>) -> usize {
    let base = runtime_context_budget(org_level, stage).command_max_chars;
    let multiplier = match agent_type.unwrap_or("").to_lowercase().as_str() {
        "claude" | "gemini" => 2,
        _ => 1,
    };
    base * multiplier
}

fn truncate_preserving_edges(value: &str, max_chars: usize) -> String {
    let char_count = value.chars().count();
    if char_count <= max_chars {
        return value.to_string();
    }

    let marker_len = COMPACTION_MARKER.chars().count();
    if max_chars <= marker_len + 32 {
        return truncate_with_ellipsis(value, max_chars);
    }

    let keep_chars = max_chars - marker_len;
    let head_len = keep_chars * 2 / 3;
    let tail_len = keep_chars - head_len;
    let chars = value.chars().collect::<Vec<_>>();
    let head = chars.iter().take(head_len).collect::<String>();
    let tail = chars
        .iter()
        .skip(chars.len().saturating_sub(tail_len))
        .collect::<String>();
    format!("{head}{COMPACTION_MARKER}{tail}")
}

#[cfg(test)]
mod tests {
    use super::{
        InstructionPolicyContext, STREAM_CONTENT_MAX_CHARS, build_agent_instruction,
        truncate_stream_payload, validate_optional_language,
    };

    #[test]
    fn validate_optional_language_rejects_too_long_values() {
        let input = "a".repeat(65);
        let result = validate_optional_language(Some(input));
        assert!(result.is_err());
    }

    #[test]
    fn build_agent_instruction_keeps_args_mode_unchanged() {
        let rendered = build_agent_instruction(
            "args: --help",
            InstructionPolicyContext {
                org_level: "lead",
                stage: "WORK",
                language: Some("Korean"),
                agent_type: None,
            },
        );
        assert_eq!(rendered, "args: --help");
    }

    #[test]
    fn build_agent_instruction_appends_language_guide() {
        let rendered = build_agent_instruction(
            "원인 분석해줘",
            InstructionPolicyContext {
                org_level: "lead",
                stage: "WORK",
                language: Some("Korean"),
                agent_type: None,
            },
        );

        assert!(rendered.contains("원인 분석해줘"));
        assert!(rendered.contains("Korean"));
        assert!(rendered.contains("[Response Language]"));
    }

    #[test]
    fn build_agent_instruction_limits_dod_items_for_member() {
        let rendered = build_agent_instruction(
            "DoD:\n- a\n- b\n- c\n- d\n- e\n- f\n- g\n- h\n- i\n- j\n- k\n- l",
            InstructionPolicyContext {
                org_level: "member",
                stage: "WORK",
                language: None,
                agent_type: None,
            },
        );

        assert!(rendered.contains("- j"));
        assert!(!rendered.contains("- k"));
        assert!(!rendered.contains("- l"));
    }

    #[test]
    fn build_agent_instruction_deduplicates_and_normalizes_numbered_items() {
        let rendered = build_agent_instruction(
            "DoD:\n1.  add tests\n- add   tests\n2) document   risk\n- DOCUMENT risk",
            InstructionPolicyContext {
                org_level: "lead",
                stage: "REVIEW",
                language: None,
                agent_type: None,
            },
        );

        assert_eq!(rendered.matches("- add tests").count(), 1);
        assert_eq!(rendered.matches("document risk").count(), 1);
    }

    #[test]
    fn build_agent_instruction_limits_collaboration_and_artifacts() {
        let rendered = build_agent_instruction(
            "협업 규칙:\n- a\n- b\n- c\n- d\n- e\n\n권장 산출물(현재 stage 기준):\n- x\n- y\n- z\n- zz\n- zzz\n- zzzz",
            InstructionPolicyContext {
                org_level: "member",
                stage: "WORK",
                language: None,
                agent_type: None,
            },
        );

        assert!(rendered.contains("- a"));
        assert!(rendered.contains("- d"));
        assert!(!rendered.contains("- e"));
        assert!(rendered.contains("- zzz"));
        assert!(!rendered.contains("- zzzz"));
    }

    #[test]
    fn build_agent_instruction_preserves_tail_contract_when_truncated() {
        let body = "상세 지시 문장 ".repeat(500);
        let rendered = build_agent_instruction(
            &format!("{}\n\n마지막 규칙", body),
            InstructionPolicyContext {
                org_level: "member",
                stage: "COMPOUND",
                language: Some("한국어"),
                agent_type: None,
            },
        );

        assert!(rendered.contains("[Response Language]"));
        assert!(rendered.contains("한국어"));
    }

    #[test]
    fn truncate_stream_payload_limits_length() {
        let payload = "x".repeat(STREAM_CONTENT_MAX_CHARS + 50);
        let rendered = truncate_stream_payload(&payload);
        assert!(rendered.ends_with(" ..."));
        assert!(rendered.chars().count() <= STREAM_CONTENT_MAX_CHARS + 4);
    }
}
