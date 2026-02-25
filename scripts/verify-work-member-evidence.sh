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
usage: verify-work-member-evidence.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--lead-id <id>] [--plan-id <id>] [--role <any|data-analyst|implementation-engineer>] [--require-source-change-evidence] [--require-git-source-change] [--skip-typecheck]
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
ROLE="any"
REQUIRE_SOURCE_CHANGE_EVIDENCE="false"
REQUIRE_GIT_SOURCE_CHANGE="false"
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
    --require-source-change-evidence)
      REQUIRE_SOURCE_CHANGE_EVIDENCE="true"
      shift
      ;;
    --require-git-source-change)
      REQUIRE_GIT_SOURCE_CHANGE="true"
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

collect_backtick_paths_in_source_change_section() {
  local target="$1"
  awk '
    /^## 프로젝트 소스 변경 파일/ {in_section=1; next}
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

is_git_modified_path() {
  local absolute_path="$1"
  local relative_path=""

  if [[ "$absolute_path" != "$ROOT_DIR/"* ]]; then
    return 1
  fi

  relative_path="${absolute_path#$ROOT_DIR/}"
  [[ -n "$(git -C "$ROOT_DIR" status --short -- "$relative_path")" ]]
}

require_source_change_evidence() {
  local execution_file="$1"
  local source_path=""
  local resolved_path=""
  local count=0
  local changed_count=0

  require_match '^## 프로젝트 소스 변경 파일' "$execution_file" "execution includes source-change section"

  while IFS= read -r source_path; do
    [[ -z "$source_path" ]] && continue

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

    if [[ "$REQUIRE_GIT_SOURCE_CHANGE" == "true" ]] && is_git_modified_path "$resolved_path"; then
      changed_count=$((changed_count + 1))
    fi

    count=$((count + 1))
  done < <(collect_backtick_paths_in_source_change_section "$execution_file")

  if (( count < 1 )); then
    echo "[FAIL] source-change evidence requires at least one file path in $execution_file" >&2
    exit 1
  fi

  echo "[PASS] source-change evidence includes $count file path(s)"

  if [[ "$REQUIRE_GIT_SOURCE_CHANGE" == "true" ]]; then
    if (( changed_count < 1 )); then
      echo "[FAIL] source-change evidence requires at least one git-modified file path in $execution_file" >&2
      exit 1
    fi
    echo "[PASS] source-change evidence includes $changed_count git-modified file path(s)"
  fi
}

require_member_packet_evidence() {
  local packet_file="$1"
  local label_prefix="$2"

  require_match '승인 요청 체크리스트' "$packet_file" "$label_prefix packet includes approval checklist"
  require_match '증빙 링크 체인' "$packet_file" "$label_prefix packet includes evidence chain"
  require_match "$WORK_ID" "$packet_file" "$label_prefix packet references current work id"
  require_match "$ORIGIN_WORK_ID" "$packet_file" "$label_prefix packet references origin work id"
  require_match 'REVIEW -> COMPOUND' "$packet_file" "$label_prefix packet includes governed review gate"
  require_match 'COMPOUND -> CYCLE_END' "$packet_file" "$label_prefix packet includes governed cycle-end gate"
  require_match '사용자 승인 SLA' "$packet_file" "$label_prefix packet includes user approval SLA"
  require_match '대체 채널' "$packet_file" "$label_prefix packet includes fallback channel"
}

PLAN_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan/$PLAN_ID"
ORIGIN_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/review/$LEAD_ID/review-report.md"
ORIGIN_MEMBER_REVIEW="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/lead-member-review.md"
ORIGIN_DASHBOARD="$WORKSPACE_HOST_ROOT/.agentCompany/work/$ORIGIN_WORK_ID/work/$LEAD_ID/dashboard-status-update.md"
MEMBER_PACKET="$OUTPUT_DIR/cycle-end-request-packet.md"
MEMBER_REVIEW="$OUTPUT_DIR/lead-member-review.md"
MEMBER_EXECUTION="$OUTPUT_DIR/lead-member-execution.md"
MEMBER_DASHBOARD="$OUTPUT_DIR/dashboard-status-update.md"
MEMBER_VERIFICATION_LOG="$OUTPUT_DIR/verification-log.md"

require_file "$PLAN_DIR/chief-brief.md" "plan chief-brief exists"
require_file "$PLAN_DIR/execution-plan.md" "plan execution-plan exists"
require_file "$ORIGIN_REVIEW" "origin review report exists"
require_file "$ORIGIN_MEMBER_REVIEW" "origin lead-member review exists"
require_file "$ORIGIN_DASHBOARD" "origin dashboard status exists"

require_file "$MEMBER_REVIEW" "member review note exists"
require_file "$MEMBER_EXECUTION" "member execution note exists"
require_file "$MEMBER_VERIFICATION_LOG" "member verification log exists"

case "$ROLE" in
  data-analyst)
    require_file "$MEMBER_PACKET" "data-analyst WS-FU1 packet exists"
    require_file "$MEMBER_DASHBOARD" "data-analyst dashboard update exists"
    ;;
  implementation-engineer)
    require_file "$MEMBER_DASHBOARD" "implementation-engineer dashboard update exists"
    ;;
  *)
    require_file "$MEMBER_PACKET" "member WS-FU1 packet exists"
    require_file "$MEMBER_DASHBOARD" "member dashboard update exists"
    ;;
