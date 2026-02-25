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
usage: verify-followup-dod.sh --work-id <id> --origin-work-id <id> [--stage <plan|work|review|compound>] [--lead-id <id>] [--work-owner-id <id>] [--plan-id <id>] [--compound-id <id>] [--skip-typecheck]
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
LEAD_ID="a070da46-086c-4259-9274-f7671d48efdd"
WORK_OWNER_ID=""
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
    --work-owner-id)
      WORK_OWNER_ID="${2:-}"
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

if [[ "$STAGE" != "plan" && "$STAGE" != "work" && "$STAGE" != "review" && "$STAGE" != "compound" ]]; then
  echo "[error] --stage must be one of: plan, work, review, compound" >&2
  usage >&2
  exit 1
fi

if [[ -z "$WORK_OWNER_ID" ]]; then
  WORK_OWNER_ID="$LEAD_ID"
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

PLAN_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan/$PLAN_ID"
WORK_SHARED_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/work/$LEAD_ID"
WORK_OWNER_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/work/$WORK_OWNER_ID"
WORK_FU1_PACKET="$WORK_SHARED_DIR/cycle-end-request-packet.md"
WORK_SHARED_REVIEW="$WORK_SHARED_DIR/lead-member-review.md"
WORK_SHARED_DASHBOARD="$WORK_SHARED_DIR/dashboard-status-update.md"
WORK_EXECUTION_REPORT="$WORK_OWNER_DIR/lead-member-execution.md"
WORK_VERIFICATION_LOG="$WORK_OWNER_DIR/verification-log.md"
WORK_BREAKDOWN="$WORK_OWNER_DIR/work-breakdown.md"
WORK_MEMBER_HANDOFF="$WORK_OWNER_DIR/member-handoff.md"
WORK_VERIFICATION_PLAN="$WORK_OWNER_DIR/verification-plan.md"
REVIEW_REPORT="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/review/$LEAD_ID/review-report.md"
RISK_REGISTER="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/review/$LEAD_ID/risk-register.md"
COMPOUND_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/compound/$COMPOUND_ID"
ORIGIN_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/review/$LEAD_ID/review-report.md"
ORIGIN_LEAD_MEMBER_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/lead-member-review.md"
ORIGIN_LEAD_MEMBER_EXECUTION="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/lead-member-execution.md"
ORIGIN_DASHBOARD="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/dashboard-status-update.md"

require_file "$PLAN_DIR/chief-brief.md" "plan chief-brief exists"
require_file "$PLAN_DIR/execution-plan.md" "plan execution-plan exists"
require_file "$ORIGIN_REVIEW" "origin review report exists"
require_file "$ORIGIN_LEAD_MEMBER_REVIEW" "origin lead-member review exists"
require_file "$ORIGIN_LEAD_MEMBER_EXECUTION" "origin lead-member execution exists"
require_file "$ORIGIN_DASHBOARD" "origin dashboard status exists"

if [[ "$STAGE" != "plan" ]]; then
  require_file "$WORK_FU1_PACKET" "work WS-FU1 packet exists"
  require_file "$WORK_SHARED_REVIEW" "work WS-FU2 review exists"
  require_file "$WORK_SHARED_DASHBOARD" "work dashboard status exists"
  require_file "$WORK_EXECUTION_REPORT" "work execution report exists"
  require_file "$WORK_VERIFICATION_LOG" "work verification log exists"
  require_file "$WORK_BREAKDOWN" "work breakdown exists"
  require_file "$WORK_MEMBER_HANDOFF" "work member handoff exists"
  require_file "$WORK_VERIFICATION_PLAN" "work verification plan exists"
fi
if [[ "$STAGE" == "review" || "$STAGE" == "compound" ]]; then
  require_file "$REVIEW_REPORT" "current review report exists"
  require_file "$RISK_REGISTER" "current risk register exists"
fi
if [[ "$STAGE" == "compound" ]]; then
  require_file "$COMPOUND_DIR/final-integration.md" "compound final integration exists"
  require_file "$COMPOUND_DIR/output.md" "compound output exists"
fi

