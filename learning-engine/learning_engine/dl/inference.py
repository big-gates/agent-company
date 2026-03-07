"""CycleOutcomePredictor 추론 모듈.

Rust 서버에서 subprocess로 호출한다.
출력: {"p_success": 0.85, "quality_score": 72.3, "failure_kind": "none", "est_time_sec": 180.0, "risk_level": "low"}
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

from .model import (
    INPUT_DIM,
    FAILURE_KINDS,
    NUM_FAILURE_KINDS,
    CycleOutcomePredictor,
    feature_to_extended_vector,
)


def predict_with_pytorch(
    model_path: str | Path,
    state: dict[str, Any],
) -> dict[str, Any]:
    """PyTorch 모델로 추론한다."""
    import torch

    model_file = Path(model_path)
    if not model_file.exists():
        return _fallback_prediction(state)

    model = CycleOutcomePredictor(input_dim=INPUT_DIM)
    model.load_state_dict(torch.load(str(model_file), weights_only=True))
    model.eval()

    vec = feature_to_extended_vector(state)
    x = torch.tensor([vec], dtype=torch.float32)

    with torch.no_grad():
        outputs = model(x)

    return _decode_outputs(
        p_success=outputs["p_success"].item(),
        quality_score=outputs["quality_score"].item(),
        failure_logits=outputs["failure_logits"][0].numpy(),
        est_time=outputs["est_time"].item(),
    )


def predict_with_onnx(
    onnx_path: str | Path,
    state: dict[str, Any],
) -> dict[str, Any]:
    """ONNX Runtime으로 추론한다."""
    try:
        import onnxruntime as ort
    except ImportError:
        return _fallback_prediction(state)

    onnx_file = Path(onnx_path)
    if not onnx_file.exists():
        return _fallback_prediction(state)

    session = ort.InferenceSession(str(onnx_file))
    vec = np.array([feature_to_extended_vector(state)], dtype=np.float32)
    outputs = session.run(None, {"features": vec})

    return _decode_outputs(
        p_success=float(outputs[0][0][0]),
        quality_score=float(outputs[1][0][0]),
        failure_logits=outputs[2][0],
        est_time=float(outputs[3][0][0]),
    )


def predict_auto(
    model_dir: str | Path,
    state: dict[str, Any],
) -> dict[str, Any]:
    """ONNX → PyTorch → 폴백 순으로 추론한다."""
    model_dir = Path(model_dir)

    # 1. ONNX
    onnx_path = model_dir / "quality_predictor.onnx"
    if onnx_path.exists():
        try:
            return predict_with_onnx(onnx_path, state)
        except Exception:
            pass

    # 2. PyTorch
    pt_path = model_dir / "quality_predictor.pt"
    if pt_path.exists():
        try:
            return predict_with_pytorch(pt_path, state)
        except Exception:
            pass

    # 3. Fallback
    return _fallback_prediction(state)


def _decode_outputs(
    p_success: float,
    quality_score: float,
    failure_logits: np.ndarray,
    est_time: float,
) -> dict[str, Any]:
    """모델 출력을 해석 가능한 결과로 디코딩한다."""
    p_success = max(0.0, min(1.0, p_success))
    quality_score = max(0.0, min(100.0, quality_score))
    est_time = max(0.0, est_time)

    # failure kind: softmax → argmax
    failure_probs = _softmax(failure_logits)
    failure_idx = int(np.argmax(failure_probs))
    predicted_failure = FAILURE_KINDS[failure_idx]
    failure_confidence = float(failure_probs[failure_idx])

    # risk level 판정
    if p_success >= 0.7:
        risk_level = "low"
    elif p_success >= 0.4:
        risk_level = "medium"
    else:
        risk_level = "high"

    # 추천 (risk에 따른)
    recommendation = _generate_recommendation(p_success, risk_level, predicted_failure)

    return {
        "p_success": round(p_success, 4),
        "quality_score": round(quality_score, 1),
        "failure_kind": predicted_failure,
        "failure_confidence": round(failure_confidence, 4),
        "est_time_sec": round(est_time, 1),
        "risk_level": risk_level,
        "recommendation": recommendation,
    }


def _softmax(x: np.ndarray) -> np.ndarray:
    e = np.exp(x - np.max(x))
    return e / e.sum()


def _generate_recommendation(
    p_success: float, risk_level: str, failure_kind: str
) -> str:
    """예측 결과 기반 권장 사항을 생성한다."""
    if risk_level == "low":
        return "정상 실행 권장"
    elif risk_level == "medium":
        hints = {
            "PlanArtifactMissing": "PLAN 재시도 허용 (max_attempts +1)",
            "TargetFileCoverageLow": "target_files 범위 재확인 권장",
            "ArtifactOnly": "소스 코드 변경 필수 경고 주입 권장",
            "CliNonZeroExit": "빌드/테스트 사전 검증 권장",
            "RagContextMissing": "RAG 재인덱싱 후 재시도 권장",
        }
        hint = hints.get(failure_kind, "주의하여 실행")
        return f"주의 필요: {hint}"
    else:
        return "Directive 분할 또는 단계별 실행 권장 (실패 확률 높음)"


def _fallback_prediction(state: dict[str, Any]) -> dict[str, Any]:
    """모델 없을 때 규칙 기반 예측."""
    confidence = float(state.get("pre_confidence", 50))
    past_failures = int(state.get("past_failure_count", 0))
    past_success = float(state.get("past_success_rate", 0.5))
    file_count = int(state.get("file_count", 0))

    # 간단한 휴리스틱
    p_success = 0.5
    p_success += (confidence - 50) / 200.0  # [-0.25, +0.25]
    p_success += past_success * 0.2          # [0, +0.2]
    p_success -= past_failures * 0.05        # [0, -0.5]
    p_success -= max(0, file_count - 5) * 0.02  # 파일 많으면 감점
    p_success = max(0.05, min(0.95, p_success))

    if p_success >= 0.7:
        risk_level = "low"
    elif p_success >= 0.4:
        risk_level = "medium"
    else:
        risk_level = "high"

    return {
        "p_success": round(p_success, 4),
        "quality_score": round(p_success * 100, 1),
        "failure_kind": "none" if p_success >= 0.5 else "Unknown",
        "failure_confidence": 0.0,
        "est_time_sec": 300.0,
        "risk_level": risk_level,
        "recommendation": _generate_recommendation(p_success, risk_level, "Unknown"),
        "source": "heuristic_fallback",
    }


def main():
    """CLI 진입점."""
    import argparse

    parser = argparse.ArgumentParser(description="Quality Predictor Inference")
    parser.add_argument("--model-dir", required=True)
    parser.add_argument("--state-json", default=None)
    args = parser.parse_args()

    if args.state_json:
        state = json.loads(args.state_json)
    else:
        state = json.loads(sys.stdin.read())

    result = predict_auto(args.model_dir, state)
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    main()
