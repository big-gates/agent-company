#!/usr/bin/env python3
"""Runtime A/B benchmark runner.

Usage example:
  python3 scripts/benchmark-runtime-ab.py \
    --dataset scripts/benchmark-tasks.sample.json \
    --baseline-cmd "./scripts/agent-company run-task --mode baseline --workdir {worktree} --instruction '{instruction}' --timeout {timeout_sec}" \
    --candidate-cmd "./scripts/agent-company run-task --mode candidate --workdir {worktree} --instruction '{instruction}' --timeout {timeout_sec}" \
    --runs-per-task 3
"""

from __future__ import annotations

import argparse
import json
import os
import random
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from dataclasses import dataclass, asdict
from pathlib import Path
from typing import Any


FAILURE_KIND_RE = re.compile(r"failureKind=([A-Za-z0-9_]+)")
USER_INTERVENTION_RE = re.compile(
    r"(confirmRepeat|manual approval|user approval|재지시|수동승인|user confirm)",
    re.IGNORECASE,
)


@dataclass
class TaskSpec:
    task_id: str
    category: str
    instruction: str
    timeout_sec: int


@dataclass
class RunResult:
    variant: str
    task_id: str
    category: str
    run_index: int
    success: bool
    duration_sec: float
    return_code: int
    blocked_reason: str
    changed_files: int
    product_changed_files: int
    product_code_change_ratio: float
    user_interventions: int


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Runtime benchmark A/B runner")
    parser.add_argument("--dataset", required=True, help="JSON dataset path")
    parser.add_argument("--baseline-cmd", required=True, help="Shell template for baseline")
    parser.add_argument("--candidate-cmd", required=True, help="Shell template for candidate")
    parser.add_argument("--runs-per-task", type=int, default=3)
    parser.add_argument("--timeout-sec", type=int, default=900)
    parser.add_argument("--repo-root", default=".")
    parser.add_argument("--output-dir", default="")
    parser.add_argument("--keep-worktrees", action="store_true")
    parser.add_argument(
        "--regression-gate",
        action="store_true",
        help="Evaluate candidate regression against baseline using KPI thresholds.",
    )
    parser.add_argument(
        "--fail-on-regression",
        action="store_true",
        help="Exit with code 2 if regression gate fails.",
    )
    parser.add_argument(
        "--gate-min-runs",
        type=int,
        default=0,
        help="Minimum runs required per variant (0=taskCount*runsPerTask).",
    )
    parser.add_argument("--gate-max-success-rate-drop", type=float, default=0.0)
    parser.add_argument("--gate-max-first-pass-drop", type=float, default=0.0)
    parser.add_argument("--gate-max-blocked-rate-increase", type=float, default=0.0)
    parser.add_argument(
        "--gate-max-median-time-increase-ratio",
        type=float,
        default=0.08,
        help="Allowed increase ratio (candidate-baseline)/baseline for median time.",
    )
    parser.add_argument("--gate-max-user-interventions-increase", type=float, default=0.0)
    parser.add_argument(
        "--gate-median-time-jitter-sec",
        type=float,
        default=0.5,
        help="Ignore median time delta within this jitter window.",
    )
    parser.add_argument(
        "--gate-bootstrap-samples",
        type=int,
        default=400,
        help="Bootstrap sample count for one-sided confidence upper bounds.",
    )
    parser.add_argument(
        "--gate-bootstrap-confidence",
        type=float,
        default=0.95,
        help="Bootstrap confidence level for upper-bound checks.",
    )
    parser.add_argument(
        "--gate-bootstrap-seed",
        type=int,
        default=42,
        help="Deterministic seed for bootstrap sampling.",
    )
    parser.add_argument(
        "--gate-category-weights",
        default="product-feature=1.0,bugfix=1.2,refactor=0.9,operations-policy=0.8",
        help="Category weights in key=value CSV format for weighted KPI checks.",
    )
    return parser.parse_args()


