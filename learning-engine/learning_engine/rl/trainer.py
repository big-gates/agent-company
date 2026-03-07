"""PPO 학습 및 ONNX 내보내기.

Usage:
    from learning_engine.rl.trainer import train_orchestrator
    model_path = train_orchestrator(features, output_dir, total_timesteps=10000)
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np


def train_orchestrator(
    features: list[dict[str, Any]],
    output_dir: str | Path,
    total_timesteps: int = 10_000,
    learning_rate: float = 3e-4,
    n_steps: int = 128,
    batch_size: int = 32,
    verbose: int = 1,
) -> Path:
    """PPO로 오케스트레이터 정책을 학습하고 모델을 저장한다.

    Returns:
        학습된 모델 zip 파일 경로
    """
    try:
        from stable_baselines3 import PPO
        from stable_baselines3.common.vec_env import DummyVecEnv
    except ImportError:
        raise ImportError(
            "stable-baselines3 required. Install: uv pip install 'learning-engine[ml]'"
        )

    from .orchestrator_env import OrchestratorEnv

    if len(features) < 5:
        raise ValueError(
            f"Not enough episodes for training ({len(features)}). "
            f"Need at least 5 episodes."
        )

    out = Path(output_dir)
    out.mkdir(parents=True, exist_ok=True)

    # 환경 생성
    env = DummyVecEnv([lambda: OrchestratorEnv(features)])

    # n_steps 조정: 데이터가 적으면 n_steps도 줄임
    actual_n_steps = min(n_steps, max(len(features) * 2, 16))
    actual_batch_size = min(batch_size, actual_n_steps)

    model = PPO(
        "MlpPolicy",
        env,
        verbose=verbose,
        learning_rate=learning_rate,
        n_steps=actual_n_steps,
        batch_size=actual_batch_size,
        n_epochs=10,
        gamma=0.99,
        gae_lambda=0.95,
        clip_range=0.2,
        ent_coef=0.01,
    )

    model.learn(total_timesteps=total_timesteps)

    # 모델 저장
    model_path = out / "ppo_orchestrator"
    model.save(str(model_path))

    # 학습 메타데이터 저장
    meta = {
        "algorithm": "PPO",
        "total_timesteps": total_timesteps,
        "learning_rate": learning_rate,
        "n_steps": actual_n_steps,
        "batch_size": actual_batch_size,
        "episodes_used": len(features),
        "obs_dim": 10,
        "action_space": "MultiDiscrete([3,3,3,3])",
        "action_meaning": {
            "0": "agent_type: claude(0)/gemini(1)/codex(2)",
            "1": "member_count: 1/2/3",
            "2": "timeout_sec: 300/600/1200",
            "3": "retry_attempts: 2/3/4",
        },
    }
    (out / "training_meta.json").write_text(
        json.dumps(meta, indent=2, ensure_ascii=False), encoding="utf-8"
    )

    env.close()
    return Path(f"{model_path}.zip")


def export_onnx(
    model_zip_path: str | Path,
    output_dir: str | Path,
) -> Path:
    """학습된 PPO 모델을 ONNX로 내보낸다.

    Returns:
        ONNX 파일 경로
    """
    try:
        import torch
        import torch.onnx
        from stable_baselines3 import PPO
    except ImportError:
        raise ImportError(
            "torch and stable-baselines3 required. Install: uv pip install 'learning-engine[ml]'"
        )

    out = Path(output_dir)
    out.mkdir(parents=True, exist_ok=True)

    model = PPO.load(str(model_zip_path))
    policy = model.policy

    # Actor network만 추출 (추론용)
    onnx_path = out / "orchestrator_policy.onnx"

    # Dummy input
    dummy_obs = torch.zeros(1, 10, dtype=torch.float32)

    # SB3 policy를 ONNX-exportable wrapper로 감싸기
    class PolicyWrapper(torch.nn.Module):
        def __init__(self, sb3_policy):
            super().__init__()
            self.features_extractor = sb3_policy.features_extractor
            self.mlp_extractor = sb3_policy.mlp_extractor
            self.action_net = sb3_policy.action_net

        def forward(self, obs: torch.Tensor) -> torch.Tensor:
            features = self.features_extractor(obs)
            latent_pi, _ = self.mlp_extractor(features)
            action_logits = self.action_net(latent_pi)
            return action_logits

    wrapper = PolicyWrapper(policy)
    wrapper.eval()

    torch.onnx.export(
        wrapper,
        dummy_obs,
        str(onnx_path),
        input_names=["observation"],
        output_names=["action_logits"],
        dynamic_axes={"observation": {0: "batch"}, "action_logits": {0: "batch"}},
        opset_version=14,
    )

    return onnx_path


def load_and_predict(
    model_zip_path: str | Path,
    observation: np.ndarray,
) -> dict[str, Any]:
    """학습된 모델로 단일 관측에 대한 action을 예측한다."""
    try:
        from stable_baselines3 import PPO
    except ImportError:
        raise ImportError("stable-baselines3 required")

    from .orchestrator_env import decode_action

    model = PPO.load(str(model_zip_path))
    action, _states = model.predict(observation, deterministic=True)
    return decode_action(action)
