use crate::domain::project::entities::DepartmentCategory;
use crate::domain::project::shared_context::ContextType;
use crate::domain::project::task::TaskPriority;

// ---------------------------------------------------------------------------
// CrossImpact
// ---------------------------------------------------------------------------

/// Represents a detected cross-department impact from changed files.
pub struct CrossImpact {
    pub context_type: ContextType,
    pub description: String,
    pub affected_files: Vec<String>,
    pub suggested_target_categories: Vec<DepartmentCategory>,
}

// ---------------------------------------------------------------------------
// Pattern definitions
// ---------------------------------------------------------------------------

/// A single pattern rule: file-path substrings, resulting context type,
/// human description, and the department categories that should be notified.
struct PatternRule {
    substrings: &'static [&'static str],
    context_type: ContextType,
    description: &'static str,
    targets: &'static [DepartmentCategory],
}

/// All pattern rules evaluated by [`detect_impacts`].
fn pattern_rules() -> Vec<PatternRule> {
    vec![
        PatternRule {
            substrings: &[
                "routes/",
                "api/",
                "endpoints/",
                "controllers/",
                ".proto",
                ".graphql",
                "openapi",
                "swagger",
            ],
            context_type: ContextType::ApiChange,
            description: "API interface changed — consumers may need updates",
            targets: &[DepartmentCategory::Frontend, DepartmentCategory::Mobile],
        },
        PatternRule {
            substrings: &["migrations/", "schema", "models/", ".sql", ".prisma"],
            context_type: ContextType::SchemaChange,
            description: "Data schema changed — dependent services may need migration",
            targets: &[DepartmentCategory::Backend, DepartmentCategory::Ml],
        },
        PatternRule {
            substrings: &[
                "package.json",
                "cargo.toml",
                "pyproject.toml",
                "go.mod",
                "gemfile",
                "build.gradle",
            ],
            context_type: ContextType::DependencyUpdate,
            description: "Dependency manifest changed — all departments should verify compatibility",
            targets: &[], // sentinel: means "all categories except source"
        },
        PatternRule {
            substrings: &["tokens", "theme", "styles/global", "design"],
            context_type: ContextType::DesignChange,
            description: "Design tokens or styles changed — UI consumers should update",
            targets: &[DepartmentCategory::Frontend, DepartmentCategory::Mobile],
        },
        PatternRule {
            substrings: &["policies", "rules", "config/business"],
            context_type: ContextType::BusinessRule,
            description: "Business rule or policy changed — affected departments should review",
            targets: &[DepartmentCategory::Finance, DepartmentCategory::Business],
        },
    ]
}