def load_dataset(path: Path, default_timeout_sec: int) -> list[TaskSpec]:
    raw = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(raw, list):
        raise ValueError("dataset must be a JSON array")

    tasks: list[TaskSpec] = []
    for idx, item in enumerate(raw, start=1):
        if not isinstance(item, dict):
            raise ValueError(f"dataset[{idx}] must be an object")
        task_id = str(item.get("id") or f"task-{idx:03d}").strip()
        category = str(item.get("category") or "uncategorized").strip().lower()
        instruction = str(item.get("instruction") or "").strip()
        if not instruction:
            raise ValueError(f"dataset[{idx}] instruction is required")
        timeout_sec = int(item.get("timeoutSec") or default_timeout_sec)
        tasks.append(
            TaskSpec(
                task_id=task_id,
                category=category,
                instruction=instruction,
                timeout_sec=max(timeout_sec, 10),
            )
        )
    return tasks


def parse_category_weights(raw: str) -> dict[str, float]:
    parsed: dict[str, float] = {}
    for token in (raw or "").split(","):
        item = token.strip()
        if not item:
            continue
        if "=" not in item:
            continue
        key, value = item.split("=", 1)
        normalized_key = key.strip().lower()
        if not normalized_key:
            continue
        try:
            weight = float(value.strip())
        except ValueError:
            continue
        if weight <= 0:
            continue
        parsed[normalized_key] = weight
    return parsed


def run_cmd(cmd: str, cwd: Path, timeout_sec: int) -> tuple[int, str, str, float]:
    started = time.perf_counter()
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(cwd),
            shell=True,
            text=True,
            capture_output=True,
            timeout=timeout_sec,
        )
        duration = time.perf_counter() - started
        return proc.returncode, proc.stdout, proc.stderr, duration
    except subprocess.TimeoutExpired as err:
        duration = time.perf_counter() - started
        stdout = err.stdout if isinstance(err.stdout, str) else ""
        stderr = err.stderr if isinstance(err.stderr, str) else ""
        return 124, stdout, stderr, duration


def detect_blocked_reason(return_code: int, stdout: str, stderr: str) -> str:
    merged = f"{stdout}\n{stderr}"
    hit = FAILURE_KIND_RE.search(merged)
    if hit:
        return hit.group(1)
    if return_code == 124:
        return "Timeout"
    if return_code == 0:
        return "None"
    return f"Exit{abs(return_code)}"


def count_user_interventions(stdout: str, stderr: str) -> int:
    merged = f"{stdout}\n{stderr}"
    return len(USER_INTERVENTION_RE.findall(merged))


def changed_files_stats(worktree: Path) -> tuple[int, int]:
    proc = subprocess.run(
        ["git", "-C", str(worktree), "diff", "--name-only", "--no-renames"],
        text=True,
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        return 0, 0

    files = [line.strip() for line in proc.stdout.splitlines() if line.strip()]
    product = [
        p for p in files if p.startswith("web/src/") or p.startswith("mcp-server/src/")
    ]
    return len(files), len(product)


def make_worktree(repo_root: Path, worktree_dir: Path) -> None:
    worktree_dir.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        ["git", "-C", str(repo_root), "worktree", "add", "--detach", str(worktree_dir), "HEAD"],
        check=True,
        text=True,
    )


def remove_worktree(repo_root: Path, worktree_dir: Path) -> None:
    subprocess.run(
        ["git", "-C", str(repo_root), "worktree", "remove", "--force", str(worktree_dir)],
        check=False,
        text=True,
    )
    if worktree_dir.exists():
        shutil.rmtree(worktree_dir, ignore_errors=True)


def render_cmd(template: str, task: TaskSpec, variant: str, run_index: int, worktree: Path) -> str:
    payload = {
        "instruction": task.instruction.replace("'", "\\'"),
        "task_id": task.task_id,
        "category": task.category,
        "timeout_sec": task.timeout_sec,
        "run_index": run_index,
        "variant": variant,
        "worktree": str(worktree),
    }
    return template.format_map(payload)


def median(values: list[float]) -> float:
    return statistics.median(values) if values else 0.0


