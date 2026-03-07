"""Feature 데이터를 Parquet 파일로 저장하는 모듈."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pyarrow as pa
import pyarrow.parquet as pq

from .feature_extractor import (
    F_AGENT_TYPE,
    F_CHANGED_FILES,
    F_CREATED_AT,
    F_CYCLE_TIME_SEC,
    F_DIRECTIVE_ID,
    F_EXECUTION_MODE,
    F_FAILURE_KIND,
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
    F_WORK_ID,
    compute_reward,
)

# output 디렉토리
DEFAULT_OUTPUT_DIR = "learning-data"


def _ensure_dir(path: Path) -> Path:
    path.mkdir(parents=True, exist_ok=True)
    return path


def write_features_parquet(
    features: list[dict[str, Any]],
    output_dir: str | Path = DEFAULT_OUTPUT_DIR,
) -> Path:
    """Feature 리스트를 features.parquet로 저장한다."""
    out = _ensure_dir(Path(output_dir))
    path = out / "features.parquet"

    if not features:
        # 빈 스키마로 빈 파일 생성
        schema = _features_schema()
        table = pa.table({f.name: [] for f in schema}, schema=schema)
        pq.write_table(table, str(path))
        return path

    columns: dict[str, list] = {
        F_WORK_ID: [],
        F_DIRECTIVE_ID: [],
        F_CREATED_AT: [],
        F_AGENT_TYPE: [],
        F_ORG_LEVEL: [],
        F_EXECUTION_MODE: [],
        F_FILE_COUNT: [],
        F_HAS_RAG_CONTEXT: [],
        F_PRE_CONFIDENCE: [],
        F_PAST_FAILURE_COUNT: [],
        F_PAST_SUCCESS_RATE: [],
        F_MEMBER_COUNT: [],
        F_RETRY_COUNT: [],
        F_SUCCESS: [],
        F_FILE_ACCURACY: [],
        F_REVIEW_SCORE: [],
        F_VERIFICATION_PASSED: [],
        F_CYCLE_TIME_SEC: [],
        F_FAILURE_KIND: [],
        "changed_files_json": [],
    }

    for feat in features:
        columns[F_WORK_ID].append(feat.get(F_WORK_ID, ""))
        columns[F_DIRECTIVE_ID].append(feat.get(F_DIRECTIVE_ID))
        columns[F_CREATED_AT].append(feat.get(F_CREATED_AT, ""))
        columns[F_AGENT_TYPE].append(feat.get(F_AGENT_TYPE, "claude"))
        columns[F_ORG_LEVEL].append(feat.get(F_ORG_LEVEL, "member"))
        columns[F_EXECUTION_MODE].append(feat.get(F_EXECUTION_MODE, "standard"))
        columns[F_FILE_COUNT].append(int(feat.get(F_FILE_COUNT, 0)))
        columns[F_HAS_RAG_CONTEXT].append(int(feat.get(F_HAS_RAG_CONTEXT, 0)))
        columns[F_PRE_CONFIDENCE].append(int(feat.get(F_PRE_CONFIDENCE, 0)))
        columns[F_PAST_FAILURE_COUNT].append(int(feat.get(F_PAST_FAILURE_COUNT, 0)))
        columns[F_PAST_SUCCESS_RATE].append(float(feat.get(F_PAST_SUCCESS_RATE, 0.0)))
        columns[F_MEMBER_COUNT].append(int(feat.get(F_MEMBER_COUNT, 1)))
        columns[F_RETRY_COUNT].append(int(feat.get(F_RETRY_COUNT, 0)))
        columns[F_SUCCESS].append(int(feat.get(F_SUCCESS, 0)))
        columns[F_FILE_ACCURACY].append(float(feat.get(F_FILE_ACCURACY, 0.0)))
        columns[F_REVIEW_SCORE].append(float(feat.get(F_REVIEW_SCORE, 0.0)))
        columns[F_VERIFICATION_PASSED].append(int(feat.get(F_VERIFICATION_PASSED, 0)))
        columns[F_CYCLE_TIME_SEC].append(float(feat.get(F_CYCLE_TIME_SEC, 0.0)))
        columns[F_FAILURE_KIND].append(feat.get(F_FAILURE_KIND))
        columns["changed_files_json"].append(json.dumps(feat.get(F_CHANGED_FILES, [])))

    table = pa.table(columns, schema=_features_schema())
    pq.write_table(table, str(path), compression="snappy")
    return path


def write_rewards_parquet(
    features: list[dict[str, Any]],
    output_dir: str | Path = DEFAULT_OUTPUT_DIR,
) -> Path:
    """Feature 리스트에서 보상 신호를 계산하여 rewards.parquet로 저장한다."""
    out = _ensure_dir(Path(output_dir))
    path = out / "rewards.parquet"

    work_ids: list[str] = []
    rewards: list[float] = []
    successes: list[int] = []
    accuracies: list[float] = []
    review_scores: list[float] = []
    cycle_times: list[float] = []

    for feat in features:
        work_ids.append(feat.get(F_WORK_ID, ""))
        rewards.append(compute_reward(feat))
        successes.append(int(feat.get(F_SUCCESS, 0)))
        accuracies.append(float(feat.get(F_FILE_ACCURACY, 0.0)))
        review_scores.append(float(feat.get(F_REVIEW_SCORE, 0.0)))
        cycle_times.append(float(feat.get(F_CYCLE_TIME_SEC, 0.0)))

    table = pa.table({
        F_WORK_ID: work_ids,
        "reward": rewards,
        F_SUCCESS: successes,
        F_FILE_ACCURACY: accuracies,
        F_REVIEW_SCORE: review_scores,
        F_CYCLE_TIME_SEC: cycle_times,
    })
    pq.write_table(table, str(path), compression="snappy")
    return path


def write_summary(
    features: list[dict[str, Any]],
    output_dir: str | Path = DEFAULT_OUTPUT_DIR,
) -> Path:
    """데이터셋 통계 요약을 summary.json으로 저장한다."""
    out = _ensure_dir(Path(output_dir))
    path = out / "summary.json"

    total = len(features)
    if total == 0:
        summary = {"total_episodes": 0, "status": "no_data"}
        path.write_text(json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8")
        return path

    successes = sum(1 for f in features if f.get(F_SUCCESS))
    avg_accuracy = sum(float(f.get(F_FILE_ACCURACY, 0)) for f in features) / total
    avg_reward = sum(compute_reward(f) for f in features) / total

    # Agent type 분포
    agent_dist: dict[str, int] = {}
    for f in features:
        at = f.get(F_AGENT_TYPE, "unknown")
        agent_dist[at] = agent_dist.get(at, 0) + 1

    # Failure kind 분포
    failure_dist: dict[str, int] = {}
    for f in features:
        fk = f.get(F_FAILURE_KIND)
        if fk:
            failure_dist[fk] = failure_dist.get(fk, 0) + 1

    # Confidence 분포
    confs = [int(f.get(F_PRE_CONFIDENCE, 0)) for f in features if f.get(F_PRE_CONFIDENCE)]
    avg_confidence = sum(confs) / len(confs) if confs else 0.0

    summary = {
        "total_episodes": total,
        "success_count": successes,
        "failure_count": total - successes,
        "success_rate": round(successes / total, 4),
        "avg_file_accuracy": round(avg_accuracy, 4),
        "avg_reward": round(avg_reward, 4),
        "avg_pre_confidence": round(avg_confidence, 1),
        "agent_type_distribution": agent_dist,
        "failure_kind_distribution": failure_dist,
        "feature_columns": [
            F_AGENT_TYPE, F_ORG_LEVEL, F_EXECUTION_MODE, F_FILE_COUNT,
            F_HAS_RAG_CONTEXT, F_PRE_CONFIDENCE, F_PAST_FAILURE_COUNT,
            F_PAST_SUCCESS_RATE, F_MEMBER_COUNT, F_RETRY_COUNT,
        ],
        "reward_components": ["success(+10/-5)", "file_accuracy(*3)", "review_score(*2/100)", "verification(+1)", "time_penalty(-t/600)"],
    }

    path.write_text(json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8")
    return path


def _features_schema() -> pa.Schema:
    return pa.schema([
        pa.field(F_WORK_ID, pa.string()),
        pa.field(F_DIRECTIVE_ID, pa.string()),
        pa.field(F_CREATED_AT, pa.string()),
        pa.field(F_AGENT_TYPE, pa.string()),
        pa.field(F_ORG_LEVEL, pa.string()),
        pa.field(F_EXECUTION_MODE, pa.string()),
        pa.field(F_FILE_COUNT, pa.int32()),
        pa.field(F_HAS_RAG_CONTEXT, pa.int8()),
        pa.field(F_PRE_CONFIDENCE, pa.int32()),
        pa.field(F_PAST_FAILURE_COUNT, pa.int32()),
        pa.field(F_PAST_SUCCESS_RATE, pa.float64()),
        pa.field(F_MEMBER_COUNT, pa.int32()),
        pa.field(F_RETRY_COUNT, pa.int32()),
        pa.field(F_SUCCESS, pa.int8()),
        pa.field(F_FILE_ACCURACY, pa.float64()),
        pa.field(F_REVIEW_SCORE, pa.float64()),
        pa.field(F_VERIFICATION_PASSED, pa.int8()),
        pa.field(F_CYCLE_TIME_SEC, pa.float64()),
        pa.field(F_FAILURE_KIND, pa.string()),
        pa.field("changed_files_json", pa.string()),
    ])
