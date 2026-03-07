"""CycleOutcomePredictor - 사이클 성공/실패 + 품질 + 실패 유형 예측 모델.

Multi-task 학습:
  - Head 1: P(success) — Binary classification
  - Head 2: quality_score — Regression (0~100)
  - Head 3: failure_kind — Multi-class classification (14 types)
  - Head 4: est_time — Regression (cycle time in seconds)
"""

from __future__ import annotations

from typing import Any

import numpy as np

try:
    import torch
    import torch.nn as nn
    import torch.nn.functional as F
except ImportError:
    raise ImportError("torch required. Install: uv pip install 'learning-engine[ml]'")

# 14 failure kinds + "none" (success)
FAILURE_KINDS = [
    "none",  # success
    "DirectiveFieldMissing",
    "PlanArtifactMissing",
    "LeadHandoffInvalid",
    "RagContextMissing",
    "BranchChanged",
    "ForbiddenTemplate",
    "ArtifactOnly",
    "ScopeViolation",
    "TargetFileCoverageLow",
    "VerificationCommandMissing",
    "VerificationCommandSpawnFailed",
    "VerificationCommandTimeout",
    "VerificationCommandFailed",
    "Unknown",
]
NUM_FAILURE_KINDS = len(FAILURE_KINDS)
FAILURE_KIND_TO_IDX = {k: i for i, k in enumerate(FAILURE_KINDS)}

# 입력 feature 차원 (확장된 20-dim)
INPUT_DIM = 20


class CycleOutcomePredictor(nn.Module):
    """Multi-task 사이클 결과 예측 모델.

    Input (20-dim):
      0: agent_type (0-2 normalized)
      1: org_level (0-2 normalized)
      2: execution_mode (0-2 normalized)
      3: file_count (normalized)
      4: has_rag_context (0/1)
      5: pre_confidence (0-1)
      6: past_failure_count (normalized)
      7: past_success_rate (0-1)
      8: member_count (normalized)
      9: retry_count (normalized)
     10: consecutive_failures (normalized)
     11: rolling_success_rate_7d (0-1)
     12: health_score (0-1)
     13: plan_quality_score (0-1)
     14: domain_backend (0/1)
     15: domain_frontend (0/1)
     16: domain_test (0/1)
     17: domain_infra (0/1)
     18: directive_complexity (0-1)
     19: agent_experience_score (normalized)
    """

    def __init__(self, input_dim: int = INPUT_DIM, hidden: int = 128):
        super().__init__()
        self.shared = nn.Sequential(
            nn.Linear(input_dim, hidden),
            nn.ReLU(),
            nn.Dropout(0.2),
            nn.Linear(hidden, hidden),
            nn.ReLU(),
            nn.Dropout(0.2),
        )
        # Head 1: P(success) — binary
        self.success_head = nn.Linear(hidden, 1)
        # Head 2: quality_score — regression [0, 100]
        self.quality_head = nn.Linear(hidden, 1)
        # Head 3: failure_kind — multi-class
        self.failure_head = nn.Linear(hidden, NUM_FAILURE_KINDS)
        # Head 4: estimated cycle time — regression
        self.time_head = nn.Linear(hidden, 1)

    def forward(self, x: torch.Tensor) -> dict[str, torch.Tensor]:
        h = self.shared(x)
        return {
            "p_success": torch.sigmoid(self.success_head(h)),
            "quality_score": self.quality_head(h),
            "failure_logits": self.failure_head(h),
            "est_time": F.relu(self.time_head(h)),
        }


def feature_to_extended_vector(feat: dict[str, Any]) -> list[float]:
    """Feature dict → 확장된 20-dim 수치 벡터."""
    from ..feature_extractor import AGENT_TYPE_MAP, EXEC_MODE_MAP, ORG_LEVEL_MAP

    return [
        # 기본 features (0-9)
        float(AGENT_TYPE_MAP.get(feat.get("agent_type", "claude"), 0)) / 2.0,
        float(ORG_LEVEL_MAP.get(feat.get("org_level", "member"), 2)) / 2.0,
        float(EXEC_MODE_MAP.get(feat.get("execution_mode", "standard"), 1)) / 2.0,
        min(float(feat.get("file_count", 0)) / 30.0, 1.0),
        float(feat.get("has_rag_context", 0)),
        float(feat.get("pre_confidence", 0)) / 100.0,
        min(float(feat.get("past_failure_count", 0)) / 10.0, 1.0),
        float(feat.get("past_success_rate", 0)),
        min(float(feat.get("member_count", 1)) / 3.0, 1.0),
        min(float(feat.get("retry_count", 0)) / 4.0, 1.0),
        # 확장 features (10-19)
        min(float(feat.get("consecutive_failures", 0)) / 5.0, 1.0),
        float(feat.get("rolling_success_rate_7d", feat.get("past_success_rate", 0.5))),
        float(feat.get("health_score", 50)) / 100.0,
        float(feat.get("plan_quality_score", 50)) / 100.0,
        float(feat.get("domain_backend", 0)),
        float(feat.get("domain_frontend", 0)),
        float(feat.get("domain_test", 0)),
        float(feat.get("domain_infra", 0)),
        min(float(feat.get("directive_complexity", 1)) / 4.0, 1.0),
        (float(feat.get("agent_experience_score", 0)) + 15.0) / 30.0,  # [-15,15] → [0,1]
    ]


def feature_to_labels(feat: dict[str, Any]) -> dict[str, Any]:
    """Feature dict → 학습 레이블."""
    success = int(feat.get("success", 0))
    failure_kind = feat.get("failure_kind") or "none"
    if success:
        failure_kind = "none"
    failure_idx = FAILURE_KIND_TO_IDX.get(failure_kind, FAILURE_KIND_TO_IDX["Unknown"])

    return {
        "success": float(success),
        "quality_score": float(feat.get("review_score", 0)),
        "failure_kind_idx": failure_idx,
        "cycle_time_sec": float(feat.get("cycle_time_sec", 0)),
    }
