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
usage: verify-work-member-evidence.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--lead-id <id>] [--plan-id <id>] [--role <any|data-analyst|implementation-engineer>] [--skip-typecheck]
USAGE
}

SCRIPT_DIR="$(resolve_script_dir "${BASH_SOURCE[0]}")"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

WORK_ID=""
ORIGIN_WORK_ID=""
OUTPUT_DIR=""
LEAD_ID="a070da46-086c-4259-9274-f7671d48efdd"
PLAN_ID="edb25086-ac9a-4638-8ab8-6108098c3998"
ROLE="any"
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
    --lead-id)
      LEAD_ID="${2:-}"
      shift 2
      ;;
    --plan-id)
      PLAN_ID="${2:-}"
      shift 2
      ;;
    --role)
      ROLE="${2:-}"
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

if [[ "$ROLE" != "any" && "$ROLE" != "data-analyst" && "$ROLE" != "implementation-engineer" ]]; then
  echo "[error] --role must be one of: any, data-analyst, implementation-engineer" >&2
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

PLAN_DIR="$ROOT_DIR/.agentCompany/work/$WORK_ID/plan/$PLAN_ID"
ORIGIN_REVIEW="$ROOT_DIR/.agentCompany/work/$ORIGIN_WORK_ID/review/$LEAD_ID/review-report.md"
ORIGIN_MEMBER_REVIEW="$ROOT_DIR/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/lead-member-review.md"
ORIGIN_DASHBOARD="$ROOT_DIR/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/dashboard-status-update.md"

require_file "$PLAN_DIR/chief-brief.md" "plan chief-brief exists"
require_file "$PLAN_DIR/execution-plan.md" "plan execution-plan exists"
require_file "$ORIGIN_REVIEW" "origin review report exists"
require_file "$ORIGIN_MEMBER_REVIEW" "origin lead-member review exists"
require_file "$ORIGIN_DASHBOARD" "origin dashboard status exists"

require_file "$OUTPUT_DIR/cycle-end-request-packet.md" "member WS-P1 packet exists"
require_file "$OUTPUT_DIR/lead-member-review.md" "member WS-P2 review exists"
require_file "$OUTPUT_DIR/lead-member-execution.md" "member execution note exists"
require_file "$OUTPUT_DIR/verification-log.md" "member verification log exists"

require_match '\| Status \| `approved` \|' "$PLAN_DIR/chief-brief.md" "chief approved status"
require_match '\| status \| `completed` \|' "$ORIGIN_DASHBOARD" "origin dashboard completed status"
require_match 'DoD 판정' "$ORIGIN_REVIEW" "origin review includes dod verdict"
require_match '승인 요청 체크리스트' "$OUTPUT_DIR/cycle-end-request-packet.md" "member packet includes approval checklist"
require_match '증빙 링크 체인' "$OUTPUT_DIR/cycle-end-request-packet.md" "member packet includes evidence chain"
require_match "$WORK_ID" "$OUTPUT_DIR/cycle-end-request-packet.md" "member packet references current work id"
require_match "$ORIGIN_WORK_ID" "$OUTPUT_DIR/cycle-end-request-packet.md" "member packet references origin work id"
require_match 'REVIEW -> COMPOUND' "$OUTPUT_DIR/cycle-end-request-packet.md" "member packet includes governed review gate"
require_match 'COMPOUND -> CYCLE_END' "$OUTPUT_DIR/cycle-end-request-packet.md" "member packet includes governed cycle-end gate"
require_match '필수 필드' "$OUTPUT_DIR/lead-member-review.md" "member review includes required-field policy"
require_match 'transitionKey' "$OUTPUT_DIR/lead-member-review.md" "member review includes transitionKey policy"
require_match 'requiresUserApproval' "$OUTPUT_DIR/lead-member-review.md" "member review includes approval field policy"

case "$ROLE" in
  data-analyst)
    require_match 'chief -> lead -> member' "$OUTPUT_DIR/cycle-end-request-packet.md" "data-analyst packet includes chain-of-command trace"
    require_match 'chief-brief\.md' "$OUTPUT_DIR/cycle-end-request-packet.md" "data-analyst packet links chief brief"
    require_match 'execution-plan\.md' "$OUTPUT_DIR/cycle-end-request-packet.md" "data-analyst packet links execution plan"
    require_match '사용자 승인 SLA' "$OUTPUT_DIR/cycle-end-request-packet.md" "data-analyst packet includes user approval SLA"
    require_match '대체 채널' "$OUTPUT_DIR/cycle-end-request-packet.md" "data-analyst packet includes fallback channel"
    require_match 'P1' "$OUTPUT_DIR/cycle-end-request-packet.md" "data-analyst packet includes P1 SLA target"
    require_match 'P2' "$OUTPUT_DIR/cycle-end-request-packet.md" "data-analyst packet includes P2 SLA target"
    require_match 'WS-FU1' "$OUTPUT_DIR/lead-member-execution.md" "data-analyst execution report includes WS-FU1 scope"
    require_match 'WS-FU3' "$OUTPUT_DIR/lead-member-execution.md" "data-analyst execution report includes WS-FU3 scope"
    if rg -n 'WS-FU2' "$OUTPUT_DIR/lead-member-execution.md" >/dev/null; then
      echo "[FAIL] data-analyst execution report must not include WS-FU2 scope in $OUTPUT_DIR/lead-member-execution.md" >&2
      exit 1
    fi
    echo "[PASS] data-analyst execution report excludes WS-FU2 scope"
    ;;
  implementation-engineer)
    require_match 'WS-FU2' "$OUTPUT_DIR/lead-member-execution.md" "implementation-engineer execution report includes WS-FU2 scope"
    require_match 'WS-FU3' "$OUTPUT_DIR/lead-member-execution.md" "implementation-engineer execution report includes WS-FU3 scope"
    ;;
  *)
    if ! rg -n 'WS-FU1|WS-FU2' "$OUTPUT_DIR/lead-member-execution.md" >/dev/null; then
      echo "[FAIL] member execution report includes FU1 or FU2 scope not matched in $OUTPUT_DIR/lead-member-execution.md" >&2
      exit 1
    fi
    echo "[PASS] member execution report includes FU1 or FU2 scope"
    require_match 'WS-FU3' "$OUTPUT_DIR/lead-member-execution.md" "member execution report includes WS-FU3 scope"
    ;;
esac

require_match 'verify-(work-member-evidence|followup-dod)\.sh' "$OUTPUT_DIR/verification-log.md" "member verification log includes verifier command trace"
require_match 'isCompletedTaskStatus' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime completed status helper"
require_match 'isCycleCompleted' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard completion predicate"

if [[ "$SKIP_TYPECHECK" != "true" ]]; then
  npm --prefix "$ROOT_DIR/web" run typecheck
  echo "[PASS] web typecheck"
else
  echo "[SKIP] web typecheck"
fi

echo "[DONE] work member evidence verification passed"