esac

require_match '\| Status \| `approved` \|' "$PLAN_DIR/chief-brief.md" "chief approved status"
require_match '\| status \| `completed` \|' "$ORIGIN_DASHBOARD" "origin dashboard completed status"
require_match 'DoD 판정' "$ORIGIN_REVIEW" "origin review includes dod verdict"
require_match '필수 필드' "$MEMBER_REVIEW" "member review includes required-field policy"
require_match 'transitionKey' "$MEMBER_REVIEW" "member review includes transitionKey policy"
require_match 'requiresUserApproval' "$MEMBER_REVIEW" "member review includes approval field policy"

case "$ROLE" in
  data-analyst)
    require_member_packet_evidence "$MEMBER_PACKET" "data-analyst"
    require_match '\| status \| `completed` \|' "$MEMBER_DASHBOARD" "data-analyst dashboard completed status"
    require_match "$WORK_ID" "$MEMBER_DASHBOARD" "data-analyst dashboard references current work id"
    require_match "$ORIGIN_WORK_ID" "$MEMBER_DASHBOARD" "data-analyst dashboard references origin work id"
    require_match '증빙 링크 체인' "$MEMBER_DASHBOARD" "data-analyst dashboard includes evidence chain"
    require_match 'chief-brief\.md' "$MEMBER_DASHBOARD" "data-analyst dashboard links chief brief"
    require_match 'execution-plan\.md' "$MEMBER_DASHBOARD" "data-analyst dashboard links execution plan"
    require_match 'review-report\.md' "$MEMBER_DASHBOARD" "data-analyst dashboard links origin review"
    require_match 'isCompletedTaskStatus' "$MEMBER_DASHBOARD" "data-analyst dashboard references completed helper"
    require_match 'isCycleCompleted' "$MEMBER_DASHBOARD" "data-analyst dashboard references cycle completion helper"
    require_match 'WS-FU3' "$MEMBER_EXECUTION" "data-analyst execution report includes WS-FU3 scope"
    if rg -n 'WS-FU1|WS-FU2' "$MEMBER_EXECUTION" >/dev/null; then
      echo "[FAIL] data-analyst execution report must only include WS-FU3 scope in $MEMBER_EXECUTION" >&2
      exit 1
    fi
    echo "[PASS] data-analyst execution report is limited to WS-FU3 scope"
    ;;
  implementation-engineer)
    require_match '\| status \| `completed` \|' "$MEMBER_DASHBOARD" "implementation-engineer dashboard completed status"
    require_match "$WORK_ID" "$MEMBER_DASHBOARD" "implementation-engineer dashboard references current work id"
    require_match "$ORIGIN_WORK_ID" "$MEMBER_DASHBOARD" "implementation-engineer dashboard references origin work id"
    require_match 'isCompletedTaskStatus' "$MEMBER_DASHBOARD" "implementation-engineer dashboard references completed helper"
    require_match 'isCycleCompleted' "$MEMBER_DASHBOARD" "implementation-engineer dashboard references cycle completion helper"
    require_match 'WS-FU2' "$MEMBER_EXECUTION" "implementation-engineer execution report includes WS-FU2 scope"
    require_match 'WS-FU3' "$MEMBER_EXECUTION" "implementation-engineer execution report includes WS-FU3 scope"
    ;;
  *)
    require_member_packet_evidence "$MEMBER_PACKET" "member"
    require_match '\| status \| `completed` \|' "$MEMBER_DASHBOARD" "member dashboard completed status"
    require_match "$WORK_ID" "$MEMBER_DASHBOARD" "member dashboard references current work id"
    require_match "$ORIGIN_WORK_ID" "$MEMBER_DASHBOARD" "member dashboard references origin work id"
    require_match 'isCompletedTaskStatus' "$MEMBER_DASHBOARD" "member dashboard references completed helper"
    require_match 'isCycleCompleted' "$MEMBER_DASHBOARD" "member dashboard references cycle completion helper"
    if ! rg -n 'WS-FU1|WS-FU2' "$MEMBER_EXECUTION" >/dev/null; then
      echo "[FAIL] member execution report includes FU1 or FU2 scope not matched in $MEMBER_EXECUTION" >&2
      exit 1
    fi
    echo "[PASS] member execution report includes FU1 or FU2 scope"
    require_match 'WS-FU3' "$MEMBER_EXECUTION" "member execution report includes WS-FU3 scope"
    ;;
esac

if [[ "$REQUIRE_SOURCE_CHANGE_EVIDENCE" == "true" ]]; then
  require_source_change_evidence "$MEMBER_EXECUTION"
fi

require_match 'verify-(work-member-evidence|followup-dod)\.sh' "$MEMBER_VERIFICATION_LOG" "member verification log includes verifier command trace"
require_match 'isCompletedTaskStatus' "$ROOT_DIR/web/src/features/runtime-control/model/runtime-stage.ts" "runtime completed status helper"
require_match 'isCycleCompleted' "$ROOT_DIR/web/src/app/routes/dashboard.tsx" "dashboard completion predicate"

if [[ "$SKIP_TYPECHECK" != "true" ]]; then
  npm --prefix "$ROOT_DIR/web" run typecheck
  echo "[PASS] web typecheck"
else
  echo "[SKIP] web typecheck"
fi

echo "[DONE] work member evidence verification passed"