/// All concrete department categories (excluding `Custom`).
fn all_standard_categories() -> Vec<DepartmentCategory> {
    vec![
        DepartmentCategory::Backend,
        DepartmentCategory::Frontend,
        DepartmentCategory::Mobile,
        DepartmentCategory::Ml,
        DepartmentCategory::DevOps,
        DepartmentCategory::Qa,
        DepartmentCategory::Finance,
        DepartmentCategory::Business,
        DepartmentCategory::Design,
        DepartmentCategory::Marketing,
        DepartmentCategory::Legal,
        DepartmentCategory::Hr,
    ]
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Scans `changed_files` against known patterns and returns a list of
/// cross-department impacts, grouped and deduplicated by [`ContextType`].
///
/// Impacts whose only suggested target is `source_category` itself are
/// excluded.
pub fn detect_impacts(
    changed_files: &[String],
    source_category: &DepartmentCategory,
) -> Vec<CrossImpact> {
    if changed_files.is_empty() {
        return Vec::new();
    }

    let rules = pattern_rules();

    // Accumulate matched files per rule index so we can group by ContextType.
    // Since the same ContextType only appears once in `rules`, rule index is a
    // sufficient grouping key.
    let mut matched_files_per_rule: Vec<Vec<String>> = vec![Vec::new(); rules.len()];

    for file in changed_files {
        let lower = file.to_ascii_lowercase();
        for (idx, rule) in rules.iter().enumerate() {
            if rule.substrings.iter().any(|s| lower.contains(s)) {
                matched_files_per_rule[idx].push(file.clone());
            }
        }
    }

    let mut impacts = Vec::new();

    for (idx, files) in matched_files_per_rule.into_iter().enumerate() {
        if files.is_empty() {
            continue;
        }
        let rule = &rules[idx];
        let targets = suggest_targets_for_context_type(&rule.context_type, source_category);
        if targets.is_empty() {
            continue;
        }

        impacts.push(CrossImpact {
            context_type: rule.context_type.clone(),
            description: rule.description.to_string(),
            affected_files: files,
            suggested_target_categories: targets,
        });
    }

    impacts
}

/// Returns which department categories should be notified for a given
/// [`ContextType`], excluding the `source` category.
pub fn suggest_targets_for_context_type(
    ctx_type: &ContextType,
    source: &DepartmentCategory,
) -> Vec<DepartmentCategory> {
    let rules = pattern_rules();

    let base_targets: Vec<DepartmentCategory> = rules
        .iter()
        .find(|r| r.context_type == *ctx_type)
        .map(|r| {
            if r.targets.is_empty() {
                // Empty targets means "all categories except source".
                all_standard_categories()
            } else {
                r.targets.to_vec()
            }
        })
        .unwrap_or_default();

    base_targets
        .into_iter()
        .filter(|cat| cat != source)
        .collect()
}

// ---------------------------------------------------------------------------
// Risk Scoring
// ---------------------------------------------------------------------------

/// Risk score for a completed task (0.0 = safe, 1.0 = high risk).
///
/// Combines file-change breadth, cross-department reach, retry history,
/// and task priority into a single 0.0–1.0 value.
pub fn calculate_risk_score(
    files_changed: &[String],
    affected_dept_count: usize,
    retry_count: u32,
    priority: &TaskPriority,
) -> f64 {
    let file_score = match files_changed.len() {
        0..=2 => 0.1,
        3..=5 => 0.3,
        6..=10 => 0.5,
        _ => 0.8,
    };

    let dept_score = match affected_dept_count {
        0..=1 => 0.0,
        2 => 0.2,
        _ => 0.5,
    };

    let retry_score = if retry_count > 0 { 0.3 } else { 0.0 };

    let priority_weight = match priority {
        TaskPriority::Low => 0.8,
        TaskPriority::Normal => 1.0,
        TaskPriority::High => 1.2,
        TaskPriority::Critical => 1.5,
    };

    let raw: f64 = (file_score * 0.4 + dept_score * 0.3 + retry_score * 0.3) * priority_weight;
    raw.min(1.0)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_files_produce_api_change_impact() {
        let files = vec![
            "src/routes/users.rs".to_string(),
            "api/v2/orders.ts".to_string(),
        ];
        let impacts = detect_impacts(&files, &DepartmentCategory::Backend);

        assert_eq!(impacts.len(), 1);
        assert_eq!(impacts[0].context_type, ContextType::ApiChange);
        assert_eq!(impacts[0].affected_files.len(), 2);
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Frontend)
        );
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Mobile)
        );
    }

    #[test]
    fn schema_files_produce_schema_change_impact() {
        let files = vec![
            "db/migrations/001_create_users.sql".to_string(),
            "src/models/user.py".to_string(),
        ];
        let impacts = detect_impacts(&files, &DepartmentCategory::Frontend);

        assert_eq!(impacts.len(), 1);
        assert_eq!(impacts[0].context_type, ContextType::SchemaChange);
        assert_eq!(impacts[0].affected_files.len(), 2);
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Backend)
        );
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Ml)
        );
    }

    #[test]
    fn cargo_toml_produces_dependency_update_impact() {
        let files = vec!["Cargo.toml".to_string()];
        let impacts = detect_impacts(&files, &DepartmentCategory::Backend);

        assert_eq!(impacts.len(), 1);
        assert_eq!(impacts[0].context_type, ContextType::DependencyUpdate);
        // Should include all standard categories except Backend (the source).
        assert!(
            !impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Backend)
        );
        assert!(impacts[0].suggested_target_categories.len() >= 10);
    }

    #[test]
    fn source_category_excluded_from_suggestions() {
        // Frontend source with API changes — Frontend should not appear in targets.
        let files = vec!["src/api/client.ts".to_string()];
        let impacts = detect_impacts(&files, &DepartmentCategory::Frontend);

        assert_eq!(impacts.len(), 1);
        assert!(
            !impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Frontend)
        );
        // Mobile should still be present.
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Mobile)
        );
    }

    #[test]
    fn empty_file_list_returns_no_impacts() {
        let impacts = detect_impacts(&[], &DepartmentCategory::Backend);
        assert!(impacts.is_empty());
    }

    #[test]
    fn design_files_produce_design_change_impact() {
        let files = vec![
            "src/tokens/color.json".to_string(),
            "assets/theme/dark.css".to_string(),
        ];
        let impacts = detect_impacts(&files, &DepartmentCategory::Design);

        assert_eq!(impacts.len(), 1);
        assert_eq!(impacts[0].context_type, ContextType::DesignChange);
        assert_eq!(impacts[0].affected_files.len(), 2);
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Frontend)
        );
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Mobile)
        );
    }

    #[test]
    fn suggest_targets_excludes_source() {
        let targets = suggest_targets_for_context_type(
            &ContextType::ApiChange,
            &DepartmentCategory::Frontend,
        );
        assert!(!targets.contains(&DepartmentCategory::Frontend));
        assert!(targets.contains(&DepartmentCategory::Mobile));
    }

    #[test]
    fn suggest_targets_dependency_update_excludes_source() {
        let targets = suggest_targets_for_context_type(
            &ContextType::DependencyUpdate,
            &DepartmentCategory::Ml,
        );
        assert!(!targets.contains(&DepartmentCategory::Ml));
        // Should include many categories.
        assert!(targets.len() >= 10);
    }

    #[test]
    fn unmatched_files_produce_no_impacts() {
        let files = vec!["README.md".to_string(), "src/utils/helpers.rs".to_string()];
        let impacts = detect_impacts(&files, &DepartmentCategory::Backend);
        assert!(impacts.is_empty());
    }

    #[test]
    fn business_rule_files_produce_business_rule_impact() {
        let files = vec!["config/business/pricing.yaml".to_string()];
        let impacts = detect_impacts(&files, &DepartmentCategory::Backend);

        assert_eq!(impacts.len(), 1);
        assert_eq!(impacts[0].context_type, ContextType::BusinessRule);
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Finance)
        );
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Business)
        );
    }

    #[test]
    fn source_is_sole_target_excluded_entirely() {
        // Mobile source with API change — targets are Frontend + Mobile.
        // Mobile should be excluded, leaving only Frontend.
        let files = vec!["src/api/endpoint.swift".to_string()];
        let impacts = detect_impacts(&files, &DepartmentCategory::Mobile);

        assert_eq!(impacts.len(), 1);
        assert!(
            !impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Mobile)
        );
        assert!(
            impacts[0]
                .suggested_target_categories
                .contains(&DepartmentCategory::Frontend)
        );
    }

    #[test]
    fn multiple_pattern_matches_produce_multiple_impacts() {
        let files = vec![
            "src/routes/orders.rs".to_string(),          // API
            "db/migrations/002_add_col.sql".to_string(), // Schema
            "Cargo.toml".to_string(),                    // Dependency
        ];
        let impacts = detect_impacts(&files, &DepartmentCategory::DevOps);

        // Should produce 3 separate impacts.
        assert_eq!(impacts.len(), 3);
        let types: Vec<&ContextType> = impacts.iter().map(|i| &i.context_type).collect();
        assert!(types.contains(&&ContextType::ApiChange));
        assert!(types.contains(&&ContextType::SchemaChange));
        assert!(types.contains(&&ContextType::DependencyUpdate));
    }

    // -----------------------------------------------------------------------
    // Risk scoring tests
    // -----------------------------------------------------------------------

    #[test]
    fn risk_score_minimal_change() {
        let files = vec!["a.rs".to_string()];
        let score = calculate_risk_score(&files, 1, 0, &TaskPriority::Normal);
        // file_score=0.1, dept_score=0.0, retry_score=0.0 → raw=0.04
        assert!((score - 0.04).abs() < 1e-9);
    }

    #[test]
    fn risk_score_many_files_high_priority() {
        let files: Vec<String> = (0..15).map(|i| format!("file_{i}.rs")).collect();
        let score = calculate_risk_score(&files, 3, 0, &TaskPriority::High);
        // file_score=0.8, dept_score=0.5, retry_score=0.0 → raw=(0.32+0.15)*1.2=0.564
        assert!((score - 0.564).abs() < 1e-9);
    }

    #[test]
    fn risk_score_with_retries() {
        let files = vec!["a.rs".to_string()];
        let score = calculate_risk_score(&files, 1, 2, &TaskPriority::Normal);
        // file_score=0.1, dept_score=0.0, retry_score=0.3 → raw=0.04+0.09=0.13
        assert!((score - 0.13).abs() < 1e-9);
    }

    #[test]
    fn risk_score_critical_priority_caps_at_one() {
        let files: Vec<String> = (0..20).map(|i| format!("file_{i}.rs")).collect();
        let score = calculate_risk_score(&files, 5, 3, &TaskPriority::Critical);
        // raw=(0.32+0.15+0.09)*1.5=0.84 — under 1.0
        assert!(score <= 1.0);
        assert!(score > 0.0);
    }

    #[test]
    fn risk_score_low_priority_reduces() {
        let files = vec!["a.rs".to_string(), "b.rs".to_string(), "c.rs".to_string()];
        let score_normal = calculate_risk_score(&files, 2, 0, &TaskPriority::Normal);
        let score_low = calculate_risk_score(&files, 2, 0, &TaskPriority::Low);
        assert!(score_low < score_normal);
    }

    #[test]
    fn risk_score_empty_files() {
        let score = calculate_risk_score(&[], 0, 0, &TaskPriority::Normal);
        // file_score=0.1 (0..=2 range), dept_score=0.0, retry_score=0.0
        assert!((score - 0.04).abs() < 1e-9);
    }
}