def first_pass_success_rate(rows: list[RunResult]) -> float:
    by_task: dict[str, list[RunResult]] = {}
    for row in rows:
        by_task.setdefault(row.task_id, []).append(row)
    if not by_task:
        return 0.0
    success = sum(
        1
        for task_rows in by_task.values()
        if any(run.run_index == 1 and run.success for run in task_rows)
    )
    return success / len(by_task)


def summarize_runs_basic(rows: list[RunResult]) -> dict[str, float]:
    total = len(rows)
    if total == 0:
        return {
            "taskSuccessRate": 0.0,
            "firstPassSuccessRate": 0.0,
            "blockedRate": 0.0,
            "medianTimeToGreenSec": 0.0,
            "avgUserInterventions": 0.0,
        }
    success_rows = [row for row in rows if row.success]
    durations_success = [row.duration_sec for row in success_rows]
    return {
        "taskSuccessRate": len(success_rows) / total,
        "firstPassSuccessRate": first_pass_success_rate(rows),
        "blockedRate": (total - len(success_rows)) / total,
        "medianTimeToGreenSec": median(durations_success),
        "avgUserInterventions": statistics.mean(row.user_interventions for row in rows),
    }


def sample_with_replacement(rows: list[RunResult], rng: random.Random) -> list[RunResult]:
    if not rows:
        return []
    return [rows[rng.randrange(len(rows))] for _ in range(len(rows))]


