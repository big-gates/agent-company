use serde::{Deserialize, Serialize};
use std::collections::HashSet;

// ---------------------------------------------------------------------------
// Quality scoring for single-output task evaluation
// ---------------------------------------------------------------------------

/// Breakdown of quality factors for a task output.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QualityFactors {
    /// Non-empty and sufficient length relative to difficulty
    pub completeness: f64,
    /// Markdown structure quality (headings, lists, code fences)
    pub structural_quality: f64,
    /// Word-level relevance between task description and output
    pub relevance: f64,
    /// Presence of code blocks when task requires code
    pub code_quality: f64,
    /// Length adequacy relative to difficulty expectations
    pub length_adequacy: f64,
}

/// Score a task output's quality (0.0-1.0) based on 5 weighted factors.
///
/// Returns (final_score, factors_breakdown).
///
/// Weights:
/// - completeness: 0.25
/// - structural_quality: 0.20
/// - relevance: 0.30
/// - code_quality: 0.15
/// - length_adequacy: 0.10
pub fn score_output(
    task_description: &str,
    output: &str,
    difficulty_score: f64,
) -> (f64, QualityFactors) {
    let completeness = compute_completeness(output, difficulty_score);
    let structural_quality = compute_structural_quality(output);
    let relevance = compute_relevance(task_description, output);
    let code_quality = compute_code_quality(task_description, output);
    let length_adequacy = compute_length_adequacy(output, difficulty_score);

    let score = (completeness * 0.25
        + structural_quality * 0.20
        + relevance * 0.30
        + code_quality * 0.15
        + length_adequacy * 0.10)
        .clamp(0.0, 1.0);

    let factors = QualityFactors {
        completeness,
        structural_quality,
        relevance,
        code_quality,
        length_adequacy,
    };

    (score, factors)
}

/// Completeness: empty=0, length > difficulty-based minimum = 1.0
fn compute_completeness(output: &str, difficulty_score: f64) -> f64 {
    if output.trim().is_empty() {
        return 0.0;
    }
    let word_count = output.split_whitespace().count();
    // Minimum word count scales with difficulty
    let min_words = if difficulty_score > 0.7 {
        50 // hard tasks need substantial output
    } else if difficulty_score > 0.4 {
        20 // medium
    } else {
        5 // easy
    };

    if word_count >= min_words {
        1.0
    } else {
        (word_count as f64 / min_words as f64).clamp(0.0, 1.0)
    }
}

/// Structural quality: presence of markdown structure (headings, lists, code fences)
fn compute_structural_quality(output: &str) -> f64 {
    if output.trim().is_empty() {
        return 0.0;
    }

    let mut heading_count = 0u32;
    let mut list_count = 0u32;
    let mut code_fence_count = 0u32;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            heading_count += 1;
        }
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("1.") {
            list_count += 1;
        }
        if trimmed.starts_with("```") {
            code_fence_count += 1;
        }
    }

    // Score based on structural element presence
    let mut score = 0.3_f64; // base score for non-empty output
    if heading_count > 0 {
        score += 0.25;
    }
    if list_count > 0 {
        score += 0.25;
    }
    if code_fence_count >= 2 {
        // At least one complete code block
        score += 0.2;
    }

    score.clamp(0.0, 1.0)
}

