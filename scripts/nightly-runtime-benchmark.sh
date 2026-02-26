#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATASET="${RUNTIME_BENCH_DATASET:-$ROOT_DIR/scripts/benchmark-tasks.sample.json}"
RUNS_PER_TASK="${RUNTIME_BENCH_RUNS_PER_TASK:-3}"
TIMEOUT_SEC="${RUNTIME_BENCH_TIMEOUT_SEC:-900}"
OUTPUT_DIR="${RUNTIME_BENCH_OUTPUT_DIR:-$ROOT_DIR/.agentCompany/benchmarks/nightly-$(date -u +%Y%m%d-%H%M%S)}"
GATE_MIN_RUNS="${RUNTIME_BENCH_GATE_MIN_RUNS:-30}"
GATE_MAX_SUCCESS_RATE_DROP="${RUNTIME_BENCH_GATE_MAX_SUCCESS_RATE_DROP:-0.0}"
GATE_MAX_FIRST_PASS_DROP="${RUNTIME_BENCH_GATE_MAX_FIRST_PASS_DROP:-0.0}"
GATE_MAX_BLOCKED_RATE_INCREASE="${RUNTIME_BENCH_GATE_MAX_BLOCKED_RATE_INCREASE:-0.0}"
GATE_MAX_MEDIAN_TIME_INCREASE_RATIO="${RUNTIME_BENCH_GATE_MAX_MEDIAN_TIME_INCREASE_RATIO:-0.0}"
GATE_MAX_USER_INTERVENTIONS_INCREASE="${RUNTIME_BENCH_GATE_MAX_USER_INTERVENTIONS_INCREASE:-0.0}"

BASELINE_CMD="${RUNTIME_BENCH_BASELINE_CMD:-}"
CANDIDATE_CMD="${RUNTIME_BENCH_CANDIDATE_CMD:-}"

if [[ -z "$BASELINE_CMD" ]]; then
  echo "[nightly-benchmark] RUNTIME_BENCH_BASELINE_CMD is required." >&2
  exit 64
fi
if [[ -z "$CANDIDATE_CMD" ]]; then
  echo "[nightly-benchmark] RUNTIME_BENCH_CANDIDATE_CMD is required." >&2
  exit 64
fi
if [[ ! -f "$DATASET" ]]; then
  echo "[nightly-benchmark] dataset not found: $DATASET" >&2
  exit 66
fi

mkdir -p "$OUTPUT_DIR"

set +e
python3 "$ROOT_DIR/scripts/benchmark-runtime-ab.py" \
  --dataset "$DATASET" \
  --repo-root "$ROOT_DIR" \
  --output-dir "$OUTPUT_DIR" \
  --runs-per-task "$RUNS_PER_TASK" \
  --timeout-sec "$TIMEOUT_SEC" \
  --baseline-cmd "$BASELINE_CMD" \
  --candidate-cmd "$CANDIDATE_CMD" \
  --regression-gate \
  --fail-on-regression \
  --gate-min-runs "$GATE_MIN_RUNS" \
  --gate-max-success-rate-drop "$GATE_MAX_SUCCESS_RATE_DROP" \
  --gate-max-first-pass-drop "$GATE_MAX_FIRST_PASS_DROP" \
  --gate-max-blocked-rate-increase "$GATE_MAX_BLOCKED_RATE_INCREASE" \
  --gate-max-median-time-increase-ratio "$GATE_MAX_MEDIAN_TIME_INCREASE_RATIO" \
  --gate-max-user-interventions-increase "$GATE_MAX_USER_INTERVENTIONS_INCREASE"
status=$?
set -e

echo "OUTPUT_DIR=$OUTPUT_DIR"
exit "$status"
