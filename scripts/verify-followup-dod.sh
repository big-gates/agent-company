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
usage: verify-followup-dod.sh --work-id <id> --origin-work-id <id> [--stage <review|compound>] [--lead-id <id>] [--plan-id <id>] [--compound-id <id>] [--skip-typecheck]
USAGE
}

SCRIPT_DIR="$(resolve_script_dir "${BASH_SOURCE[0]}")"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

WORK_ID=""
ORIGIN_WORK_ID=""
LEAD_ID="a070da46-086c-4259-9274-f7671d48efdd"
PLAN_ID="edb25086-ac9a-4638-8ab8-6108098c3998"
COMPOUND_ID="edb25086-ac9a-4638-8ab8-6108098c3998"
STAGE="compound"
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
    --lead-id)
      LEAD_ID="${2:-}"
      shift 2
      ;;
    --plan-id)
      PLAN_ID="${2:-}"
      shift 2
      ;;
    --compound-id)
      COMPOUND_ID="${2:-}"
      shift 2
      ;;
    --stage)
      STAGE="${2:-}"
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

if [[ -z "$WORK_ID" || -z "$ORIGIN_WORK_ID" ]]; then
  echo "[error] --work-id and --origin-work-id are required" >&2
  usage >&2
  exit 1
fi

if [[ "$STAGE" != "review" && "$STAGE" != "compound" ]]; then
  echo "[error] --stage must be one of: review, compound" >&2
  usage >&2
  exit 1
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
WORK_DIR="$ROOT_DIR/.agentCompany/work/$WORK_ID/work/$LEAD_ID"
REVIEW_REPORT="$ROOT_DIR/.agentCompany/work/$WORK_ID/review/$LEAD_ID/review-report.md"
RISK_REGISTER="$ROOT_DIR/.agentCompany/work/$WORK_ID/review/$LEAD_ID/risk-register.md"
COMPOUND_DIR="$ROOT_DIR/.agentCompany/work/$WORK_ID/compound/$COMPOUND_ID"
ORIGIN_REVIEW="$ROOT_DIR/.agentCompany/work/$ORIGIN_WORK_ID/review/$LEAD_ID/review-report.md"
ORIGIN_DASHBOARD="$ROOT_DIR/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/dashboard-status-update.md"

require_file "$PLAN_DIR/chief-brief.md" "plan chief-brief exists"
require_file "$PLAN_DIR/execution-plan.md" "plan execution-plan exists"
require_file "$WORK_DIR/cycle-end-request-packet.md" "work WS-F1 packet exists"
require_file "$WORK_DIR/lead-member-review.md" "work WS-F2 review exists"
require_file "$WORK_DIR/dashboard-status-update.md" "work dashboard status exists"
require_file "$REVIEW_REPORT" "current review report exists"
require_file "$RISK_REGISTER" "current risk register exists"
if [[ "$STAGE" == "compound" ]]; then
  require_file "$COMPOUND_DIR/final-integration.md" "compound final integration exists"
  require_file "$COMPOUND_DIR/output.md" "compound output exists"
fi
require_file "$ORIGIN_REVIEW" "origin review report exists"
require_file "$ORIGIN_DASHBOARD" "origin dashboard status exists"

require_match '\| Status \| `approved` \|' "$PLAN_DIR/chief-brief.md" "chief approved status"
require_match '\| status \| `completed` \|' "$WORK_DIR/dashboard-status-update.md" "current dashboard completed status"
require_match 'DoD 판정' "$REVIEW_REPORT" "current review includes dod verdict"
require_match '\[x\] Chief brief가 작성/확정되었다\.' "$REVIEW_REPORT" "review dod chief brief"
require_match '\[x\] Lead/Member 실행 결과가 리뷰 완료되었다\.' "$REVIEW_REPORT" "review dod execution completion"
require_match '\[x\] CEO 대시보드에 완료 상태가 반영되었다\.' "$REVIEW_REPORT" "review dod dashboard completion"
if [[ "$STAGE" == "compound" ]]; then
  require_match '결론: `승인' "$COMPOUND_DIR/final-integration.md" "compound approval verdict"
  require_match '\[x\] Chief brief가 작성/확정되었다\.' "$COMPOUND_DIR/final-integration.md" "compound dod chief brief"
  require_match '\[x\] Lead/Member 실행 결과가 리뷰 완료되었다\.' "$COMPOUND_DIR/final-integration.md" "compound dod review completion"
  require_match '\[x\] CEO 대시보드에 완료 상태가 반영되었다\.' "$COMPOUND_DIR/final-integration.md" "compound dod dashboard completion"
fi
require_match '\| status \| `completed` \|' "$ORIGIN_DASHBOARD" "origin dashboard completed status"
require_match 'isCompletedTaskStatus' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime completed status helper"
require_match 'isCycleCompleted' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard completion predicate"
require_match 'activeWorkIdForLock' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "active work scoped lock gate"
require_match 'disabled=\{isAdvancedOptionLocked\}' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "advanced option fieldset lock"
require_match 'ceo-adv-gated-area:disabled' "$ROOT_DIR/web/src/app/styles/globals.css" "advanced option disabled style"

if [[ "$SKIP_TYPECHECK" != "true" ]]; then
  npm --prefix "$ROOT_DIR/web" run typecheck
  echo "[PASS] web typecheck"
else
  echo "[SKIP] web typecheck"
fi

echo "[DONE] follow-up DoD verification passed (stage=$STAGE)"
