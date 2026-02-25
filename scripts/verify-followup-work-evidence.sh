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
usage: verify-followup-work-evidence.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--lead-id <id>] [--plan-id <id>] [--require-source-change-evidence]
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
PLAN_ID="edb25086-ac9a-4638-8ab8-6108098c3998"
REQUIRE_SOURCE_CHANGE_EVIDENCE="false"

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
    --require-source-change-evidence)
      REQUIRE_SOURCE_CHANGE_EVIDENCE="true"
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

collect_backtick_paths_in_source_change_section() {
  local target="$1"
  awk '
    /^## 프로젝트 소스 변경 파일/ {in_section=1; next}
    /^## / && in_section {exit}
    in_section {
      line=$0
      while (match(line, /`[^`]+`/)) {
        token=substr(line, RSTART + 1, RLENGTH - 2)
        print token
        line=substr(line, RSTART + RLENGTH)
      }
    }
  ' "$target"
}

collect_backtick_paths_in_evidence_chain_section() {
  local target="$1"
  awk '
    /^## origin\/current 증빙 링크 체인/ {in_section=1; next}
    /^## / && in_section {exit}
    in_section {
      line=$0
      while (match(line, /`[^`]+`/)) {
        token=substr(line, RSTART + 1, RLENGTH - 2)
        if (token ~ /^\// || token ~ /^[-_.\/[:alnum:]]+\.[[:alnum:]]+$/) {
          print token
        }
        line=substr(line, RSTART + RLENGTH)
      }
    }
  ' "$target"
}

