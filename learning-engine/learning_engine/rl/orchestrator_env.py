"""Gymnasium 환경: 에이전트 오케스트레이션 의사결정 학습.

RL Agent가 학습하는 의사결정:
  - agent_type: claude(0) / gemini(1) / codex(2)
  - member_count: 1 / 2 / 3
  - timeout_tier: short(5m) / medium(10m) / long(20m)
  - retry_strategy: conservative(2) / standard(3) / aggressive(4)
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np

try:
    import gymnasium as gym
    from gymnasium import spaces
except ImportError:
    raise ImportError(
        "gymnasium is required. Install with: uv pip install 'learning-engine[ml]'"
    )

from ..feature_extractor import (
    AGENT_TYPE_MAP,
    EXEC_MODE_MAP,
    ORG_LEVEL_MAP,
    F_AGENT_TYPE,
    F_CYCLE_TIME_SEC,
    F_EXECUTION_MODE,
    F_FILE_ACCURACY,
    F_FILE_COUNT,
    F_HAS_RAG_CONTEXT,
    F_MEMBER_COUNT,
    F_ORG_LEVEL,
    F_PAST_FAILURE_COUNT,
    F_PAST_SUCCESS_RATE,
    F_PRE_CONFIDENCE,
    F_RETRY_COUNT,
    F_REVIEW_SCORE,
    F_SUCCESS,
    F_VERIFICATION_PASSED,
)

# Action space 디코딩 맵
AGENT_TYPE_DECODE = {0: "claude", 1: "gemini", 2: "codex"}
MEMBER_COUNT_DECODE = {0: 1, 1: 2, 2: 3}
TIMEOUT_TIER_DECODE = {0: 300, 1: 600, 2: 1200}  # seconds
TIMEOUT_TIER_LABELS = {0: "short(5m)", 1: "medium(10m)", 2: "long(20m)"}
RETRY_STRATEGY_DECODE = {0: 2, 1: 3, 2: 4}
RETRY_STRATEGY_LABELS = {0: "conservative(2)", 1: "standard(3)", 2: "aggressive(4)"}

# Observation space dimension
OBS_DIM = 10


def _feature_to_obs(feat: dict[str, Any]) -> np.ndarray:
    """Feature dict → normalized observation vector (OBS_DIM,)."""
    return np.array(
        [
            float(AGENT_TYPE_MAP.get(feat.get(F_AGENT_TYPE, "claude"), 0)) / 2.0,
            float(ORG_LEVEL_MAP.get(feat.get(F_ORG_LEVEL, "member"), 2)) / 2.0,
            float(EXEC_MODE_MAP.get(feat.get(F_EXECUTION_MODE, "standard"), 1)) / 2.0,
            min(float(feat.get(F_FILE_COUNT, 0)) / 30.0, 1.0),
            float(feat.get(F_HAS_RAG_CONTEXT, 0)),
            float(feat.get(F_PRE_CONFIDENCE, 0)) / 100.0,
            min(float(feat.get(F_PAST_FAILURE_COUNT, 0)) / 10.0, 1.0),
            float(feat.get(F_PAST_SUCCESS_RATE, 0)),
            min(float(feat.get(F_MEMBER_COUNT, 1)) / 3.0, 1.0),
            min(float(feat.get(F_RETRY_COUNT, 0)) / 4.0, 1.0),
        ],
        dtype=np.float32,
    )


def _compute_reward(feat: dict[str, Any], action: np.ndarray) -> float:
    """결과 feature + 선택 action → reward 계산.

    보상 구성:
    - 성공: +10 / 실패: -5
    - file_accuracy: ×3
    - review_score: ×2/100
    - verification: +1
    - 시간 패널티: -t/600 (max -3)
    - 자원 효율성: member_count 적을수록 보너스
    """
    r = 0.0
    r += 10.0 if feat.get(F_SUCCESS) else -5.0
    r += float(feat.get(F_FILE_ACCURACY, 0)) * 3.0
    r += float(feat.get(F_REVIEW_SCORE, 0)) / 100.0 * 2.0
    r += 1.0 if feat.get(F_VERIFICATION_PASSED) else 0.0

    cycle_time = float(feat.get(F_CYCLE_TIME_SEC, 0))
    if cycle_time > 0:
        r -= min(cycle_time / 600.0, 3.0)

    # 자원 효율성 보너스: 적은 member로 성공하면 보상
    chosen_members = MEMBER_COUNT_DECODE.get(int(action[1]), 1)
    if feat.get(F_SUCCESS):
        r += (3 - chosen_members) * 0.5  # 1명 성공: +1.0, 2명: +0.5, 3명: 0

    return round(r, 4)


class OrchestratorEnv(gym.Env):
    """오프라인 에피소드 리플레이 기반 RL 환경.

    과거 에피소드 데이터를 순회하며 (state → action → reward) 시퀀스를 생성한다.
    학습 초기에는 실제 실행 없이 과거 데이터로 오프라인 학습한다.
    """

    metadata = {"render_modes": ["human"]}

    def __init__(
        self,
        features: list[dict[str, Any]],
        render_mode: str | None = None,
    ):
        super().__init__()

        self.features = features
        self.render_mode = render_mode
        self.current_idx = 0

        # Observation: 10-dim continuous [0, 1]
        self.observation_space = spaces.Box(
            low=0.0, high=1.0, shape=(OBS_DIM,), dtype=np.float32
        )

        # Action: MultiDiscrete [agent_type(3), member_count(3), timeout(3), retry(3)]
        self.action_space = spaces.MultiDiscrete([3, 3, 3, 3])

    def reset(self, *, seed: int | None = None, options: dict | None = None):
        super().reset(seed=seed)
        self.current_idx = 0
        if self.np_random is not None:
            self.current_idx = int(self.np_random.integers(0, max(len(self.features), 1)))
        obs = self._get_obs()
        return obs, {}

    def step(self, action: np.ndarray):
        feat = self.features[self.current_idx % len(self.features)]
        reward = _compute_reward(feat, action)

        # 다음 에피소드로 이동
        self.current_idx = (self.current_idx + 1) % len(self.features)
        done = self.current_idx == 0  # 한 바퀴 순환하면 에피소드 종료
        obs = self._get_obs()

        return obs, reward, done, False, {"feat": feat, "action_decoded": decode_action(action)}

    def _get_obs(self) -> np.ndarray:
        if not self.features:
            return np.zeros(OBS_DIM, dtype=np.float32)
        feat = self.features[self.current_idx % len(self.features)]
        return _feature_to_obs(feat)

    def render(self):
        if self.render_mode == "human" and self.features:
            feat = self.features[self.current_idx % len(self.features)]
            print(
                f"[Episode {self.current_idx}] "
                f"agent={feat.get(F_AGENT_TYPE)} "
                f"files={feat.get(F_FILE_COUNT)} "
                f"success={feat.get(F_SUCCESS)}"
            )


def decode_action(action: np.ndarray) -> dict[str, Any]:
    """Action 벡터를 사람이 읽을 수 있는 딕셔너리로 디코딩한다."""
    return {
        "agent_type": AGENT_TYPE_DECODE.get(int(action[0]), "claude"),
        "member_count": MEMBER_COUNT_DECODE.get(int(action[1]), 1),
        "timeout_sec": TIMEOUT_TIER_DECODE.get(int(action[2]), 600),
        "retry_attempts": RETRY_STRATEGY_DECODE.get(int(action[3]), 3),
    }


def encode_action(
    agent_type: str = "claude",
    member_count: int = 1,
    timeout_sec: int = 600,
    retry_attempts: int = 3,
) -> np.ndarray:
    """사람이 읽을 수 있는 파라미터 → action 벡터."""
    # agent_type
    agent_idx = {"claude": 0, "gemini": 1, "codex": 2}.get(agent_type, 0)
    # member_count → closest tier
    member_idx = min(max(member_count - 1, 0), 2)
    # timeout → closest tier
    timeout_map = {300: 0, 600: 1, 1200: 2}
    timeout_idx = timeout_map.get(
        timeout_sec,
        min(range(3), key=lambda i: abs(TIMEOUT_TIER_DECODE[i] - timeout_sec)),
    )
    # retry → closest tier
    retry_map = {2: 0, 3: 1, 4: 2}
    retry_idx = retry_map.get(retry_attempts, 1)

    return np.array([agent_idx, member_idx, timeout_idx, retry_idx], dtype=np.int64)
