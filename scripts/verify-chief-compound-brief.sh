#!/usr/bin/env bash
set -euo pipefail

resolve_script_dir() {
  local source="$1"
  while [[ -L "$source" ]]; do
    local dir
    dir="$(cd -P "$(dirname "$source")" && pwd)"
    source="$(readlink "$source")"
    [[ "$source" != /* ]] && source="$dir/$source"
  done
  cd -P "$(dirname "$source")" && pwd
}

usage() {
  cat <<'USAGE'
usage: verify-chief-compound-brief.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--skip-typecheck]
USAGE
}

SCRIPT_DIR="$(resolve_script_dir "${BASH_SOURCE[0]}")"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

WORK_ID=""
ORIGIN_WORK_ID=""
OUTPUT_DIR=""
SKIP_TYPECHECK="false"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --work-id)
      WORK_ID="${2:-}"
      shift 2
      ;;
    --origin-work-id)
      ORIGIN_WORK_ID="${2:-}"
      shift 2
      ;;
    --output-dir)
      OUTPUT_DIR="${2:-}"
      shift 2
      ;;
    --skip-typecheck)
      SKIP_TYPECHECK="true"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "[error] unknown arg: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [[ -z "$WORK_ID" || -z "$ORIGIN_WORK_ID" || -z "$OUTPUT_DIR" ]]; then
  echo "[error] --work-id, --origin-work-id, --output-dir are required" >&2
  usage >&2
  exit 1
fi

if [[ "$OUTPUT_DIR" != /* ]]; then
  OUTPUT_DIR="$ROOT_DIR/$OUTPUT_DIR"
fi

require_file() {
  local target="$1"
  local label="$2"
  if [[ ! -s "$target" ]]; then
    echo "[FAIL] $label missing: $target" >&2
    exit 1
  fi
  echo "[PASS] $label"
}

require_match() {
  local pattern="$1"
  local target="$2"
  local label="$3"
  if ! rg -n "$pattern" "$target" >/dev/null; then
    echo "[FAIL] $label not matched in $target" >&2
    exit 1
  fi
  echo "[PASS] $label"
}

VERIFY_CMD=(
  "$SCRIPT_DIR/verify-compound-integration.sh"
  --work-id "$WORK_ID"
  --origin-work-id "$ORIGIN_WORK_ID"
  --output-dir "$OUTPUT_DIR"
)
if [[ "$SKIP_TYPECHECK" == "true" ]]; then
  VERIFY_CMD+=(--skip-typecheck)
fi
"${VERIFY_CMD[@]}"

FINAL_INTEGRATION="$OUTPUT_DIR/final-integration.md"
OUTPUT_MD="$OUTPUT_DIR/output.md"

require_file "$FINAL_INTEGRATION" "final integration exists"
require_file "$OUTPUT_MD" "output summary exists"

require_match "Chief brief가 작성/확정되었다" "$FINAL_INTEGRATION" "final integration includes DoD chief brief"
require_match "Lead/Member 실행 결과가 리뷰 완료되었다" "$FINAL_INTEGRATION" "final integration includes DoD review completion"
require_match "CEO 대시보드에 완료 상태가 반영되었다" "$FINAL_INTEGRATION" "final integration includes DoD dashboard completion"
require_match "즉시 실행 후속 액션" "$FINAL_INTEGRATION" "final integration includes immediate next actions"
require_match "COMPOUND -> CYCLE_END" "$FINAL_INTEGRATION" "final integration includes cycle-end gate"

require_match "Chief brief가 작성/확정되었다" "$OUTPUT_MD" "output summarizes DoD chief brief"
require_match "Lead/Member 실행 결과가 리뷰 완료되었다" "$OUTPUT_MD" "output summarizes DoD review completion"
require_match "CEO 대시보드에 완료 상태가 반영되었다" "$OUTPUT_MD" "output summarizes DoD dashboard completion"
require_match "chief -> lead -> member" "$OUTPUT_MD" "output includes chain of command"
require_match "COMPOUND -> CYCLE_END" "$OUTPUT_MD" "output includes cycle-end next action"

if ! rg -n '^- /Users/foodtech/agentCompany/(?!\\.agentCompany/).+' "$OUTPUT_MD" -P >/dev/null; then
  echo "[FAIL] output changed files section does not include non-artifact source path" >&2
  exit 1
fi
echo "[PASS] output includes non-artifact source change"

echo "[DONE] chief compound brief verification passed"