require_match '\| Status \| `approved` \|' "$PLAN_DIR/chief-brief.md" "chief approved status"
if [[ "$STAGE" != "plan" ]]; then
  require_match '승인 요청 체크리스트' "$WORK_FU1_PACKET" "work WS-FU1 includes approval checklist"
  require_match '증빙 링크 체인' "$WORK_FU1_PACKET" "work WS-FU1 includes evidence chain"
  require_match "$WORK_ID" "$WORK_FU1_PACKET" "work WS-FU1 references current work id"
  require_match "$ORIGIN_WORK_ID" "$WORK_FU1_PACKET" "work WS-FU1 references origin work id"
  require_match 'chief-brief\.md' "$WORK_FU1_PACKET" "work WS-FU1 links chief brief"
  require_match 'execution-plan\.md' "$WORK_FU1_PACKET" "work WS-FU1 links execution plan"
  require_match 'dashboard-status-update\.md' "$WORK_FU1_PACKET" "work WS-FU1 links dashboard evidence"
  require_match '사용자 승인 SLA' "$WORK_FU1_PACKET" "work WS-FU1 includes user approval SLA"
  require_match '대체 채널' "$WORK_FU1_PACKET" "work WS-FU1 includes fallback channel"
  require_match 'P1' "$WORK_FU1_PACKET" "work WS-FU1 includes P1 SLA target"
  require_match 'P2' "$WORK_FU1_PACKET" "work WS-FU1 includes P2 SLA target"
  require_match '\| status \| `completed` \|' "$WORK_SHARED_DASHBOARD" "current dashboard completed status"
  require_match 'DoD 판정' "$WORK_SHARED_REVIEW" "work review packet includes dod verdict"
  require_match '승인/반려 분기' "$WORK_SHARED_REVIEW" "work review packet includes approval/reject branch"
  require_match '역할별 실행 근거' "$WORK_SHARED_REVIEW" "work review packet includes owner evidence"
  require_match '필수 필드' "$WORK_SHARED_REVIEW" "work review packet includes required structured field policy"
  require_match 'transitionKey' "$WORK_SHARED_REVIEW" "work review packet includes transitionKey trace"
  require_match 'isCompletedTaskStatus' "$WORK_SHARED_DASHBOARD" "work dashboard status maps completed helper"
  require_match 'isCycleCompleted' "$WORK_SHARED_DASHBOARD" "work dashboard status maps cycle completion"
  require_match 'chief -> lead -> member' "$WORK_BREAKDOWN" "work breakdown includes chain of command"
  require_match 'Workstream 위임 표 \(Owner 고정\)' "$WORK_BREAKDOWN" "work breakdown includes owner-fixed table"
  require_match 'WS-FU1.*`data-analyst`' "$WORK_BREAKDOWN" "work breakdown includes WS-FU1 owner"
  require_match 'WS-FU2.*`implementation-engineer`' "$WORK_BREAKDOWN" "work breakdown includes WS-FU2 owner"
  require_match 'WS-FU3.*`implementation-engineer`, `data-analyst`' "$WORK_BREAKDOWN" "work breakdown includes WS-FU3 owner"
  require_match '파일 잠금 전략 \(동일 파일 동시 수정 금지\)' "$WORK_BREAKDOWN" "work breakdown includes lock strategy"
  require_match 'Lock-1' "$WORK_BREAKDOWN" "work breakdown includes lock-1"
  require_match 'Lock-2' "$WORK_BREAKDOWN" "work breakdown includes lock-2"
  require_match 'Lock-3' "$WORK_BREAKDOWN" "work breakdown includes lock-3"
  require_match 'Lock-4' "$WORK_BREAKDOWN" "work breakdown includes lock-4"
  require_match '실행 순서 선언' "$WORK_BREAKDOWN" "work breakdown includes execution order"
  require_match 'chief -> lead -> member' "$WORK_MEMBER_HANDOFF" "work member handoff includes chain of command"
  require_match 'WS-FU1' "$WORK_MEMBER_HANDOFF" "work member handoff includes WS-FU1 scope"
  require_match 'WS-FU2' "$WORK_MEMBER_HANDOFF" "work member handoff includes WS-FU2 scope"
  require_match 'WS-FU3' "$WORK_MEMBER_HANDOFF" "work member handoff includes WS-FU3 scope"
  require_match '검증 명령' "$WORK_VERIFICATION_PLAN" "work verification plan includes verification command section"
  require_match 'verify-work-breakdown\.sh' "$WORK_VERIFICATION_PLAN" "work verification plan includes work-breakdown verifier"
  require_match 'verify-work-member-evidence\.sh' "$WORK_VERIFICATION_PLAN" "work verification plan includes member-evidence verifier"
  require_match 'verify-followup-dod\.sh' "$WORK_VERIFICATION_PLAN" "work verification plan includes follow-up verifier"
  if ! rg -n 'WS-FU1|WS-FU2' "$WORK_EXECUTION_REPORT" >/dev/null; then
    echo "[FAIL] work execution report includes FU1 or FU2 scope not matched in $WORK_EXECUTION_REPORT" >&2
    exit 1
  fi
  echo "[PASS] work execution report includes FU1 or FU2 scope"
  require_match 'WS-FU3' "$WORK_EXECUTION_REPORT" "work execution report includes WS-FU3 scope"
  require_match 'verify-followup-dod\.sh' "$WORK_VERIFICATION_LOG" "work verification log includes follow-up verifier"
  require_match 'verify-work-breakdown\.sh' "$WORK_VERIFICATION_LOG" "work verification log includes work-breakdown verifier"
  require_match 'verify-work-member-evidence\.sh' "$WORK_VERIFICATION_LOG" "work verification log includes member-evidence verifier"