/// Relevance: Jaccard word similarity between task description and output
fn compute_relevance(task_description: &str, output: &str) -> f64 {
    if task_description.is_empty() || output.is_empty() {
        return 0.0;
    }

    let desc_lower = task_description.to_lowercase();
    let output_lower = output.to_lowercase();

    let desc_words: Vec<String> = desc_lower.split_whitespace().map(String::from).collect();
    let output_words: Vec<String> = output_lower.split_whitespace().map(String::from).collect();

    // Filter short words for better signal
    let desc_filtered: HashSet<&str> = desc_words
        .iter()
        .filter(|w| w.len() > 2)
        .map(|w| w.as_str())
        .collect();
    let output_filtered: HashSet<&str> = output_words
        .iter()
        .filter(|w| w.len() > 2)
        .map(|w| w.as_str())
        .collect();

    if desc_filtered.is_empty() {
        // Fallback: use unfiltered
        let desc_set: HashSet<&str> = desc_words.iter().map(|w| w.as_str()).collect();
        let output_set: HashSet<&str> = output_words.iter().map(|w| w.as_str()).collect();
        let intersection = desc_set.intersection(&output_set).count();
        let union = desc_set.union(&output_set).count();
        return if union > 0 {
            (intersection as f64 / union as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    let intersection = desc_filtered.intersection(&output_filtered).count();
    let union = desc_filtered.union(&output_filtered).count();

    if union > 0 {
        (intersection as f64 / union as f64).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Code quality: if task mentions code-related keywords, require code blocks
fn compute_code_quality(task_description: &str, output: &str) -> f64 {
    if output.trim().is_empty() {
        return 0.0;
    }
    let desc_lower = task_description.to_lowercase();
    let code_keywords = [
        "code",
        "implement",
        "fix",
        "test",
        "function",
        "class",
        "bug",
        "refactor",
    ];
    let needs_code = code_keywords.iter().any(|kw| desc_lower.contains(kw));

    if !needs_code {
        // Non-code task: full score
        return 1.0;
    }

    // Count code blocks
    let code_block_count = extract_code_block_count(output);

    if code_block_count >= 1 {
        1.0
    } else if output.contains("fn ")
        || output.contains("function ")
        || output.contains("def ")
        || output.contains("class ")
    {
        0.6 // Has code-like content but not in fenced blocks
    } else {
        0.2 // Code task but no code in output
    }
}

/// Count fenced code blocks in text
fn extract_code_block_count(text: &str) -> usize {
    let mut count = 0;
    let mut in_block = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if in_block {
                count += 1;
            }
            in_block = !in_block;
        }
    }
    count
}

/// Length adequacy: output length relative to difficulty expectations
fn compute_length_adequacy(output: &str, difficulty_score: f64) -> f64 {
    let word_count = output.split_whitespace().count();

    let (min_words, max_words) = if difficulty_score > 0.7 {
        (200, 2000)
    } else if difficulty_score > 0.4 {
        (100, 1000)
    } else {
        (50, 500)
    };

    if word_count < min_words {
        (word_count as f64 / min_words as f64).clamp(0.0, 1.0)
    } else if word_count > max_words {
        // Slight penalty for excessive length, but not too harsh
        (max_words as f64 / word_count as f64).clamp(0.5, 1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_output_scores_zero() {
        let (score, factors) = score_output("implement a function", "", 0.5);
        assert!(
            score < 0.05,
            "Empty output should score near 0, got {score}"
        );
        assert!(factors.completeness < 0.01);
    }

    #[test]
    fn good_output_scores_high() {
        let task = "implement a sorting function";
        let output = r#"# Sorting Function

Here is a sorting implementation:

```rust
fn bubble_sort(arr: &mut [i32]) {
    let n = arr.len();
    for i in 0..n {
        for j in 0..n-i-1 {
            if arr[j] > arr[j+1] {
                arr.swap(j, j+1);
            }
        }
    }
}
```

## Usage

- Call `bubble_sort(&mut vec)` to sort in place
- Time complexity: O(n²)
- Space complexity: O(1)

The function sorts the array using the bubble sort algorithm,
which repeatedly steps through the list, compares adjacent elements
and swaps them if they are in the wrong order.
"#;
        let (score, factors) = score_output(task, output, 0.5);
        assert!(score > 0.5, "Good output should score > 0.5, got {score}");
        assert!(factors.code_quality > 0.5);
        assert!(factors.structural_quality > 0.5);
    }

    #[test]
    fn non_code_task_doesnt_penalize_missing_code() {
        let task = "create a project summary document";
        let output = "This project is about building a web application with React and Rust. \
                      The frontend uses React 19 with Vite, and the backend uses Axum. \
                      We have implemented department-based task routing and quality scoring.";
        let (score, factors) = score_output(task, output, 0.3);
        assert!(
            factors.code_quality > 0.9,
            "Non-code task should not penalize missing code blocks, got {}",
            factors.code_quality
        );
        assert!(score > 0.3);
    }

    #[test]
    fn relevance_measures_word_overlap() {
        let task = "implement database connection pooling";
        let relevant_output = "Database connection pooling is implemented using a pool manager \
                               that maintains active connections and recycles them.";
        let irrelevant_output = "The weather today is sunny with a high of 75 degrees.";

        let (score_relevant, _) = score_output(task, relevant_output, 0.5);
        let (score_irrelevant, _) = score_output(task, irrelevant_output, 0.5);
        assert!(
            score_relevant > score_irrelevant,
            "Relevant output should score higher"
        );
    }

    #[test]
    fn difficulty_affects_length_expectations() {
        let short_output = "Done. The change has been applied successfully.";
        let (_, easy_factors) = score_output("update the label", short_output, 0.1);
        let (_, hard_factors) = score_output("redesign the architecture", short_output, 0.9);
        // Hard tasks with short output should have lower length_adequacy
        assert!(
            easy_factors.length_adequacy >= hard_factors.length_adequacy,
            "Easy tasks should be more lenient: easy={} hard={}",
            easy_factors.length_adequacy,
            hard_factors.length_adequacy
        );
    }

    #[test]
    fn score_is_clamped() {
        let (score, _) = score_output("test", "x", 0.0);
        assert!(score >= 0.0 && score <= 1.0);
    }
}
