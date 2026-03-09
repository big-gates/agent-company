use crate::domain::runtime::rag_context_policy::truncate_with_ellipsis;

use super::{CODE_CHANGE_POLICY_ONLY_HINTS, contains_any_hint};

// ---------------------------------------------------------------------------
// AlnumTokenSpan
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(super) struct AlnumTokenSpan {
    pub(super) token: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

// ---------------------------------------------------------------------------
// Tokenization & compact helpers
// ---------------------------------------------------------------------------

pub(super) fn tokenize_alnum_with_spans(value: &str) -> Vec<AlnumTokenSpan> {
    let chars = value.chars().collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut index = 0usize;

    while index < chars.len() {
        if chars[index].is_alphanumeric() {
            let start = index;
            while index < chars.len() && chars[index].is_alphanumeric() {
                index += 1;
            }
            let token = chars[start..index].iter().collect::<String>();
            if !token.is_empty() {
                tokens.push(AlnumTokenSpan {
                    token,
                    start,
                    end: index,
                });
            }
            continue;
        }
        index += 1;
    }

    tokens
}

pub(super) fn tokenize_alnum(value: &str) -> Vec<String> {
    tokenize_alnum_with_spans(value)
        .into_iter()
        .map(|span| span.token)
        .collect()
}

pub(super) fn compact_alnum_chars(value: &str) -> Vec<char> {
    value.chars().filter(|ch| ch.is_alphanumeric()).collect()
}

pub(super) fn compact_alnum_chars_with_indices(value: &str) -> (Vec<char>, Vec<usize>) {
    let chars = value.chars().collect::<Vec<_>>();
    let mut compact_chars = Vec::new();
    let mut compact_indices = Vec::new();

    for (index, ch) in chars.into_iter().enumerate() {
        if ch.is_alphanumeric() {
            compact_chars.push(ch);
            compact_indices.push(index);
        }
    }

    (compact_chars, compact_indices)
}

// ---------------------------------------------------------------------------
// Hint / policy matching
// ---------------------------------------------------------------------------

pub(super) fn contains_compact_hint(normalized: &str, hints: &[&str]) -> bool {
    let compact_normalized = compact_alnum_chars(normalized);
    if compact_normalized.is_empty() {
        return false;
    }

    hints.iter().any(|hint| {
        let compact_hint = compact_alnum_chars(&hint.to_lowercase());
        if compact_hint.is_empty() || compact_hint.len() > compact_normalized.len() {
            return false;
        }

        compact_normalized
            .windows(compact_hint.len())
            .any(|window| window == compact_hint.as_slice())
    })
}

pub(super) fn policy_token_matches(token: &str, hint_token: &str) -> bool {
    token == hint_token || token.starts_with(hint_token)
}

pub(super) fn contains_policy_only_hint(normalized: &str) -> bool {
    if contains_any_hint(normalized, &CODE_CHANGE_POLICY_ONLY_HINTS)
        || contains_compact_hint(normalized, &CODE_CHANGE_POLICY_ONLY_HINTS)
    {
        return true;
    }

    let normalized_tokens = tokenize_alnum_with_spans(normalized);
    if normalized_tokens.is_empty() {
        return false;
    }

    CODE_CHANGE_POLICY_ONLY_HINTS.iter().any(|hint| {
        let hint_tokens = tokenize_alnum(&hint.to_lowercase());
        if hint_tokens.is_empty() || hint_tokens.len() > normalized_tokens.len() {
            return false;
        }

        normalized_tokens.windows(hint_tokens.len()).any(|window| {
            window
                .iter()
                .zip(hint_tokens.iter())
                .all(|(token, hint_token)| policy_token_matches(&token.token, hint_token))
        })
    })
}

pub(super) fn strip_policy_only_hints(normalized: &str) -> String {
    let direct_replaced = CODE_CHANGE_POLICY_ONLY_HINTS
        .iter()
        .fold(normalized.to_string(), |acc, hint| acc.replace(hint, " "));

    let spans = tokenize_alnum_with_spans(&direct_replaced);
    if spans.is_empty() {
        return direct_replaced;
    }

    let mut sanitized_chars = direct_replaced.chars().collect::<Vec<_>>();
    for hint in CODE_CHANGE_POLICY_ONLY_HINTS {
        let hint_tokens = tokenize_alnum(&hint.to_lowercase());
        if hint_tokens.is_empty() || hint_tokens.len() > spans.len() {
            continue;
        }

        for window_start in 0..=spans.len() - hint_tokens.len() {
            let window = &spans[window_start..window_start + hint_tokens.len()];
            let matched = window
                .iter()
                .zip(hint_tokens.iter())
                .all(|(token, hint_token)| policy_token_matches(&token.token, hint_token));

            if !matched {
                continue;
            }

            let start = window.first().map(|token| token.start).unwrap_or(0);
            let end = window.last().map(|token| token.end).unwrap_or(start);
            for ch in sanitized_chars[start..end].iter_mut() {
                *ch = ' ';
            }
        }
    }

    let (compact_chars, compact_index_map) = compact_alnum_chars_with_indices(&direct_replaced);
    if !compact_chars.is_empty() {
        for hint in CODE_CHANGE_POLICY_ONLY_HINTS {
            let compact_hint = compact_alnum_chars(&hint.to_lowercase());
            if compact_hint.is_empty() || compact_hint.len() > compact_chars.len() {
                continue;
            }

            for window_start in 0..=compact_chars.len() - compact_hint.len() {
                let window_end = window_start + compact_hint.len();
                if &compact_chars[window_start..window_end] != compact_hint.as_slice() {
                    continue;
                }

                let start = compact_index_map[window_start];
                let end = compact_index_map[window_end - 1] + 1;
                for ch in sanitized_chars[start..end].iter_mut() {
                    *ch = ' ';
                }
            }
        }
    }

    sanitized_chars.into_iter().collect()
}

// ---------------------------------------------------------------------------
// Code-change field parsing
// ---------------------------------------------------------------------------

pub(super) fn parse_code_change_field_line(line: &str) -> Option<(String, String)> {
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

    for delimiter in ['=', ':', '\u{ff1a}'] {
        let Some(index) = stripped.find(delimiter) else {
            continue;
        };
        let key = stripped[..index].trim().to_lowercase();
        if !matches!(
            key.as_str(),
            "instruction" | "title" | "scope" | "goal" | "targetfiles" | "verificationcommands"
        ) {
            continue;
        }

        let value = stripped[index + delimiter.len_utf8()..].trim();
        if value.is_empty() {
            continue;
        }
        return Some((key, value.to_string()));
    }

    None
}

// ---------------------------------------------------------------------------
// List / checkbox prefix stripping
// ---------------------------------------------------------------------------

pub(super) fn strip_unordered_list_prefix(value: &str) -> &str {
    value
        .trim_start()
        .trim_start_matches(|ch: char| ch == '-' || ch == '*' || ch == '+' || ch == '\u{2022}')
        .trim_start()
}

pub(super) fn strip_ordered_list_prefix(value: &str) -> &str {
    let trimmed = value.trim_start();
    if trimmed.is_empty() {
        return trimmed;
    }

    let bytes = trimmed.as_bytes();
    let mut cursor = 0usize;
    let parenthesized = if bytes.first() == Some(&b'(') {
        cursor += 1;
        true
    } else {
        false
    };

    let digits_start = cursor;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
        cursor += 1;
    }
    if cursor == digits_start {
        return trimmed;
    }

    if parenthesized {
        if cursor >= bytes.len() || bytes[cursor] != b')' {
            return trimmed;
        }
        cursor += 1;
        if cursor < bytes.len() && bytes[cursor] == b'.' {
            cursor += 1;
        }
    } else if cursor >= bytes.len() || !matches!(bytes[cursor], b'.' | b')') {
        return trimmed;
    } else {
        cursor += 1;
    }

    trimmed[cursor..].trim_start()
}