fi
if [[ "$STAGE" == "review" || "$STAGE" == "compound" ]]; then
  require_match 'DoD 판정' "$REVIEW_REPORT" "current review includes dod verdict"
  require_match '^- title: `.+`$' "$REVIEW_REPORT" "review title metadata"
  require_match "$WORK_ID" "$REVIEW_REPORT" "review references current work id"
  require_match "$ORIGIN_WORK_ID" "$REVIEW_REPORT" "review references origin work id"
  require_match 'stage: `REVIEW`' "$REVIEW_REPORT" "review stage metadata"
  require_match '\[x\] Chief brief가 작성/확정되었다\.' "$REVIEW_REPORT" "review dod chief brief"
  require_match '\[x\] Lead/Member 실행 결과가 리뷰 완료되었다\.' "$REVIEW_REPORT" "review dod execution completion"
  require_match '\[x\] CEO 대시보드에 완료 상태가 반영되었다\.' "$REVIEW_REPORT" "review dod dashboard completion"
  require_match 'chief -> lead -> member' "$REVIEW_REPORT" "review chain of command trace"
  require_match 'chief-brief\.md' "$REVIEW_REPORT" "review links chief brief evidence"
  require_match 'work-breakdown\.md' "$REVIEW_REPORT" "review links work breakdown evidence"
  require_match 'lead-member-execution\.md' "$REVIEW_REPORT" "review links lead-member execution evidence"
  require_match 'lead-member-review\.md' "$REVIEW_REPORT" "review links lead-member review evidence"
  require_match 'cycle-end-request-packet\.md' "$REVIEW_REPORT" "review links cycle-end request evidence"
  require_match 'verification-log\.md' "$REVIEW_REPORT" "review links verification evidence"
  require_match 'dashboard-status-update\.md' "$REVIEW_REPORT" "review links dashboard evidence"
  require_match 'runtime-stage\.ts' "$REVIEW_REPORT" "review links runtime stage source evidence"
  require_match 'dashboard\.tsx' "$REVIEW_REPORT" "review links dashboard source evidence"
  require_match '실행/검증 명령' "$REVIEW_REPORT" "review includes execution/verification commands"
  require_match '승인 판단' "$REVIEW_REPORT" "review includes approval decision section"
  require_match 'WORK -> REVIEW' "$REVIEW_REPORT" "review includes work to review gate decision"
  require_match '회귀' "$REVIEW_REPORT" "review includes regression assessment"
  require_match '리스크' "$REVIEW_REPORT" "review includes risk assessment"
  require_match '교차 검토' "$REVIEW_REPORT" "review includes cross-review evidence"
  require_match 'Lead 리뷰 결론' "$REVIEW_REPORT" "review includes lead verdict"
  require_match 'governed 전결 기준' "$REVIEW_REPORT" "review includes governed approval policy reference"
  require_match 'REVIEW -> COMPOUND' "$REVIEW_REPORT" "review includes review to compound gate decision"
  require_match 'COMPOUND -> CYCLE_END' "$REVIEW_REPORT" "review includes compound to cycle-end gate decision"
  require_match '사용자 승인' "$REVIEW_REPORT" "review includes user approval dependency"
  require_match "$WORK_ID" "$RISK_REGISTER" "risk register references current work id"
  require_match "$ORIGIN_WORK_ID" "$RISK_REGISTER" "risk register references origin work id"
  require_match 'stage: `REVIEW`' "$RISK_REGISTER" "risk register stage metadata"
  require_match '\| Risk ID \|' "$RISK_REGISTER" "risk register includes table header"
  require_match '\| Risk ID \| 수준 \| 설명 \| 근거 \| 대응 계획 \| Owner \| 상태 \|' "$RISK_REGISTER" "risk register includes governance columns"
  require_match '리스크 목록' "$RISK_REGISTER" "risk register includes risk list section"
  require_match '총평' "$RISK_REGISTER" "risk register includes summary section"
  risk_row_count="$(rg -c '^\| R-' "$RISK_REGISTER" || true)"
  if [[ "${risk_row_count:-0}" -lt 1 ]]; then
    echo "[FAIL] risk register must include at least one risk row in $RISK_REGISTER" >&2
    exit 1
  fi
  echo "[PASS] risk register includes at least one risk row"
  if ! rg -n '\|\s*(open|monitoring)\s*\|' "$RISK_REGISTER" >/dev/null; then
    echo "[FAIL] risk register must include at least one unresolved risk state (open|monitoring) in $RISK_REGISTER" >&2
    exit 1
  fi
  echo "[PASS] risk register includes unresolved risk state"
  if ! rg -n '\|\s*(mitigated|closed)\s*\|' "$RISK_REGISTER" >/dev/null; then
    echo "[FAIL] risk register must include at least one mitigated risk state (mitigated|closed) in $RISK_REGISTER" >&2
    exit 1
  fi
  echo "[PASS] risk register includes mitigated risk state"
