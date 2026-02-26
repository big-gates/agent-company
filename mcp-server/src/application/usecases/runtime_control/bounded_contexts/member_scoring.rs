use crate::application::dto::runtime::RuntimeMemberScorePolicyItem;

#[derive(Debug, Clone)]
pub(super) struct MemberScorePolicy(pub RuntimeMemberScorePolicyItem);

impl MemberScorePolicy {
    pub(super) fn from_item(item: RuntimeMemberScorePolicyItem) -> Self {
        Self(item)
    }

    pub(super) fn into_item(self) -> RuntimeMemberScorePolicyItem {
        self.0
    }

    pub(super) fn sanitize(mut self) -> Self {
        self.0.base_implementation_profile_bonus = self.0.base_implementation_profile_bonus.max(0);
        self.0.backend_match_bonus = self.0.backend_match_bonus.max(0);
        self.0.backend_fallback_bonus = self.0.backend_fallback_bonus.max(0);
        self.0.rag_match_bonus = self.0.rag_match_bonus.max(0);
        self.0.rag_fallback_bonus = self.0.rag_fallback_bonus.max(0);
        self.0.frontend_match_bonus = self.0.frontend_match_bonus.max(0);
        self.0.frontend_fallback_bonus = self.0.frontend_fallback_bonus.max(0);
        self.0.quality_match_bonus = self.0.quality_match_bonus.max(0);
        self.0.quality_fallback_bonus = self.0.quality_fallback_bonus.max(0);
        self.0.high_risk_bonus = self.0.high_risk_bonus.max(0);
        self
    }

    pub(super) fn distance(&self, right: &Self) -> i32 {
        (self.0.base_implementation_profile_bonus - right.0.base_implementation_profile_bonus).abs()
            + (self.0.backend_match_bonus - right.0.backend_match_bonus).abs()
            + (self.0.backend_fallback_bonus - right.0.backend_fallback_bonus).abs()
            + (self.0.rag_match_bonus - right.0.rag_match_bonus).abs()
            + (self.0.rag_fallback_bonus - right.0.rag_fallback_bonus).abs()
            + (self.0.frontend_match_bonus - right.0.frontend_match_bonus).abs()
            + (self.0.frontend_fallback_bonus - right.0.frontend_fallback_bonus).abs()
            + (self.0.quality_match_bonus - right.0.quality_match_bonus).abs()
            + (self.0.quality_fallback_bonus - right.0.quality_fallback_bonus).abs()
            + (self.0.high_risk_bonus - right.0.high_risk_bonus).abs()
    }
}

pub(in crate::application::usecases::runtime_control) fn sanitize_policy_item(
    policy: RuntimeMemberScorePolicyItem,
) -> RuntimeMemberScorePolicyItem {
    MemberScorePolicy::from_item(policy).sanitize().into_item()
}

pub(in crate::application::usecases::runtime_control) fn policy_distance(
    left: &RuntimeMemberScorePolicyItem,
    right: &RuntimeMemberScorePolicyItem,
) -> i32 {
    MemberScorePolicy(left.clone()).distance(&MemberScorePolicy(right.clone()))
}

#[cfg(test)]
mod tests {
    use super::{policy_distance, sanitize_policy_item};
    use crate::application::dto::runtime::RuntimeMemberScorePolicyItem;

    #[test]
    fn sanitize_policy_item_clamps_negative_values() {
        let sanitized = sanitize_policy_item(RuntimeMemberScorePolicyItem {
            base_implementation_profile_bonus: -1,
            backend_match_bonus: -2,
            backend_fallback_bonus: -3,
            rag_match_bonus: -4,
            rag_fallback_bonus: -5,
            frontend_match_bonus: -6,
            frontend_fallback_bonus: -7,
            quality_match_bonus: -8,
            quality_fallback_bonus: -9,
            high_risk_bonus: -10,
        });
        assert_eq!(sanitized.base_implementation_profile_bonus, 0);
        assert_eq!(sanitized.backend_match_bonus, 0);
        assert_eq!(sanitized.backend_fallback_bonus, 0);
        assert_eq!(sanitized.rag_match_bonus, 0);
        assert_eq!(sanitized.rag_fallback_bonus, 0);
        assert_eq!(sanitized.frontend_match_bonus, 0);
        assert_eq!(sanitized.frontend_fallback_bonus, 0);
        assert_eq!(sanitized.quality_match_bonus, 0);
        assert_eq!(sanitized.quality_fallback_bonus, 0);
        assert_eq!(sanitized.high_risk_bonus, 0);
    }

    #[test]
    fn policy_distance_sums_each_weight_gap() {
        let left = RuntimeMemberScorePolicyItem {
            base_implementation_profile_bonus: 2,
            backend_match_bonus: 6,
            backend_fallback_bonus: 1,
            rag_match_bonus: 6,
            rag_fallback_bonus: 1,
            frontend_match_bonus: 4,
            frontend_fallback_bonus: 1,
            quality_match_bonus: 4,
            quality_fallback_bonus: 1,
            high_risk_bonus: 2,
        };
        let right = RuntimeMemberScorePolicyItem {
            base_implementation_profile_bonus: 3,
            backend_match_bonus: 4,
            backend_fallback_bonus: 2,
            rag_match_bonus: 5,
            rag_fallback_bonus: 2,
            frontend_match_bonus: 5,
            frontend_fallback_bonus: 2,
            quality_match_bonus: 5,
            quality_fallback_bonus: 2,
            high_risk_bonus: 3,
        };
        assert_eq!(policy_distance(&left, &right), 11);
    }
}