require_source_change_evidence() {
  local execution_file="$1"
  local source_path=""
  local resolved_path=""
  local count=0

  require_match '^## 프로젝트 소스 변경 파일' "$execution_file" "member execution includes source-change section"

  while IFS= read -r source_path; do
    [[ -z "$source_path" ]] && continue
    [[ "$source_path" == --* ]] && continue
    [[ "$source_path" == \#* ]] && continue

    case "$source_path" in
      .agentCompany/*|*/.agentCompany/*)
        echo "[FAIL] source-change evidence must not point to .agentCompany path: $source_path" >&2
        exit 1
        ;;
    esac

    if [[ "$source_path" == /* ]]; then
      resolved_path="$source_path"
    else
      resolved_path="$ROOT_DIR/$source_path"
    fi

    if [[ ! -f "$resolved_path" ]]; then
      echo "[FAIL] source-change evidence file missing: $source_path (resolved: $resolved_path)" >&2
      exit 1
    fi
    count=$((count + 1))
  done < <(collect_backtick_paths_in_source_change_section "$execution_file")

  if (( count < 1 )); then
    echo "[FAIL] source-change evidence requires at least one file path in $execution_file" >&2
    exit 1
  fi

  echo "[PASS] source-change evidence includes $count file path(s)"
}

require_evidence_chain_paths_exist() {
  local execution_file="$1"
  local evidence_path=""
  local resolved_path=""
  local count=0

  require_match '^## origin/current 증빙 링크 체인' "$execution_file" "member execution includes evidence-chain section"

  while IFS= read -r evidence_path; do
    [[ -z "$evidence_path" ]] && continue

    if [[ "$evidence_path" == /* ]]; then
      resolved_path="$evidence_path"
    else
      resolved_path="$ROOT_DIR/$evidence_path"
    fi

    if [[ ! -f "$resolved_path" ]]; then
      echo "[FAIL] evidence-chain file missing: $evidence_path (resolved: $resolved_path)" >&2
      exit 1
    fi
    count=$((count + 1))
  done < <(collect_backtick_paths_in_evidence_chain_section "$execution_file")

  if (( count < 3 )); then
    echo "[FAIL] evidence-chain requires at least 3 file paths in $execution_file" >&2
    exit 1
  fi

  echo "[PASS] evidence-chain file paths verified: $count"
}

PLAN_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan/$PLAN_ID"
CURRENT_WORK_LEAD_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/work/$LEAD_ID"
ORIGIN_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/review/$LEAD_ID/review-report.md"
ORIGIN_WORK_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/lead-member-review.md"
ORIGIN_DASHBOARD="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/dashboard-status-update.md"
MEMBER_EXECUTION="$OUTPUT_DIR/lead-member-execution.md"
MEMBER_VERIFICATION_LOG="$OUTPUT_DIR/verification-log.md"
RUNTIME_STAGE_MODEL="$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts"
DASHBOARD_ROUTE="$ROOT_DIR/web/src/app/routes/dashboard.tsx"

require_file "$PLAN_DIR/chief-brief.md" "plan chief-brief exists"
require_file "$PLAN_DIR/execution-plan.md" "plan execution-plan exists"
require_file "$CURRENT_WORK_LEAD_DIR/lead-member-execution.md" "current lead-member execution exists"
require_file "$CURRENT_WORK_LEAD_DIR/verification-log.md" "current lead verification log exists"
require_file "$ORIGIN_REVIEW" "origin review report exists"
require_file "$ORIGIN_WORK_REVIEW" "origin lead/member review exists"
require_file "$ORIGIN_DASHBOARD" "origin dashboard status exists"
require_file "$MEMBER_EXECUTION" "member execution report exists"
require_file "$MEMBER_VERIFICATION_LOG" "member verification log exists"
require_file "$RUNTIME_STAGE_MODEL" "runtime stage model exists"
require_file "$DASHBOARD_ROUTE" "dashboard route exists"

require_match '\| Status \| `approved` \|' "$PLAN_DIR/chief-brief.md" "chief brief approved status"
require_match 'WS-FU3' "$PLAN_DIR/execution-plan.md" "execution plan includes WS-FU3"
require_match 'stage: `REVIEW`' "$ORIGIN_REVIEW" "origin review stage metadata"
require_match 'DoD 판정' "$ORIGIN_REVIEW" "origin review includes dod verdict"
require_match 'stage: `WORK`' "$ORIGIN_WORK_REVIEW" "origin work review stage metadata"
require_match '\| status \| `completed` \|' "$ORIGIN_DASHBOARD" "origin dashboard completed status"
require_match 'isCompletedTaskStatus' "$RUNTIME_STAGE_MODEL" "runtime completed status helper"
require_match 'isCycleCompleted' "$DASHBOARD_ROUTE" "dashboard cycle completion helper"

require_match 'WS-FU3' "$MEMBER_EXECUTION" "member execution includes WS-FU3 scope"
if rg -n 'WS-FU1|WS-FU2' "$MEMBER_EXECUTION" >/dev/null; then
  echo "[FAIL] member execution report must stay in WS-FU3 scope: $MEMBER_EXECUTION" >&2
  exit 1
fi
echo "[PASS] member execution report is limited to WS-FU3 scope"
require_match "$WORK_ID" "$MEMBER_EXECUTION" "member execution references current work id"
require_match "$ORIGIN_WORK_ID" "$MEMBER_EXECUTION" "member execution references origin work id"
require_match 'chief-brief\.md' "$MEMBER_EXECUTION" "member execution links current chief brief"
require_match 'execution-plan\.md' "$MEMBER_EXECUTION" "member execution links current execution plan"
require_match 'review-report\.md' "$MEMBER_EXECUTION" "member execution links origin review"
require_match 'lead-member-review\.md' "$MEMBER_EXECUTION" "member execution links origin work review"
require_match 'dashboard-status-update\.md' "$MEMBER_EXECUTION" "member execution links origin dashboard"
require_evidence_chain_paths_exist "$MEMBER_EXECUTION"
require_match 'isCompletedTaskStatus' "$MEMBER_EXECUTION" "member execution references completed helper"
require_match 'isCycleCompleted' "$MEMBER_EXECUTION" "member execution references cycle completion helper"
require_match '정합성 판정: `OK`' "$MEMBER_EXECUTION" "member execution contains OK verdict"

if [[ "$REQUIRE_SOURCE_CHANGE_EVIDENCE" == "true" ]]; then
  require_source_change_evidence "$MEMBER_EXECUTION"
fi

require_match 'verify-followup-work-evidence\.sh' "$MEMBER_VERIFICATION_LOG" "member verification log includes evidence verifier"
require_match 'cargo test code_change_only_directive_validation' "$MEMBER_VERIFICATION_LOG" "member verification log includes regression test command"

echo "[DONE] follow-up work evidence verification passed"
