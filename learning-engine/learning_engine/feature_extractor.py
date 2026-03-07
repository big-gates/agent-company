"""에피소드 + 메트릭 데이터를 ML-ready feature 벡터로 변환하는 모듈."""

from __future__ import annotations

import re
from datetime import datetime, timezone
from typing import Any

# -- Feature 이름 상수 --

# State features
F_DIRECTIVE_ID = "directive_id"
F_WORK_ID = "work_id"
F_AGENT_TYPE = "agent_type"
F_ORG_LEVEL = "org_level"
F_EXECUTION_MODE = "execution_mode"
F_FILE_COUNT = "file_count"
F_HAS_RAG_CONTEXT = "has_rag_context"
F_PRE_CONFIDENCE = "pre_confidence"
F_PAST_FAILURE_COUNT = "past_failure_count"
F_PAST_SUCCESS_RATE = "past_success_rate"

# Action features
F_MEMBER_COUNT = "member_count"
F_RETRY_COUNT = "retry_count"

# Reward signals
F_SUCCESS = "success"
F_FILE_ACCURACY = "file_accuracy"
F_REVIEW_SCORE = "review_score"
F_VERIFICATION_PASSED = "verification_passed"
F_CYCLE_TIME_SEC = "cycle_time_sec"
F_FAILURE_KIND = "failure_kind"

# Metadata
F_CREATED_AT = "created_at"
F_CHANGED_FILES = "changed_files"

# -- Agent type / org level 인코딩 --
AGENT_TYPE_MAP = {"claude": 0, "gemini": 1, "codex": 2}
ORG_LEVEL_MAP = {"chief": 0, "lead": 1, "member": 2}
EXEC_MODE_MAP = {"solo": 0, "standard": 1, "full": 2}


def _parse_failure_kind(outcome: dict | str) -> str | None:
    """EpisodeOutcome에서 failureKind를 추출한다."""
    if isinstance(outcome, str):
        if outcome == "Success":
            return None
        return "Unknown"

    if isinstance(outcome, dict):
        if "Failed" in outcome:
            reason = outcome["Failed"].get("reason", "") if isinstance(outcome["Failed"], dict) else str(outcome["Failed"])
            match = re.search(r"failureKind=(\S+)", reason)
            return match.group(1) if match else "Unknown"
    return None


def _infer_agent_type(assignee: str) -> str:
    """에이전트 이름에서 agent_type을 추론한다."""
    assignee_lower = assignee.lower()
    if "gemini" in assignee_lower:
        return "gemini"
    if "codex" in assignee_lower:
        return "codex"
    return "claude"


def _infer_org_level(assignee: str) -> str:
    """에이전트 이름에서 org_level을 추론한다."""
    assignee_lower = assignee.lower()
    if "chief" in assignee_lower:
        return "chief"
    if "lead" in assignee_lower:
        return "lead"
    return "member"


def _compute_past_stats(
    episodes: list[dict[str, Any]], current_idx: int
) -> tuple[int, float]:
    """현재 에피소드 이전의 실패 횟수와 성공률을 계산한다."""
    past = episodes[current_idx + 1:]  # episodes는 최신순
    if not past:
        return 0, 0.0

    failures = sum(1 for ep in past if not _is_success(ep))
    success_rate = 1.0 - (failures / len(past)) if past else 0.0
    return failures, success_rate


def _is_success(episode: dict[str, Any]) -> bool:
    """에피소드가 성공인지 판별한다."""
    outcome = episode.get("outcome")
    if outcome == "Success":
        return True
    if isinstance(outcome, dict) and "Success" in outcome:
        return True
    return False


def extract_features_from_episode(
    episode: dict[str, Any],
    metrics_by_work_id: dict[str, list[dict[str, Any]]],
    past_failure_count: int = 0,
    past_success_rate: float = 0.0,
) -> dict[str, Any]:
    """단일 에피소드에서 feature 딕셔너리를 추출한다."""
    work_id = episode.get("workId", episode.get("work_id", ""))
    assignee = episode.get("assignee", "")
    changed = episode.get("changedFiles", episode.get("changed_files", []))
    outcome = episode.get("outcome")

    # 메트릭에서 추가 정보 추출
    work_metrics = metrics_by_work_id.get(work_id, [])
    file_accuracy_metric = _find_metric(work_metrics, "work.file_accuracy")
    token_metric = _find_metric(work_metrics, "stage.input.tokens")

    # review score: 메트릭에서 찾거나 0
    review_score = 0.0
    review_metric = _find_metric(work_metrics, "review.completion_score")
    if review_metric:
        review_score = float(review_metric.get("completionPct", review_metric.get("score", 0)))
    review_quality = _find_metric(work_metrics, "review.quality_score")
    if review_quality:
        review_score = max(review_score, float(review_quality.get("score", 0)))

    # cycle time 추정: created_at 기반 (에피소드 간 시간차는 한계가 있으므로, 있으면 메트릭에서 가져옴)
    cycle_time = 0.0
    cycle_metric = _find_metric(work_metrics, "cycle.duration")
    if cycle_metric:
        cycle_time = float(cycle_metric.get("durationSec", 0))

    return {
        # Identifiers
        F_WORK_ID: work_id,
        F_DIRECTIVE_ID: episode.get("directiveId", episode.get("directive_id")),
        F_CREATED_AT: episode.get("createdAt", episode.get("created_at", "")),

        # State features
        F_AGENT_TYPE: _infer_agent_type(assignee),
        F_ORG_LEVEL: _infer_org_level(assignee),
        F_EXECUTION_MODE: episode.get("executionMode", episode.get("execution_mode", "standard")),
        F_FILE_COUNT: len(changed),
        F_HAS_RAG_CONTEXT: 1 if episode.get("preConfidence", episode.get("pre_confidence")) else 0,
        F_PRE_CONFIDENCE: episode.get("preConfidence", episode.get("pre_confidence", 0)) or 0,
        F_PAST_FAILURE_COUNT: past_failure_count,
        F_PAST_SUCCESS_RATE: round(past_success_rate, 4),

        # Action features (추정 - 에피소드에서 직접 가져올 수 있는 값)
        F_MEMBER_COUNT: _estimate_member_count(work_metrics),
        F_RETRY_COUNT: _estimate_retry_count(work_metrics),

        # Reward signals
        F_SUCCESS: 1 if _is_success(episode) else 0,
        F_FILE_ACCURACY: episode.get("fileAccuracy", episode.get("file_accuracy")) or 0.0,
        F_REVIEW_SCORE: review_score,
        F_VERIFICATION_PASSED: 1 if episode.get("verificationPassed", episode.get("verification_passed")) else 0,
        F_CYCLE_TIME_SEC: cycle_time,
        F_FAILURE_KIND: _parse_failure_kind(outcome),

        # Metadata
        F_CHANGED_FILES: changed,
    }


