"""CycleOutcomePredictor 학습 + ONNX 내보내기."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np

try:
    import torch
    import torch.nn as nn
    import torch.optim as optim
    from torch.utils.data import DataLoader, TensorDataset
except ImportError:
    raise ImportError("torch required. Install: uv pip install 'learning-engine[ml]'")

from .model import (
    INPUT_DIM,
    NUM_FAILURE_KINDS,
    CycleOutcomePredictor,
    feature_to_extended_vector,
    feature_to_labels,
)


def _prepare_dataset(
    features: list[dict[str, Any]],
) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
    """Feature 리스트 → PyTorch 텐서들."""
    X = []
    y_success = []
    y_quality = []
    y_failure = []
    y_time = []

    for feat in features:
        vec = feature_to_extended_vector(feat)
        labels = feature_to_labels(feat)

        X.append(vec)
        y_success.append(labels["success"])
        y_quality.append(labels["quality_score"])
        y_failure.append(labels["failure_kind_idx"])
        y_time.append(labels["cycle_time_sec"])

    return (
        torch.tensor(X, dtype=torch.float32),
        torch.tensor(y_success, dtype=torch.float32).unsqueeze(1),
        torch.tensor(y_quality, dtype=torch.float32).unsqueeze(1),
        torch.tensor(y_failure, dtype=torch.long),
        torch.tensor(y_time, dtype=torch.float32).unsqueeze(1),
    )


def train_quality_predictor(
    features: list[dict[str, Any]],
    output_dir: str | Path,
    epochs: int = 100,
    learning_rate: float = 1e-3,
    batch_size: int = 16,
    verbose: bool = True,
) -> Path:
    """CycleOutcomePredictor를 학습하고 저장한다.

    Returns:
        모델 파일 경로 (.pt)
    """
    out = Path(output_dir)
    out.mkdir(parents=True, exist_ok=True)

    if len(features) < 3:
        raise ValueError(
            f"Not enough data for training ({len(features)}). Need at least 3."
        )

    X, y_success, y_quality, y_failure, y_time = _prepare_dataset(features)

    model = CycleOutcomePredictor(input_dim=INPUT_DIM)
    optimizer = optim.Adam(model.parameters(), lr=learning_rate)

    # Loss functions
    bce_loss = nn.BCELoss()
    mse_loss = nn.MSELoss()
    ce_loss = nn.CrossEntropyLoss()

    # 데이터 너무 적으면 batch_size 조정
    actual_batch = min(batch_size, len(features))
    dataset = TensorDataset(X, y_success, y_quality, y_failure, y_time)
    loader = DataLoader(dataset, batch_size=actual_batch, shuffle=True)

    model.train()
    best_loss = float("inf")
    patience_counter = 0

    for epoch in range(epochs):
        epoch_loss = 0.0
        for batch_x, batch_success, batch_quality, batch_failure, batch_time in loader:
            optimizer.zero_grad()
            outputs = model(batch_x)

            loss_success = bce_loss(outputs["p_success"], batch_success)
            loss_quality = mse_loss(outputs["quality_score"], batch_quality) / 10000.0
            loss_failure = ce_loss(outputs["failure_logits"], batch_failure)
            loss_time = mse_loss(outputs["est_time"], batch_time) / 1_000_000.0

            # Multi-task loss: weighted sum
            total_loss = loss_success * 2.0 + loss_quality + loss_failure * 1.5 + loss_time * 0.5
            total_loss.backward()
            optimizer.step()
            epoch_loss += total_loss.item()

        avg_loss = epoch_loss / len(loader)

        if verbose and (epoch + 1) % 20 == 0:
            print(f"  Epoch {epoch+1}/{epochs} - loss: {avg_loss:.4f}")

        # Early stopping
        if avg_loss < best_loss - 0.001:
            best_loss = avg_loss
            patience_counter = 0
        else:
            patience_counter += 1
            if patience_counter >= 20:
                if verbose:
                    print(f"  Early stopping at epoch {epoch+1}")
                break

    # 모델 저장
    model_path = out / "quality_predictor.pt"
    torch.save(model.state_dict(), str(model_path))

    # 메타데이터 저장
    meta = {
        "model": "CycleOutcomePredictor",
        "input_dim": INPUT_DIM,
        "hidden_dim": 128,
        "epochs_trained": epoch + 1,
        "best_loss": round(best_loss, 6),
        "training_samples": len(features),
        "heads": ["p_success", "quality_score", "failure_kind", "est_time"],
        "failure_kinds": NUM_FAILURE_KINDS,
    }
    (out / "quality_predictor_meta.json").write_text(
        json.dumps(meta, indent=2, ensure_ascii=False), encoding="utf-8"
    )

    return model_path


def export_quality_onnx(
    model_pt_path: str | Path,
    output_dir: str | Path,
) -> Path:
    """학습된 CycleOutcomePredictor를 ONNX로 내보낸다."""
    out = Path(output_dir)
    out.mkdir(parents=True, exist_ok=True)

    model = CycleOutcomePredictor(input_dim=INPUT_DIM)
    model.load_state_dict(torch.load(str(model_pt_path), weights_only=True))
    model.eval()

    # ONNX-exportable wrapper (multi-output → concat)
    class QualityWrapper(nn.Module):
        def __init__(self, predictor: CycleOutcomePredictor):
            super().__init__()
            self.predictor = predictor

        def forward(self, x: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor, torch.Tensor]:
            out = self.predictor(x)
            return (
                out["p_success"],
                out["quality_score"],
                out["failure_logits"],
                out["est_time"],
            )

    wrapper = QualityWrapper(model)
    wrapper.eval()

    onnx_path = out / "quality_predictor.onnx"
    dummy_input = torch.zeros(1, INPUT_DIM, dtype=torch.float32)

    torch.onnx.export(
        wrapper,
        dummy_input,
        str(onnx_path),
        input_names=["features"],
        output_names=["p_success", "quality_score", "failure_logits", "est_time"],
        dynamic_axes={
            "features": {0: "batch"},
            "p_success": {0: "batch"},
            "quality_score": {0: "batch"},
            "failure_logits": {0: "batch"},
            "est_time": {0: "batch"},
        },
        opset_version=14,
    )

    return onnx_path
