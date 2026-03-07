"""RL 모델 추론 모듈 — Rust 서버에서 subprocess로 호출한다.

Usage (CLI):
    python -m learning_engine.rl.inference --workdir /path --model-dir /path/models

    입력: JSON stdin 또는 --state-json '{"file_count": 5, ...}'
    출력: JSON stdout {"agent_type": "claude", "member_count": 2, ...}
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

from .orchestrator_env import OBS_DIM, _feature_to_obs, decode_action


def predict_with_sb3(
    model_path: str | Path,
    state: dict[str, Any],
) -> dict[str, Any]:
    """SB3 PPO 모델로 추론한다 (Python 환경 필요)."""
    try:
        from stable_baselines3 import PPO
    except ImportError:
        return _fallback_heuristic(state)

    model_file = Path(model_path)
    if not model_file.exists():
        # .zip 확장자 없이도 시도
        model_file = Path(f"{model_path}.zip")
    if not model_file.exists():
        return _fallback_heuristic(state)

    model = PPO.load(str(model_file))
    obs = _feature_to_obs(state)
    action, _ = model.predict(obs, deterministic=True)
    return decode_action(action)


def predict_with_onnx(
    onnx_path: str | Path,
    state: dict[str, Any],
) -> dict[str, Any]:
    """ONNX Runtime으로 추론한다 (경량, Rust 통합에 적합)."""
    try:
        import onnxruntime as ort
    except ImportError:
        return _fallback_heuristic(state)

    onnx_file = Path(onnx_path)
    if not onnx_file.exists():
        return _fallback_heuristic(state)

    session = ort.InferenceSession(str(onnx_file))
    obs = _feature_to_obs(state).reshape(1, OBS_DIM)
    outputs = session.run(None, {"observation": obs})
    logits = outputs[0][0]  # shape: (action_dims_total,)

    # MultiDiscrete 디코딩: logits를 3개씩 끊어서 argmax
    action = np.array([
        np.argmax(logits[0:3]),   # agent_type
        np.argmax(logits[3:6]),   # member_count
        np.argmax(logits[6:9]),   # timeout_tier
        np.argmax(logits[9:12]), # retry_strategy
    ])

    return decode_action(action)


def predict_auto(
    model_dir: str | Path,
    state: dict[str, Any],
) -> dict[str, Any]:
    """모델 디렉토리에서 ONNX → SB3 순으로 시도하며 추론한다."""
    model_dir = Path(model_dir)

    # 1. ONNX 시도 (가장 빠름)
    onnx_path = model_dir / "orchestrator_policy.onnx"
    if onnx_path.exists():
        try:
            return predict_with_onnx(onnx_path, state)
        except Exception:
            pass

    # 2. SB3 zip 시도
    sb3_path = model_dir / "ppo_orchestrator.zip"
    if sb3_path.exists():
        try:
            return predict_with_sb3(sb3_path, state)
        except Exception:
            pass

    # 3. 휴리스틱 폴백
    return _fallback_heuristic(state)


def _fallback_heuristic(state: dict[str, Any]) -> dict[str, Any]:
    """모델 없을 때 규칙 기반 폴백.

    현재 Rust 서버의 기본 동작을 모방한다:
    - agent_type: 기존 에이전트 유지
    - member_count: file_count 기반 (≥4: 2명, ≥8: 3명)
    - timeout: confidence 기반
    - retry: past_failure 기반
    """
    file_count = int(state.get("file_count", 0))
    confidence = int(state.get("pre_confidence", 50))
    past_failures = int(state.get("past_failure_count", 0))

    # agent_type: 기존 유지
    agent_type = state.get("agent_type", "claude")

    # member_count
    if file_count >= 8:
        member_count = 3
    elif file_count >= 4:
        member_count = 2
    else:
        member_count = 1

    # timeout
    if confidence < 40:
        timeout_sec = 1200
    elif confidence >= 70:
        timeout_sec = 300
    else:
        timeout_sec = 600

    # retry
    if past_failures >= 3:
        retry_attempts = 4
    elif past_failures >= 1:
        retry_attempts = 3
    else:
        retry_attempts = 2

    return {
        "agent_type": agent_type,
        "member_count": member_count,
        "timeout_sec": timeout_sec,
        "retry_attempts": retry_attempts,
        "source": "heuristic_fallback",
    }


def main():
    """CLI 진입점: Rust에서 subprocess로 호출한다.

    Usage:
        echo '{"file_count":5,"pre_confidence":60}' | python -m learning_engine.rl.inference --model-dir /path
    """
    import argparse

    parser = argparse.ArgumentParser(description="RL Orchestrator Inference")
    parser.add_argument("--model-dir", required=True, help="모델 디렉토리 경로")
    parser.add_argument("--state-json", default=None, help="State JSON 문자열 (없으면 stdin)")
    args = parser.parse_args()

    if args.state_json:
        state = json.loads(args.state_json)
    else:
        state = json.loads(sys.stdin.read())

    result = predict_auto(args.model_dir, state)
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    main()