def percentile(values: list[float], q: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    q_clamped = min(max(q, 0.0), 1.0)
    index = int(round((len(ordered) - 1) * q_clamped))
    return ordered[index]


def time_increase_ratio_with_jitter(
    baseline_time: float, candidate_time: float, jitter_sec: float
) -> float:
    delta = candidate_time - baseline_time
    if abs(delta) <= max(0.0, jitter_sec):
        return 0.0
    if baseline_time <= 0 and candidate_time <= 0:
        return 0.0
    if baseline_time <= 0 and candidate_time > 0:
        return float("inf")
    return delta / baseline_time


def bootstrap_upper_bounds(
    baseline_results: list[RunResult],
    candidate_results: list[RunResult],
    samples: int,
    confidence: float,
    seed: int,
    time_jitter_sec: float,
) -> dict[str, float]:
    if samples <= 0 or not baseline_results or not candidate_results:
        return {}

    rng = random.Random(seed)
    success_drop_dist: list[float] = []
    first_pass_drop_dist: list[float] = []
    blocked_increase_dist: list[float] = []
    median_ratio_dist: list[float] = []
    intervention_increase_dist: list[float] = []

    for _ in range(samples):
        sampled_baseline = sample_with_replacement(baseline_results, rng)
        sampled_candidate = sample_with_replacement(candidate_results, rng)
        base = summarize_runs_basic(sampled_baseline)
        cand = summarize_runs_basic(sampled_candidate)
        success_drop_dist.append(base["taskSuccessRate"] - cand["taskSuccessRate"])
        first_pass_drop_dist.append(
            base["firstPassSuccessRate"] - cand["firstPassSuccessRate"]
        )
        blocked_increase_dist.append(cand["blockedRate"] - base["blockedRate"])
        median_ratio_dist.append(
            time_increase_ratio_with_jitter(
                base["medianTimeToGreenSec"],
                cand["medianTimeToGreenSec"],
                time_jitter_sec,
            )
        )
        intervention_increase_dist.append(
            cand["avgUserInterventions"] - base["avgUserInterventions"]
        )

    upper_q = min(max(confidence, 0.5), 0.9999)
    return {
        "successDropUpper": percentile(success_drop_dist, upper_q),
        "firstPassDropUpper": percentile(first_pass_drop_dist, upper_q),
        "blockedIncreaseUpper": percentile(blocked_increase_dist, upper_q),
        "medianRatioUpper": percentile(median_ratio_dist, upper_q),
        "interventionIncreaseUpper": percentile(intervention_increase_dist, upper_q),
    }


def summarize_category_metrics(results: list[RunResult]) -> dict[str, dict[str, float]]:
    grouped: dict[str, list[RunResult]] = {}
    for row in results:
        grouped.setdefault(row.category, []).append(row)

    summarized: dict[str, dict[str, float]] = {}
    for category, rows in grouped.items():
        success_rows = [row for row in rows if row.success]
        summarized[category] = {
            "totalRuns": len(rows),
            "taskCount": len({row.task_id for row in rows}),
            "taskSuccessRate": (len(success_rows) / len(rows)) if rows else 0.0,
            "firstPassSuccessRate": first_pass_success_rate(rows),
            "blockedRate": ((len(rows) - len(success_rows)) / len(rows)) if rows else 0.0,
            "medianTimeToGreenSec": median([row.duration_sec for row in success_rows]),
            "avgUserInterventions": statistics.mean(row.user_interventions for row in rows)
            if rows
            else 0.0,
        }
    return summarized


def weighted_metric(
    by_category: dict[str, dict[str, float]],
    metric_key: str,
    category_weights: dict[str, float],
) -> float:
    weighted_sum = 0.0
    total_weight = 0.0
    for category, summary in by_category.items():
        base_weight = category_weights.get(category, 1.0)
        if base_weight <= 0:
            continue
        category_task_count = max(1.0, float(summary.get("taskCount", 0.0)))
        effective_weight = base_weight * category_task_count
        weighted_sum += effective_weight * float(summary.get(metric_key, 0.0))
        total_weight += effective_weight
    if total_weight <= 0:
        return 0.0
    return weighted_sum / total_weight


def summarize_variant(
    results: list[RunResult], runs_per_task: int, category_weights: dict[str, float]
) -> dict[str, Any]:
    total = len(results)
    successes = [r for r in results if r.success]
    failed = [r for r in results if not r.success]

    by_task: dict[str, list[RunResult]] = {}
    for row in results:
        by_task.setdefault(row.task_id, []).append(row)

    first_pass_total = len(by_task)
    first_pass_success = sum(
        1
        for rows in by_task.values()
        if any(r.run_index == 1 and r.success for r in rows)
    )

    blocked_by_reason: dict[str, int] = {}
    for row in failed:
        blocked_by_reason[row.blocked_reason] = blocked_by_reason.get(row.blocked_reason, 0) + 1

    product_ratios = [r.product_code_change_ratio for r in results]
    durations_success = [r.duration_sec for r in successes]
    user_interventions = [r.user_interventions for r in results]
    by_category = summarize_category_metrics(results)

    return {
        "runsPerTask": runs_per_task,
        "totalRuns": total,
        "taskCount": first_pass_total,
        "taskSuccessRate": round((len(successes) / total) if total else 0.0, 4),
        "firstPassSuccessRate": round(
            (first_pass_success / first_pass_total) if first_pass_total else 0.0, 4
        ),
        "medianTimeToGreenSec": round(median(durations_success), 3),
        "blockedRate": round((len(failed) / total) if total else 0.0, 4),
        "blockedByReason": blocked_by_reason,
        "avgProductCodeChangeRatio": round(statistics.mean(product_ratios), 4)
        if product_ratios
        else 0.0,
        "avgUserInterventions": round(statistics.mean(user_interventions), 4)
        if user_interventions
        else 0.0,
        "weightedTaskSuccessRate": round(
            weighted_metric(by_category, "taskSuccessRate", category_weights), 4
        ),
        "weightedFirstPassSuccessRate": round(
            weighted_metric(by_category, "firstPassSuccessRate", category_weights), 4
        ),
        "weightedBlockedRate": round(
            weighted_metric(by_category, "blockedRate", category_weights), 4
        ),
        "weightedMedianTimeToGreenSec": round(
            weighted_metric(by_category, "medianTimeToGreenSec", category_weights), 3
        ),
        "weightedAvgUserInterventions": round(
            weighted_metric(by_category, "avgUserInterventions", category_weights), 4
        ),
        "byCategory": {
            category: {
                "totalRuns": int(item["totalRuns"]),
                "taskCount": int(item["taskCount"]),
                "taskSuccessRate": round(float(item["taskSuccessRate"]), 4),
                "firstPassSuccessRate": round(float(item["firstPassSuccessRate"]), 4),
                "blockedRate": round(float(item["blockedRate"]), 4),
                "medianTimeToGreenSec": round(float(item["medianTimeToGreenSec"]), 3),
                "avgUserInterventions": round(float(item["avgUserInterventions"]), 4),
                "weight": round(float(category_weights.get(category, 1.0)), 4),
            }
            for category, item in sorted(by_category.items())
        },
    }


def pick_winner(baseline: dict[str, Any], candidate: dict[str, Any]) -> str:
    if (
        candidate["taskSuccessRate"] > baseline["taskSuccessRate"]
        and candidate["medianTimeToGreenSec"] < baseline["medianTimeToGreenSec"]
        and candidate["avgUserInterventions"] < baseline["avgUserInterventions"]
    ):
        return "candidate"
    return "baseline"


def evaluate_regression_gate(
    baseline: dict[str, Any],
    candidate: dict[str, Any],
    baseline_results: list[RunResult],
    candidate_results: list[RunResult],
    gate_min_runs: int,
    max_success_rate_drop: float,
    max_first_pass_drop: float,
    max_blocked_rate_increase: float,
    max_median_time_increase_ratio: float,
    max_user_interventions_increase: float,
    median_time_jitter_sec: float,
    bootstrap_samples: int,
    bootstrap_confidence: float,
    bootstrap_seed: int,
) -> dict[str, Any]:
    checks: list[dict[str, Any]] = []
    bootstrap_upper = bootstrap_upper_bounds(
        baseline_results,
        candidate_results,
        samples=bootstrap_samples,
        confidence=bootstrap_confidence,
        seed=bootstrap_seed,
        time_jitter_sec=median_time_jitter_sec,
    )

    baseline_runs = int(baseline.get("totalRuns", 0))
    candidate_runs = int(candidate.get("totalRuns", 0))
    checks.append(
        {
            "name": "min_runs",
            "ok": baseline_runs >= gate_min_runs and candidate_runs >= gate_min_runs,
            "baselineRuns": baseline_runs,
            "candidateRuns": candidate_runs,
            "requiredMinRuns": gate_min_runs,
        }
    )

    success_drop = float(baseline["taskSuccessRate"]) - float(candidate["taskSuccessRate"])
    success_upper = bootstrap_upper.get("successDropUpper", success_drop)
    checks.append(
        {
            "name": "task_success_rate_drop",
            "ok": success_drop <= max_success_rate_drop and success_upper <= max_success_rate_drop,
            "actualDrop": round(success_drop, 6),
            "ciUpperDrop": round(success_upper, 6),
            "allowedDrop": max_success_rate_drop,
        }
    )

    first_pass_drop = float(baseline["firstPassSuccessRate"]) - float(candidate["firstPassSuccessRate"])
    first_pass_upper = bootstrap_upper.get("firstPassDropUpper", first_pass_drop)
    checks.append(
        {
            "name": "first_pass_success_drop",
            "ok": first_pass_drop <= max_first_pass_drop
            and first_pass_upper <= max_first_pass_drop,
            "actualDrop": round(first_pass_drop, 6),
            "ciUpperDrop": round(first_pass_upper, 6),
            "allowedDrop": max_first_pass_drop,
        }
    )

    blocked_increase = float(candidate["blockedRate"]) - float(baseline["blockedRate"])
    blocked_upper = bootstrap_upper.get("blockedIncreaseUpper", blocked_increase)
    checks.append(
        {
            "name": "blocked_rate_increase",
            "ok": blocked_increase <= max_blocked_rate_increase
            and blocked_upper <= max_blocked_rate_increase,
            "actualIncrease": round(blocked_increase, 6),
            "ciUpperIncrease": round(blocked_upper, 6),
            "allowedIncrease": max_blocked_rate_increase,
        }
    )

    baseline_time = float(baseline["medianTimeToGreenSec"])
    candidate_time = float(candidate["medianTimeToGreenSec"])
    time_increase_ratio = time_increase_ratio_with_jitter(
        baseline_time, candidate_time, median_time_jitter_sec
    )
    time_upper = bootstrap_upper.get("medianRatioUpper", time_increase_ratio)
    checks.append(
        {
            "name": "median_time_increase_ratio",
            "ok": time_increase_ratio <= max_median_time_increase_ratio
            and time_upper <= max_median_time_increase_ratio,
            "actualIncreaseRatio": (
                "inf" if time_increase_ratio == float("inf") else round(time_increase_ratio, 6)
            ),
            "ciUpperIncreaseRatio": (
                "inf" if time_upper == float("inf") else round(time_upper, 6)
            ),
            "jitterSec": round(max(0.0, median_time_jitter_sec), 4),
            "allowedIncreaseRatio": max_median_time_increase_ratio,
        }
    )

    user_intervention_increase = float(candidate["avgUserInterventions"]) - float(
        baseline["avgUserInterventions"]
    )
    intervention_upper = bootstrap_upper.get(
        "interventionIncreaseUpper", user_intervention_increase
    )
    checks.append(
        {
            "name": "user_intervention_increase",
            "ok": user_intervention_increase <= max_user_interventions_increase
            and intervention_upper <= max_user_interventions_increase,
            "actualIncrease": round(user_intervention_increase, 6),
            "ciUpperIncrease": round(intervention_upper, 6),
            "allowedIncrease": max_user_interventions_increase,
        }
    )

    weighted_success_drop = float(baseline["weightedTaskSuccessRate"]) - float(
        candidate["weightedTaskSuccessRate"]
    )
    checks.append(
        {
            "name": "weighted_task_success_rate_drop",
            "ok": weighted_success_drop <= max_success_rate_drop,
            "actualDrop": round(weighted_success_drop, 6),
            "allowedDrop": max_success_rate_drop,
        }
    )

    weighted_first_pass_drop = float(baseline["weightedFirstPassSuccessRate"]) - float(
        candidate["weightedFirstPassSuccessRate"]
    )
    checks.append(
        {
            "name": "weighted_first_pass_success_drop",
            "ok": weighted_first_pass_drop <= max_first_pass_drop,
            "actualDrop": round(weighted_first_pass_drop, 6),
            "allowedDrop": max_first_pass_drop,
        }
    )

    weighted_blocked_increase = float(candidate["weightedBlockedRate"]) - float(
        baseline["weightedBlockedRate"]
    )
    checks.append(
        {
            "name": "weighted_blocked_rate_increase",
            "ok": weighted_blocked_increase <= max_blocked_rate_increase,
            "actualIncrease": round(weighted_blocked_increase, 6),
            "allowedIncrease": max_blocked_rate_increase,
        }
    )

    weighted_time_increase_ratio = time_increase_ratio_with_jitter(
        float(baseline["weightedMedianTimeToGreenSec"]),
        float(candidate["weightedMedianTimeToGreenSec"]),
        median_time_jitter_sec,
    )
    checks.append(
        {
            "name": "weighted_median_time_increase_ratio",
            "ok": weighted_time_increase_ratio <= max_median_time_increase_ratio,
            "actualIncreaseRatio": (
                "inf"
                if weighted_time_increase_ratio == float("inf")
                else round(weighted_time_increase_ratio, 6)
            ),
            "allowedIncreaseRatio": max_median_time_increase_ratio,
        }
    )

    weighted_intervention_increase = float(candidate["weightedAvgUserInterventions"]) - float(
        baseline["weightedAvgUserInterventions"]
    )
    checks.append(
        {
            "name": "weighted_user_intervention_increase",
            "ok": weighted_intervention_increase <= max_user_interventions_increase,
            "actualIncrease": round(weighted_intervention_increase, 6),
            "allowedIncrease": max_user_interventions_increase,
        }
    )

    passed = all(check["ok"] for check in checks)
    return {
        "enabled": True,
        "passed": passed,
        "checks": checks,
        "thresholds": {
            "minRuns": gate_min_runs,
            "maxSuccessRateDrop": max_success_rate_drop,
            "maxFirstPassDrop": max_first_pass_drop,
            "maxBlockedRateIncrease": max_blocked_rate_increase,
            "maxMedianTimeIncreaseRatio": max_median_time_increase_ratio,
            "maxUserInterventionsIncrease": max_user_interventions_increase,
            "medianTimeJitterSec": max(0.0, median_time_jitter_sec),
            "bootstrapSamples": max(0, bootstrap_samples),
            "bootstrapConfidence": min(max(bootstrap_confidence, 0.5), 0.9999),
            "bootstrapSeed": bootstrap_seed,
        },
        "bootstrapUpperBounds": bootstrap_upper,
    }


def main() -> int:
    args = parse_args()
    repo_root = Path(args.repo_root).resolve()
    dataset = load_dataset(Path(args.dataset), args.timeout_sec)
    category_weights = parse_category_weights(args.gate_category_weights)
    resolved_gate_min_runs = (
        args.gate_min_runs
        if int(args.gate_min_runs) > 0
        else max(1, len(dataset) * max(1, int(args.runs_per_task)))
    )

    timestamp = time.strftime("%Y%m%d-%H%M%S")
    output_dir = (
        Path(args.output_dir).resolve()
        if args.output_dir
        else repo_root.joinpath(".agentCompany", "benchmarks", f"ab-{timestamp}")
    )
    output_dir.mkdir(parents=True, exist_ok=True)

    temp_root = Path(tempfile.mkdtemp(prefix="agent-company-bench-"))
    all_results: list[RunResult] = []

    try:
        for variant, template in [
            ("baseline", args.baseline_cmd),
            ("candidate", args.candidate_cmd),
        ]:
            for task in dataset:
                for run_index in range(1, args.runs_per_task + 1):
                    worktree = temp_root / variant / task.task_id / f"run-{run_index}"
                    make_worktree(repo_root, worktree)
                    cmd = render_cmd(template, task, variant, run_index, worktree)
                    rc, stdout, stderr, duration = run_cmd(cmd, worktree, task.timeout_sec)
                    changed_total, changed_product = changed_files_stats(worktree)

                    result = RunResult(
                        variant=variant,
                        task_id=task.task_id,
                        category=task.category,
                        run_index=run_index,
                        success=(rc == 0),
                        duration_sec=duration,
                        return_code=rc,
                        blocked_reason=detect_blocked_reason(rc, stdout, stderr),
                        changed_files=changed_total,
                        product_changed_files=changed_product,
                        product_code_change_ratio=(
                            (changed_product / changed_total) if changed_total else 0.0
                        ),
                        user_interventions=count_user_interventions(stdout, stderr),
                    )
                    all_results.append(result)

                    run_out = output_dir / "runs.ndjson"
                    with run_out.open("a", encoding="utf-8") as handle:
                        handle.write(json.dumps(asdict(result), ensure_ascii=False) + "\n")

                    (output_dir / "logs").mkdir(parents=True, exist_ok=True)
                    (output_dir / "logs" / f"{variant}-{task.task_id}-r{run_index}.stdout.log").write_text(
                        stdout, encoding="utf-8"
                    )
                    (output_dir / "logs" / f"{variant}-{task.task_id}-r{run_index}.stderr.log").write_text(
                        stderr, encoding="utf-8"
                    )

                    if not args.keep_worktrees:
                        remove_worktree(repo_root, worktree)

        baseline_results = [r for r in all_results if r.variant == "baseline"]
        candidate_results = [r for r in all_results if r.variant == "candidate"]
        baseline_summary = summarize_variant(
            baseline_results, args.runs_per_task, category_weights
        )
        candidate_summary = summarize_variant(
            candidate_results, args.runs_per_task, category_weights
        )

        regression_gate = None
        if args.regression_gate or args.fail_on_regression:
            regression_gate = evaluate_regression_gate(
                baseline_summary,
                candidate_summary,
                baseline_results,
                candidate_results,
                gate_min_runs=max(1, int(resolved_gate_min_runs)),
                max_success_rate_drop=float(args.gate_max_success_rate_drop),
                max_first_pass_drop=float(args.gate_max_first_pass_drop),
                max_blocked_rate_increase=float(args.gate_max_blocked_rate_increase),
                max_median_time_increase_ratio=float(args.gate_max_median_time_increase_ratio),
                max_user_interventions_increase=float(
                    args.gate_max_user_interventions_increase
                ),
                median_time_jitter_sec=float(args.gate_median_time_jitter_sec),
                bootstrap_samples=max(0, int(args.gate_bootstrap_samples)),
                bootstrap_confidence=float(args.gate_bootstrap_confidence),
                bootstrap_seed=int(args.gate_bootstrap_seed),
            )

        report = {
            "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "datasetPath": str(Path(args.dataset).resolve()),
            "repoRoot": str(repo_root),
            "runsPerTask": args.runs_per_task,
            "categoryWeights": category_weights,
            "variants": {
                "baseline": baseline_summary,
                "candidate": candidate_summary,
            },
            "winner": pick_winner(baseline_summary, candidate_summary),
            "regressionGate": regression_gate,
        }
        (output_dir / "summary.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )

        summary_md = [
            "# Runtime A/B Benchmark Summary",
            "",
            f"- dataset: `{report['datasetPath']}`",
            f"- runs/task: `{args.runs_per_task}`",
            f"- winner: `{report['winner']}`",
            "",
            "## Baseline",
            f"- Task Success Rate: `{baseline_summary['taskSuccessRate']}`",
            f"- First-pass Success: `{baseline_summary['firstPassSuccessRate']}`",
            f"- Median Time-to-Green(s): `{baseline_summary['medianTimeToGreenSec']}`",
            f"- Blocked Rate: `{baseline_summary['blockedRate']}`",
            f"- Avg Product Code Change Ratio: `{baseline_summary['avgProductCodeChangeRatio']}`",
            f"- Avg User Interventions: `{baseline_summary['avgUserInterventions']}`",
            f"- Weighted Task Success Rate: `{baseline_summary['weightedTaskSuccessRate']}`",
            f"- Weighted First-pass Success: `{baseline_summary['weightedFirstPassSuccessRate']}`",
            f"- Weighted Median Time-to-Green(s): `{baseline_summary['weightedMedianTimeToGreenSec']}`",
            "",
            "## Candidate",
            f"- Task Success Rate: `{candidate_summary['taskSuccessRate']}`",
            f"- First-pass Success: `{candidate_summary['firstPassSuccessRate']}`",
            f"- Median Time-to-Green(s): `{candidate_summary['medianTimeToGreenSec']}`",
            f"- Blocked Rate: `{candidate_summary['blockedRate']}`",
            f"- Avg Product Code Change Ratio: `{candidate_summary['avgProductCodeChangeRatio']}`",
            f"- Avg User Interventions: `{candidate_summary['avgUserInterventions']}`",
            f"- Weighted Task Success Rate: `{candidate_summary['weightedTaskSuccessRate']}`",
            f"- Weighted First-pass Success: `{candidate_summary['weightedFirstPassSuccessRate']}`",
            f"- Weighted Median Time-to-Green(s): `{candidate_summary['weightedMedianTimeToGreenSec']}`",
            "",
            "## Blocked By Reason",
            f"- baseline: `{baseline_summary['blockedByReason']}`",
            f"- candidate: `{candidate_summary['blockedByReason']}`",
            "",
            "## Category Weights",
            f"- {category_weights}",
        ]
        if regression_gate is not None:
            summary_md.extend(
                [
                    "",
                    "## Regression Gate",
                    f"- enabled: `{regression_gate['enabled']}`",
                    f"- passed: `{regression_gate['passed']}`",
                    f"- min runs/variant: `{regression_gate['thresholds']['minRuns']}`",
                ]
            )
            for check in regression_gate["checks"]:
                summary_md.append(
                    f"- check `{check['name']}`: `{'ok' if check['ok'] else 'fail'}`"
                )
        (output_dir / "summary.md").write_text("\n".join(summary_md), encoding="utf-8")
    finally:
        if not args.keep_worktrees:
            for variant_dir in temp_root.glob("*/*/run-*"):
                remove_worktree(repo_root, variant_dir)
            shutil.rmtree(temp_root, ignore_errors=True)

    if args.fail_on_regression and report.get("regressionGate"):
        if not report["regressionGate"]["passed"]:
            return 2

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