pub(super) fn strip_markdown_checkbox_prefix(value: &str) -> &str {
    let trimmed = value.trim_start();
    let Some(rest_after_open) = trimmed.strip_prefix('[') else {
        return trimmed;
    };
    let Some(close_index) = rest_after_open.find(']') else {
        return trimmed;
    };

    let marker = rest_after_open[..close_index].trim();
    let is_checkbox = marker.is_empty() || matches!(marker, "x" | "X" | "v" | "V" | "\u{2713}");
    if !is_checkbox {
        return trimmed;
    }

    rest_after_open[close_index + 1..].trim_start()
}

// ---------------------------------------------------------------------------
// Instruction parsing
// ---------------------------------------------------------------------------

pub(super) fn strip_instruction_list_prefix(line: &str) -> &str {
    let trimmed = line.trim_start();
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }

    if let Some((head, rest)) = trimmed.split_once(". ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        return rest.trim_start();
    }
    if let Some((head, rest)) = trimmed.split_once(") ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        return rest.trim_start();
    }

    trimmed
}

pub(super) fn normalize_instruction_key(raw: &str) -> String {
    raw.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

pub(super) fn extract_related_work_id_from_instruction(instruction: &str) -> Option<String> {
    let lowered = instruction.to_lowercase();
    let marker_prefix = "[follow-up:";
    if let Some(start) = lowered.find(marker_prefix) {
        let rest = &instruction[start + marker_prefix.len()..];
        if let Some(end) = rest.find(']') {
            let candidate = rest[..end].trim();
            if !candidate.is_empty() {
                return Some(candidate.to_string());
            }
        }
    }

    for raw_line in instruction.lines() {
        let line = strip_instruction_list_prefix(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let normalized_key = normalize_instruction_key(key);
        if !matches!(
            normalized_key.as_str(),
            "relatedworkid" | "originworkid" | "related"
        ) {
            continue;
        }

        let candidate = value
            .split_whitespace()
            .next()
            .map(|token| {
                token
                    .trim_matches(|ch: char| matches!(ch, '`' | ',' | '.' | ')' | '(' | '"' | '\''))
            })
            .unwrap_or("")
            .trim();
        if !candidate.is_empty() {
            return Some(candidate.to_string());
        }
    }

    None
}

pub(super) fn strip_follow_up_metadata_tail(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let lowered = trimmed.to_lowercase();
    let metadata_tokens = [
        " - originworkid:",
        " - relatedworkid:",
        " - origintitle:",
        " - relatedtitle:",
        " - internalmarker:",
        " | originworkid:",
        " | relatedworkid:",
        " | origintitle:",
        " | relatedtitle:",
        " | internalmarker:",
    ];

    let mut cut_index = trimmed.len();
    for token in metadata_tokens {
        if let Some(index) = lowered.find(token) {
            cut_index = cut_index.min(index);
        }
    }

    let candidate = trimmed[..cut_index].trim();
    if candidate.is_empty() {
        trimmed.to_string()
    } else {
        candidate.to_string()
    }
}

pub(super) fn build_task_title_from_instruction(instruction: &str) -> String {
    let mut headline = instruction
        .lines()
        .map(strip_instruction_list_prefix)
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string();

    let lowered = headline.to_lowercase();
    if lowered.starts_with("[follow-up:")
        && let Some(end) = headline.find(']')
    {
        headline = headline[end + 1..].trim().to_string();
    }
    headline = strip_follow_up_metadata_tail(&headline);

    headline = headline.replace("COMPOUND 후속 작업 착수", "후속 작업 진행");
    if headline.is_empty() {
        headline = "새 작업".to_string();
    }

    if let Some(related_work_id) = extract_related_work_id_from_instruction(instruction) {
        let normalized_related = related_work_id.trim();
        if !normalized_related.is_empty() {
            let headline_lower = headline.to_lowercase();
            if !headline_lower.contains("related:")
                && !headline_lower.contains("관련:")
                && !headline.contains(normalized_related)
            {
                headline = format!("{headline} (related: {normalized_related})");
            }
        }
    }

    truncate_with_ellipsis(&headline, 120)
}

// ---------------------------------------------------------------------------
// Token / keyword helpers
// ---------------------------------------------------------------------------

pub(super) fn contains_any_token(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// P3: 한글 키워드를 영어 파일 힌트로 변환한다.
/// 한글 지시는 `contains()`로 파일 경로와 매칭이 어려우므로 영어 동의어로 치환 후 토큰 탐색.
pub(super) fn translate_korean_keywords(text: &str) -> String {
    const MAPPINGS: &[(&str, &str)] = &[
        ("대시보드", "dashboard"),
        ("에이전트", "agent"),
        ("지시", "directive"),
        ("런타임", "runtime"),
        ("설정", "settings config"),
        ("프롬프트", "prompt"),
        ("보고서", "report"),
        ("사이클", "cycle"),
        ("단계", "stage"),
        ("승인", "approval"),
        ("검증", "verification"),
        ("실행", "execution"),
        ("로그", "log"),
        ("토큰", "token"),
        ("벤치마크", "benchmark"),
        ("메트릭", "metric"),
        ("워크스페이스", "workspace"),
        ("파이프라인", "pipeline"),
        ("임베딩", "embedding"),
        ("검색", "search retrieval"),
        ("인덱스", "index"),
        ("지식베이스", "knowledge"),
        ("사용자", "user"),
        ("홈페이지", "homepage website landing page"),
        ("웹사이트", "website site"),
        ("랜딩페이지", "landing page"),
        ("드래그앤드랍", "drag and drop dnd builder"),
        ("드래그앤드롭", "drag and drop dnd builder"),
        ("에디터", "editor builder"),
        ("빌더", "builder editor"),
        ("블록", "block section component"),
        ("섹션", "section block"),
        ("템플릿", "template block"),
        ("디자인", "design ui ux"),
        ("화면", "ui screen"),
        ("버튼", "button"),
        ("모달", "modal"),
        ("카드", "card"),
        ("목록", "list"),
        ("테이블", "table"),
        ("차트", "chart"),
        ("알림", "notification"),
        ("조직", "organization"),
        ("페르소나", "persona"),
        ("에러", "error"),
        ("버그", "bug"),
        ("개선", "improve"),
        ("추가", "add"),
        ("구성", "implement build compose"),
        ("만들", "build create implement"),
        ("수정", "fix update"),
        ("삭제", "delete remove"),
    ];
    let mut result = text.to_string();
    for (korean, english) in MAPPINGS {
        result = result.replace(korean, english);
    }
    result
}
