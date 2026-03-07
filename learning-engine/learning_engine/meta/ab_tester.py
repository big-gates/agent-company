"""A/B Tester — Self-Directive 적용 전후 성과를 비교한다.

프로세스:
1. Directive 적용 전 baseline 에피소드 수집 (최근 N건)
2. Directive 실행 후 treatment 에피소드 수집 (N건)
3. 성공률, 품질, 시간 비교
4. 판정: merge(성공률 70%+) 또는 rollback
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field, asdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


@dataclass
class ABTestResult:
    """A/B 테스트 결과."""
    test_id: str = ""
    directive_id: str = ""
    status: str = "running"         # running | completed | insufficient_data
    baseline_episodes: int = 0
    treatment_episodes: int = 0
    baseline_success_rate: float = 0.0
    treatment_success_rate: float = 0.0
    baseline_avg_quality: float = 0.0
    treatment_avg_quality: float = 0.0
    baseline_avg_time: float = 0.0
    treatment_avg_time: float = 0.0
    improvement: float = 0.0       # 성공률 개선 폭
    verdict: str = ""              # merge | rollback | inconclusive
    reason: str = ""
    created_at: str = field(default_factory=lambda: datetime.now(timezone.utc).isoformat())

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


MIN_EPISODES_PER_ARM = 5  # 최소 비교 에피소드 수
SUCCESS_THRESHOLD = 0.7    # merge 결정 기준 성공률


def create_ab_test(
    directive_id: str,
    baseline_episodes: list[dict[str, Any]],
    meta_dir: Path,
) -> ABTestResult:
    """A/B 테스트를 생성하고 baseline을 기록한다."""
    test_id = f"ab-{directive_id[:12]}"

    baseline_stats = _compute_arm_stats(baseline_episodes)

    result = ABTestResult(
        test_id=test_id,
        directive_id=directive_id,
        status="running",
        baseline_episodes=len(baseline_episodes),
        baseline_success_rate=baseline_stats["success_rate"],
        baseline_avg_quality=baseline_stats["avg_quality"],
        baseline_avg_time=baseline_stats["avg_time"],
    )

    _save_test(result, meta_dir)
    return result


def evaluate_ab_test(
    test_id: str,
    treatment_episodes: list[dict[str, Any]],
    meta_dir: Path,
) -> ABTestResult:
    """Treatment 에피소드로 A/B 테스트를 평가한다."""
    result = _load_test(test_id, meta_dir)
    if result is None:
        return ABTestResult(
            test_id=test_id,
            status="insufficient_data",
            reason="테스트를 찾을 수 없습니다",
        )

    if len(treatment_episodes) < MIN_EPISODES_PER_ARM:
        result.status = "insufficient_data"
        result.treatment_episodes = len(treatment_episodes)
        result.reason = f"최소 {MIN_EPISODES_PER_ARM}건 필요 (현재 {len(treatment_episodes)}건)"
        _save_test(result, meta_dir)
        return result

    treatment_stats = _compute_arm_stats(treatment_episodes)

    result.treatment_episodes = len(treatment_episodes)
    result.treatment_success_rate = treatment_stats["success_rate"]
    result.treatment_avg_quality = treatment_stats["avg_quality"]
    result.treatment_avg_time = treatment_stats["avg_time"]
    result.improvement = result.treatment_success_rate - result.baseline_success_rate
    result.status = "completed"

    # 판정
    if result.treatment_success_rate >= SUCCESS_THRESHOLD:
        if result.improvement >= -0.05:
            result.verdict = "merge"
            result.reason = f"Treatment 성공률 {result.treatment_success_rate:.0%} (≥ {SUCCESS_THRESHOLD:.0%}), 개선폭 {result.improvement:+.0%}p"
        else:
            result.verdict = "rollback"
            result.reason = f"성공률 기준 충족({result.treatment_success_rate:.0%})이나 baseline 대비 {abs(result.improvement):.0%}p 하락"
    else:
        if result.treatment_success_rate > result.baseline_success_rate + 0.1:
            result.verdict = "merge"
            result.reason = f"성공률 기준 미달이나 baseline 대비 {result.improvement:+.0%}p 개선으로 merge"
        else:
            result.verdict = "rollback"
            result.reason = f"Treatment 성공률 {result.treatment_success_rate:.0%} (기준 {SUCCESS_THRESHOLD:.0%} 미달)"

    _save_test(result, meta_dir)
    return result


def get_all_tests(meta_dir: Path) -> list[ABTestResult]:
    """모든 A/B 테스트 결과를 반환한다."""
    tests_path = meta_dir / "ab-tests.json"
    if not tests_path.is_file():
        return []

    try:
        data = json.loads(tests_path.read_text(encoding="utf-8"))
        return [ABTestResult(**{k: v for k, v in d.items() if k in ABTestResult.__dataclass_fields__}) for d in data]
    except (json.JSONDecodeError, OSError):
        return []


# ── helpers ──────────────────────────────────────────────────────────

def _compute_arm_stats(episodes: list[dict[str, Any]]) -> dict[str, float]:
    """에피소드 그룹의 통계를 계산한다."""
    if not episodes:
        return {"success_rate": 0.0, "avg_quality": 0.0, "avg_time": 0.0}

    successes = sum(1 for ep in episodes if _is_success(ep.get("outcome", {})))
    qualities = [float(ep.get("review_score", 0) or 0) for ep in episodes]
    times = [float(ep.get("cycle_time_sec", 0) or 0) for ep in episodes]

    return {
        "success_rate": round(successes / len(episodes), 3),
        "avg_quality": round(sum(qualities) / len(qualities), 1) if qualities else 0.0,
        "avg_time": round(sum(times) / len(times), 1) if times else 0.0,
    }


def _is_success(outcome: Any) -> bool:
    if isinstance(outcome, str):
        return outcome == "Success"
    if isinstance(outcome, dict):
        return "Success" in outcome or outcome.get("type") == "Success"
    return False


def _save_test(result: ABTestResult, meta_dir: Path) -> None:
    """A/B 테스트를 저장/업데이트한다."""
    meta_dir.mkdir(parents=True, exist_ok=True)
    tests_path = meta_dir / "ab-tests.json"

    tests: list[dict[str, Any]] = []
    if tests_path.is_file():
        try:
            tests = json.loads(tests_path.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, OSError):
            pass

    # 기존 test_id 업데이트 또는 추가
    updated = False
    for i, t in enumerate(tests):
        if t.get("test_id") == result.test_id:
            tests[i] = result.to_dict()
            updated = True
            break

    if not updated:
        tests.append(result.to_dict())

    tests_path.write_text(json.dumps(tests, ensure_ascii=False, indent=2), encoding="utf-8")


def _load_test(test_id: str, meta_dir: Path) -> ABTestResult | None:
    tests_path = meta_dir / "ab-tests.json"
    if not tests_path.is_file():
        return None

    try:
        data = json.loads(tests_path.read_text(encoding="utf-8"))
        for d in data:
            if d.get("test_id") == test_id:
                return ABTestResult(**{k: v for k, v in d.items() if k in ABTestResult.__dataclass_fields__})
    except (json.JSONDecodeError, OSError):
        pass
    return None
