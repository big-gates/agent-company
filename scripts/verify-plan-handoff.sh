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
usage: verify-plan-handoff.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--lead-id <id>] [--policy-hash <hash>] [--compound-id <id>] [--require-origin-compound] [--skip-typecheck]
USAGE
}

SCRIPT_DIR="$(resolve_script_dir "${BASH_SOURCE[0]}")"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

resolve_workspace_host_root() {
  local candidate="$1"
  while [[ "$candidate" != "/" ]]; do
    if [[ -d "$candidate/.agentCompany/work" ]]; then
      echo "$candidate"
      return 0
    fi
    candidate="$(dirname "$candidate")"
  done
  echo "$ROOT_DIR"
}

WORKSPACE_HOST_ROOT="$(resolve_workspace_host_root "$ROOT_DIR")"

WORK_ID=""
ORIGIN_WORK_ID=""
OUTPUT_DIR=""
LEAD_ID="a070da46-086c-4259-9274-f7671d48efdd"
POLICY_HASH=""
COMPOUND_ID="edb25086-ac9a-4638-8ab8-6108098c3998"
REQUIRE_ORIGIN_COMPOUND="false"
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
    --policy-hash)
      POLICY_HASH="${2:-}"
      shift 2
      ;;
    --compound-id)
      COMPOUND_ID="${2:-}"
      shift 2
      ;;
    --require-origin-compound)
      REQUIRE_ORIGIN_COMPOUND="true"
      shift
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

CHIEF_BRIEF="$OUTPUT_DIR/chief-brief.md"
EXEC_PLAN="$OUTPUT_DIR/execution-plan.md"
ORIGIN_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/review/$LEAD_ID/review-report.md"
ORIGIN_WORK_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/lead-member-review.md"
ORIGIN_DASHBOARD="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/dashboard-status-update.md"
ORIGIN_COMPOUND_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/compound/$COMPOUND_ID"
ORIGIN_COMPOUND_FINAL="$ORIGIN_COMPOUND_DIR/final-integration.md"
ORIGIN_COMPOUND_OUTPUT="$ORIGIN_COMPOUND_DIR/output.md"
RUNTIME_STAGE_MODEL="$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts"
DASHBOARD_ROUTE="$ROOT_DIR/web/src/app/routes/dashboard.tsx"

require_file "$CHIEF_BRIEF" "chief brief exists"
require_file "$EXEC_PLAN" "execution plan exists"
require_file "$ORIGIN_REVIEW" "origin review report exists"
require_file "$ORIGIN_WORK_REVIEW" "origin lead/member review exists"
require_file "$ORIGIN_DASHBOARD" "origin dashboard update exists"
require_file "$RUNTIME_STAGE_MODEL" "runtime stage model exists"
require_file "$DASHBOARD_ROUTE" "dashboard route exists"

require_match "$WORK_ID" "$CHIEF_BRIEF" "chief brief references current work id"
require_match "$ORIGIN_WORK_ID" "$CHIEF_BRIEF" "chief brief references origin work id"
require_match '\| Stage \| `PLAN` \|' "$CHIEF_BRIEF" "chief brief stage is plan"
require_match '\| Status \| `approved` \|' "$CHIEF_BRIEF" "chief brief approved status"
require_match '^## Title$' "$CHIEF_BRIEF" "chief brief title section exists"
require_match '\[FOLLOW-UP:' "$CHIEF_BRIEF" "chief brief title follow-up token"
require_match 'COMPOUND 후속 작업 착수' "$CHIEF_BRIEF" "chief brief title follow-up phrase"
require_match '^- `\[FOLLOW-UP:.*originWorkId: .* -\.\.\.`$' "$CHIEF_BRIEF" "chief brief title bullet format"
require_match 'Delegation Chain \(Chief -> Lead -> Member\)' "$CHIEF_BRIEF" "chief brief delegation chain"
require_match '\| Workstream \| Owner \| Delegated by \| Accountable \| Delegation Rationale \|' "$CHIEF_BRIEF" "chief brief delegation accountability header"
require_match 'WS-FU1' "$CHIEF_BRIEF" "chief brief includes WS-FU1"
require_match 'WS-FU2' "$CHIEF_BRIEF" "chief brief includes WS-FU2"
require_match 'WS-FU3' "$CHIEF_BRIEF" "chief brief includes WS-FU3"
require_match '\[x\] Chief brief가 작성/확정되었다\.' "$CHIEF_BRIEF" "chief brief DoD item #1 checked"
require_match '\[x\] Lead/Member 실행 결과가 리뷰 완료되었다\.' "$CHIEF_BRIEF" "chief brief DoD item #2 checked"
require_match '\[x\] CEO 대시보드에 완료 상태가 반영되었다\.' "$CHIEF_BRIEF" "chief brief DoD item #3 checked"
require_match '결정 근거' "$CHIEF_BRIEF" "chief brief includes decision rationale keyword"
require_match '위임 포인트' "$CHIEF_BRIEF" "chief brief includes delegation-point keyword"
require_match 'PLAN -> WORK' "$CHIEF_BRIEF" "chief brief governed gate"
require_match 'Chief Sign-off' "$CHIEF_BRIEF" "chief brief sign-off section"

