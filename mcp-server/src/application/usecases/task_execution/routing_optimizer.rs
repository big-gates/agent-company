use serde::{Deserialize, Serialize};

use crate::domain::project::entities::ModelRoutingRule;

/// Optimized route recommendation
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OptimizedRoute {
    pub model_id: String,
    pub provider: String,
    pub estimated_cost: f64,
    pub score: f64,
    pub reasoning: String,
}

/// Model cost/quality/latency profile used for scoring
#[derive(Clone, Debug)]
pub struct ModelProfile {
    pub model_id: String,
    pub avg_cost: f64,
    pub avg_quality: f64,
    pub avg_latency_ms: f64,
}

/// RoutingOptimizer scores models by weighted cost/quality/latency
pub struct RoutingOptimizer;

impl RoutingOptimizer {
    /// Compute a weighted score for a model profile.
    /// Higher is better. quality_weight = 1.0 - cost_weight - latency_weight.
    pub fn score_model(profile: &ModelProfile, cost_weight: f64, latency_weight: f64) -> f64 {
        let quality_weight = (1.0 - cost_weight - latency_weight).max(0.0);
        // Normalize: cost and latency are "lower is better", quality is "higher is better"
        // Use inverse for cost/latency (avoid div-by-zero)
        let cost_score = if profile.avg_cost > 0.0 {
            1.0 / (1.0 + profile.avg_cost)
        } else {
            1.0
        };
        let latency_score = if profile.avg_latency_ms > 0.0 {
            1.0 / (1.0 + profile.avg_latency_ms / 1000.0)
        } else {
            1.0
        };
        let quality_score = profile.avg_quality;

        quality_weight * quality_score + cost_weight * cost_score + latency_weight * latency_score
    }

    /// Pick the best model from candidates given a routing rule's cost constraints.
    pub fn optimize_route(
        rule: &ModelRoutingRule,
        candidates: &[ModelProfile],
        difficulty_level: &str,
    ) -> Option<OptimizedRoute> {
        if candidates.is_empty() {
            return None;
        }

        let cost_weight = rule.cost_weight.clamp(0.0, 1.0);
        // Give some latency weight based on difficulty (hard tasks tolerate more latency)
        let latency_weight = match difficulty_level {
            "hard" => 0.05,
            "medium" => 0.1,
            _ => 0.15,
        };

        let mut best: Option<(f64, &ModelProfile)> = None;

        for profile in candidates {
            // If max_cost_per_task is set, skip models that exceed it
            if let Some(max_cost) = rule.max_cost_per_task {
                if profile.avg_cost > max_cost {
                    continue;
                }
            }

            let score = Self::score_model(profile, cost_weight, latency_weight);
            if best.as_ref().map_or(true, |(s, _)| score > *s) {
                best = Some((score, profile));
            }
        }

        best.map(|(score, profile)| {
            let reasoning = format!(
                "Selected {} (score: {:.3}, cost: ${:.4}, quality: {:.2}, latency: {:.0}ms) with cost_weight={:.2}",
                profile.model_id, score, profile.avg_cost, profile.avg_quality, profile.avg_latency_ms, cost_weight
            );
            OptimizedRoute {
                model_id: profile.model_id.clone(),
                provider: "auto".to_string(),
                estimated_cost: profile.avg_cost,
                score,
                reasoning,
            }
        })
    }
}

/// Resolve routing rule: department overrides take precedence over project rules.
pub fn resolve_routing_rule(
    project_routing: &std::collections::HashMap<String, ModelRoutingRule>,
    dept_routing: &std::collections::HashMap<String, ModelRoutingRule>,
    category: &str,
) -> Option<ModelRoutingRule> {
    // Department rule takes precedence
    if let Some(rule) = dept_routing.get(category) {
        return Some(rule.clone());
    }
    // Fall back to project rule
    project_routing.get(category).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_model_cost_heavy() {
        let cheap = ModelProfile {
            model_id: "cheap".into(),
            avg_cost: 0.001,
            avg_quality: 0.7,
            avg_latency_ms: 500.0,
        };
        let expensive = ModelProfile {
            model_id: "expensive".into(),
            avg_cost: 0.50,
            avg_quality: 0.75,
            avg_latency_ms: 200.0,
        };
        // With high cost weight, cheap model should score higher
        let cheap_score = RoutingOptimizer::score_model(&cheap, 0.8, 0.1);
        let expensive_score = RoutingOptimizer::score_model(&expensive, 0.8, 0.1);
        assert!(
            cheap_score > expensive_score,
            "cheap={cheap_score} should > expensive={expensive_score}"
        );
    }

    #[test]
    fn score_model_quality_heavy() {
        let cheap = ModelProfile {
            model_id: "cheap".into(),
            avg_cost: 0.001,
            avg_quality: 0.5,
            avg_latency_ms: 500.0,
        };
        let quality = ModelProfile {
            model_id: "quality".into(),
            avg_cost: 0.05,
            avg_quality: 0.95,
            avg_latency_ms: 200.0,
        };
        // With zero cost weight, quality model should win
        let cheap_score = RoutingOptimizer::score_model(&cheap, 0.0, 0.1);
        let quality_score = RoutingOptimizer::score_model(&quality, 0.0, 0.1);
        assert!(quality_score > cheap_score);
    }

    #[test]
    fn optimize_route_respects_max_cost() {
        let rule = ModelRoutingRule {
            preferred_model: "any".into(),
            fallback_model: None,
            provider_type: None,
            provider_config: None,
            cost_weight: 0.5,
            max_cost_per_task: Some(0.01),
        };
        let candidates = vec![
            ModelProfile {
                model_id: "cheap".into(),
                avg_cost: 0.005,
                avg_quality: 0.7,
                avg_latency_ms: 300.0,
            },
            ModelProfile {
                model_id: "expensive".into(),
                avg_cost: 0.05,
                avg_quality: 0.95,
                avg_latency_ms: 100.0,
            },
        ];
        let result = RoutingOptimizer::optimize_route(&rule, &candidates, "easy");
        assert!(result.is_some());
        assert_eq!(result.unwrap().model_id, "cheap");
    }

    #[test]
    fn optimize_route_empty_candidates() {
        let rule = ModelRoutingRule {
            preferred_model: "any".into(),
            fallback_model: None,
            provider_type: None,
            provider_config: None,
            cost_weight: 0.0,
            max_cost_per_task: None,
        };
        assert!(RoutingOptimizer::optimize_route(&rule, &[], "easy").is_none());
    }
}