def extract_all_features(
    episodes: list[dict[str, Any]],
    metrics: list[dict[str, Any]],
) -> list[dict[str, Any]]:
    """모든 에피소드에서 feature를 추출한다.

    episodes는 최신순 정렬되어 있어야 한다.
    """
    # 메트릭을 workId별로 그룹핑
    metrics_by_work_id: dict[str, list[dict[str, Any]]] = {}
    for m in metrics:
        wid = m.get("workId")
        if wid:
            metrics_by_work_id.setdefault(wid, []).append(m)

    features_list: list[dict[str, Any]] = []
    for idx, episode in enumerate(episodes):
        past_failures, past_success = _compute_past_stats(episodes, idx)
        feat = extract_features_from_episode(
            episode,
            metrics_by_work_id,
            past_failure_count=past_failures,
            past_success_rate=past_success,
        )
        features_list.append(feat)

    return features_list


def features_to_numeric_vector(feat: dict[str, Any]) -> list[float]:
    """feature 딕셔너리를 수치 벡터로 변환한다 (RL/DL 입력용)."""
    return [
        float(AGENT_TYPE_MAP.get(feat.get(F_AGENT_TYPE, "claude"), 0)),
        float(ORG_LEVEL_MAP.get(feat.get(F_ORG_LEVEL, "member"), 2)),
        float(EXEC_MODE_MAP.get(feat.get(F_EXECUTION_MODE, "standard"), 1)),
        float(feat.get(F_FILE_COUNT, 0)),
        float(feat.get(F_HAS_RAG_CONTEXT, 0)),
        float(feat.get(F_PRE_CONFIDENCE, 0)) / 100.0,
        float(feat.get(F_PAST_FAILURE_COUNT, 0)) / 10.0,  # normalize
        float(feat.get(F_PAST_SUCCESS_RATE, 0)),
        float(feat.get(F_MEMBER_COUNT, 1)) / 3.0,
        float(feat.get(F_RETRY_COUNT, 0)) / 4.0,
        float(feat.get(F_SUCCESS, 0)),
        float(feat.get(F_FILE_ACCURACY, 0)),
    ]


def compute_reward(feat: dict[str, Any]) -> float:
    """feature로부터 RL 보상 신호를 계산한다."""
    r = 0.0
    r += 10.0 if feat.get(F_SUCCESS) else -5.0
    r += float(feat.get(F_FILE_ACCURACY, 0)) * 3.0
    r += float(feat.get(F_REVIEW_SCORE, 0)) / 100.0 * 2.0
    r += 1.0 if feat.get(F_VERIFICATION_PASSED) else 0.0
    # 시간 패널티 (10분 기준 정규화)
    cycle_time = float(feat.get(F_CYCLE_TIME_SEC, 0))
    if cycle_time > 0:
        r -= min(cycle_time / 600.0, 3.0)
    return round(r, 4)


# -- 헬퍼 --

def _find_metric(metrics: list[dict[str, Any]], event_type: str) -> dict[str, Any] | None:
    """특정 eventType의 첫 메트릭을 찾는다."""
    for m in metrics:
        if m.get("eventType") == event_type:
            return m
    return None


def _estimate_member_count(work_metrics: list[dict[str, Any]]) -> int:
    """메트릭에서 member 수를 추정한다."""
    agents = set()
    for m in work_metrics:
        agent = m.get("agent")
        if agent:
            agents.add(agent)
    return max(len(agents), 1)


def _estimate_retry_count(work_metrics: list[dict[str, Any]]) -> int:
    """메트릭에서 재시도 횟수를 추정한다."""
    # context.degraded 이벤트 수를 재시도 프록시로 사용
    return sum(1 for m in work_metrics if m.get("eventType") == "context.degraded")