fi
if [[ "$STAGE" == "compound" ]]; then
  require_match '결론: `승인' "$COMPOUND_DIR/final-integration.md" "compound approval verdict"
  require_match '\[x\] Chief brief가 작성/확정되었다\.' "$COMPOUND_DIR/final-integration.md" "compound dod chief brief"
  require_match '\[x\] Lead/Member 실행 결과가 리뷰 완료되었다\.' "$COMPOUND_DIR/final-integration.md" "compound dod review completion"
  require_match '\[x\] CEO 대시보드에 완료 상태가 반영되었다\.' "$COMPOUND_DIR/final-integration.md" "compound dod dashboard completion"
fi
require_match 'DoD 판정' "$ORIGIN_REVIEW" "origin review includes dod verdict"
require_match 'DoD 판정' "$ORIGIN_LEAD_MEMBER_REVIEW" "origin lead-member review includes dod verdict"
require_match '\| status \| `completed` \|' "$ORIGIN_DASHBOARD" "origin dashboard completed status"
require_match 'isCompletedTaskStatus' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime completed status helper"
require_match 'normalizeTransitionKey' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime transition key normalizer"
require_match 'parseTransitionKey' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime transition key parser"
require_match 'extractTransitionKeyFromReason' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime transition extractor"
require_match 'resolveTransitionFromEventFields' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime structured transition resolver"
require_match 'hasRequiredTransitionEventFields' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime structured transition required-field guard"
require_match 'requiresUserApproval' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime structured transition approval field policy"
require_match 'requires_user_approval' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime structured transition snake_case approval field policy"
require_match 'typeof value === "number"' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime approval flag parser supports numeric values"
require_match 'normalized === "on"' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime approval flag parser supports on token"
require_match 'normalized === "off"' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime approval flag parser supports off token"
require_match 'normalized === "t"' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime approval flag parser supports t token"
require_match 'normalized === "f"' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime approval flag parser supports f token"
require_match 'fromStage\?: string' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event fromStage field"
require_match 'toStage\?: string' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event toStage field"
require_match 'transitionKey\?: string' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event transitionKey field"
require_match 'requiresUserApproval\?: boolean' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event requiresUserApproval field"
require_match 'from_stage\?: string' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event from_stage field"
require_match 'to_stage\?: string' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event to_stage field"
require_match 'transition_key\?: string' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event transition_key field"
require_match 'requires_user_approval\?: boolean' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-types.ts" "runtime event requires_user_approval field"
require_match 'isCycleCompleted' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard completion predicate"
require_match 'resolveBlockedTransition' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard blocked transition resolver"
require_match 'resolveBlockedRequiresUserApproval' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard blocked approval resolver"
require_match 'hasRequiredTransitionEventFields' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard required-field guard usage"
require_match 'requireApprovalFlag: true' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard requires approval flag for structured blocked transition"
require_match 'explicitFlag !== null' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard explicit approval flag precedence"
require_match 'return explicitFlag;' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard explicit approval flag passthrough"
require_match 'item.requiresUserApproval === false' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard preserves explicit false approval flag"
require_match 'return !!\(item.transitionKey \|\| \(item.fromStage && item.toStage\)\);' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard explicit false requires structured evidence"
require_match 'typeof value === "number"' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard approval flag parser supports numeric values"
require_match 'normalized === "on"' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard approval flag parser supports on token"
require_match 'normalized === "off"' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard approval flag parser supports off token"
require_match 'normalized === "t"' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard approval flag parser supports t token"
require_match 'normalized === "f"' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard approval flag parser supports f token"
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