require_match "$WORK_ID" "$EXEC_PLAN" "execution plan references current work id"
require_match "$ORIGIN_WORK_ID" "$EXEC_PLAN" "execution plan references origin work id"
require_match '\| Stage \| `PLAN` \|' "$EXEC_PLAN" "execution plan stage is plan"
require_match 'Workstream Assignment' "$EXEC_PLAN" "execution plan workstream section"
require_match '\| Workstream \| Owner \| Delegated by \| Deliverable \| Due Date \| Reviewer \|' "$EXEC_PLAN" "execution plan assignment accountability header"
require_match 'WS-FU1' "$EXEC_PLAN" "execution plan includes WS-FU1"
require_match 'WS-FU2' "$EXEC_PLAN" "execution plan includes WS-FU2"
require_match 'WS-FU3' "$EXEC_PLAN" "execution plan includes WS-FU3"
require_match 'chief -> lead -> member' "$EXEC_PLAN" "execution plan chain-of-command trace"
require_match 'Handoff Notes' "$EXEC_PLAN" "execution plan handoff notes section"
require_match '결정 근거' "$EXEC_PLAN" "execution plan includes decision rationale keyword"
require_match '위임 포인트' "$EXEC_PLAN" "execution plan includes delegation-point keyword"
require_match 'verify-plan-handoff\.sh' "$EXEC_PLAN" "execution plan includes plan verifier"
require_match 'verify-followup-dod\.sh' "$EXEC_PLAN" "execution plan includes follow-up verifier"
require_match 'verify-compound-integration\.sh' "$EXEC_PLAN" "execution plan includes compound verifier"

if [[ -n "$POLICY_HASH" ]]; then
  require_match "$POLICY_HASH" "$CHIEF_BRIEF" "chief brief references policy hash"
  require_match "$POLICY_HASH" "$EXEC_PLAN" "execution plan references policy hash"
fi

require_match 'DoD 판정' "$ORIGIN_REVIEW" "origin review DoD section"
require_match 'DoD 판정' "$ORIGIN_WORK_REVIEW" "origin work review DoD section"
require_match '\| status \| `completed` \|' "$ORIGIN_DASHBOARD" "origin dashboard completed status"
require_match "$ORIGIN_WORK_ID" "$ORIGIN_REVIEW" "origin review references origin work id"
require_match "$ORIGIN_WORK_ID" "$ORIGIN_WORK_REVIEW" "origin work review references origin work id"
require_match "$ORIGIN_WORK_ID" "$ORIGIN_DASHBOARD" "origin dashboard references origin work id"
require_match 'stage: `REVIEW`' "$ORIGIN_REVIEW" "origin review stage metadata"
require_match 'stage: `WORK`' "$ORIGIN_WORK_REVIEW" "origin work review stage metadata"
require_match '\| stage \| `WORK` \|' "$ORIGIN_DASHBOARD" "origin dashboard stage metadata"
if [[ "$REQUIRE_ORIGIN_COMPOUND" == "true" ]]; then
  require_file "$ORIGIN_COMPOUND_FINAL" "origin compound final integration exists"
  require_file "$ORIGIN_COMPOUND_OUTPUT" "origin compound output exists"
  require_match '결론: `승인' "$ORIGIN_COMPOUND_FINAL" "origin compound approved verdict"
  require_match '\[x\] Chief brief가 작성/확정되었다\.' "$ORIGIN_COMPOUND_FINAL" "origin compound DoD chief brief"
  require_match '\[x\] Lead/Member 실행 결과가 리뷰 완료되었다\.' "$ORIGIN_COMPOUND_FINAL" "origin compound DoD lead/member review"
  require_match '\[x\] CEO 대시보드에 완료 상태가 반영되었다\.' "$ORIGIN_COMPOUND_FINAL" "origin compound DoD dashboard"
fi
require_match 'isCompletedTaskStatus' "$RUNTIME_STAGE_MODEL" "runtime completed status helper"
require_match 'isCycleCompleted' "$DASHBOARD_ROUTE" "dashboard cycle completion helper"

if [[ "$SKIP_TYPECHECK" != "true" ]]; then
  npm --prefix "$ROOT_DIR/web" run typecheck
  echo "[PASS] web typecheck"
else
  echo "[SKIP] web typecheck"
fi

echo "[DONE] plan handoff verification passed"
