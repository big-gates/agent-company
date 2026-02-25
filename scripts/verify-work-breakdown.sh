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
usage: verify-work-breakdown.sh --work-id <id> --origin-work-id <id> --output-dir <path>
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
WS_FU2_STEP3_PATTERN='^3\. WS-FU2 COMPOUND 검증 게이트 선적용 \+ Dashboard 완료 상태/회귀 검증$'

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

TARGET_FILE="$OUTPUT_DIR/work-breakdown.md"
PLAN_GLOB_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan"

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

extract_backticked_path() {
  local pattern="$1"
  local target="$2"
  local label="$3"
  local line
  local extracted

  line="$(rg -n "$pattern" "$target" | head -n 1 || true)"
  if [[ -z "$line" ]]; then
    echo "[FAIL] $label line not found in $target" >&2
    exit 1
  fi

  extracted="$(printf '%s\n' "$line" | sed -E 's/^[0-9]+:.*`([^`]+)`.*$/\1/')"
  if [[ -z "$extracted" || "$extracted" == "$line" ]]; then
    echo "[FAIL] $label path extraction failed from: $line" >&2
    exit 1
  fi

  echo "$extracted"
}

require_plan_reference_path() {
  local path="$1"
  local expected_suffix="$2"
  local label="$3"
  local expected_prefix="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan/"

  if [[ "$path" != "$expected_prefix"*"/$expected_suffix" ]]; then
    echo "[FAIL] $label path is out of expected plan scope: $path" >&2
    exit 1
  fi

  require_file "$path" "$label exists"
}

first_match_line() {
  local pattern="$1"
  local target="$2"
  local line_number
  line_number="$(rg -n "$pattern" "$target" | head -n 1 | cut -d: -f1 || true)"
  if [[ -z "$line_number" ]]; then
    echo ""
    return 1
  fi
  echo "$line_number"
}

require_order() {
  local first_pattern="$1"
  local second_pattern="$2"
  local target="$3"
  local label="$4"

  local first_line=""
  local second_line=""
  first_line="$(first_match_line "$first_pattern" "$target" || true)"
  second_line="$(first_match_line "$second_pattern" "$target" || true)"

  if [[ -z "$first_line" || -z "$second_line" ]]; then
    echo "[FAIL] $label lines not found in $target" >&2
    exit 1
  fi

  if (( first_line >= second_line )); then
    echo "[FAIL] $label order mismatch in $target (line $first_line >= line $second_line)" >&2
    exit 1
  fi
  echo "[PASS] $label"
}

require_lock_spec() {
  local lock_number="$1"
  local target_pattern="$2"
  local owner_pattern="$3"
  local label="$4"
  local block
  local lock_header_pattern="^[0-9]+\\. Lock-${lock_number}:"

  block="$(
    awk -v lock_header_pattern="$lock_header_pattern" '
      $0 ~ lock_header_pattern {
        capture=1
      }
      capture {
        if ($0 ~ /^[0-9]+\. Lock-[0-9]+:/ && $0 !~ lock_header_pattern) {
          exit
        }
        print
      }
    ' "$TARGET_FILE"
  )"

  if [[ -z "$block" ]]; then
    echo "[FAIL] $label lock block not found in $TARGET_FILE" >&2
    exit 1
  fi

  if ! printf '%s\n' "$block" | rg -n "$target_pattern" >/dev/null; then
    echo "[FAIL] $label target not matched in Lock-${lock_number} block" >&2
    exit 1
  fi
  if ! printf '%s\n' "$block" | rg -n "$owner_pattern" >/dev/null; then
    echo "[FAIL] $label owner not matched in Lock-${lock_number} block" >&2
    exit 1
  fi

  echo "[PASS] $label"
}

require_file "$TARGET_FILE" "work breakdown exists"
if [[ ! -d "$PLAN_GLOB_DIR" ]]; then
  echo "[FAIL] plan directory missing: $PLAN_GLOB_DIR" >&2
  exit 1
fi
echo "[PASS] plan directory exists"

require_match "$WORK_ID" "$TARGET_FILE" "work breakdown references current work id"
require_match "$ORIGIN_WORK_ID" "$TARGET_FILE" "work breakdown references origin work id"
require_match '`chief -> lead -> member`' "$TARGET_FILE" "work breakdown chain of command"
require_match 'Workstream 위임 표 \(Owner 고정\)' "$TARGET_FILE" "work breakdown owner-fixed table section"
require_match 'WS-FU2 COMPOUND 검증 게이트 선적용 \+ Dashboard 완료 상태/회귀 검증' "$TARGET_FILE" "WS-FU2 workstream title matches plan intent"
require_match 'WS-FU1.*`data-analyst`' "$TARGET_FILE" "WS-FU1 owner matches plan"
require_match 'WS-FU2.*`implementation-engineer`' "$TARGET_FILE" "WS-FU2 owner matches plan"
require_match 'WS-FU2.*lead-member-execution\.md.*verification-log\.md' "$TARGET_FILE" "WS-FU2 deliverables match plan"
require_match 'WS-FU2.*`delivery-lead`' "$TARGET_FILE" "WS-FU2 reviewer matches plan"
require_match 'WS-FU3.*`implementation-engineer`, `data-analyst`' "$TARGET_FILE" "WS-FU3 owner matches plan"
require_match 'WS-FU3.*lead-member-review\.md.*dashboard-status-update\.md' "$TARGET_FILE" "WS-FU3 deliverables match plan"
require_match 'WS-FU3.*`strategy-chief`' "$TARGET_FILE" "WS-FU3 reviewer matches plan"
require_match '파일 잠금 전략 \(동일 파일 동시 수정 금지\)' "$TARGET_FILE" "work breakdown lock strategy section"
require_match 'Lock-1' "$TARGET_FILE" "work breakdown lock strategy item 1"
require_match 'Lock-2' "$TARGET_FILE" "work breakdown lock strategy item 2"
require_match 'Lock-3' "$TARGET_FILE" "work breakdown lock strategy item 3"
require_match 'Lock-4' "$TARGET_FILE" "work breakdown lock strategy item 4"
require_lock_spec '1' 'Lock-1: `scripts/verify-work-breakdown\.sh`' 'owner: `implementation-engineer`' "lock-1 target/owner"
require_lock_spec '2' 'Lock-2: `cycle-end-request-packet\.md`' 'owner: `data-analyst`' "lock-2 target/owner"
require_lock_spec '3' 'Lock-3: `dashboard-status-update\.md`, `verification-log\.md`' 'owner: `implementation-engineer`' "lock-3 target/owner"
require_lock_spec '4' 'Lock-4: `lead-member-review\.md`, `lead-member-execution\.md`' 'owner: `delivery-lead`' "lock-4 target/owner"
require_match '실행 순서 선언' "$TARGET_FILE" "work breakdown execution order section"
require_match '^1\. chief 기준선 문서 재확인' "$TARGET_FILE" "work breakdown execution order step 1"
require_match '^2\. WS-FU1 산출물 작성' "$TARGET_FILE" "work breakdown execution order step 2"
require_match "$WS_FU2_STEP3_PATTERN" "$TARGET_FILE" "work breakdown execution order step 3"
require_match '^4\. WS-FU3 리뷰 완료/위임 근거 패킷 통합' "$TARGET_FILE" "work breakdown execution order step 4"
require_match '^5\. lead 최종 통합 및 WORK 완료 판정' "$TARGET_FILE" "work breakdown execution order step 5"
require_match '기준선 문서 경로' "$TARGET_FILE" "work breakdown baseline document path section"
require_match ".agentCompany/work/$WORK_ID/plan/.*/chief-brief\\.md" "$TARGET_FILE" "work breakdown references chief brief path"
require_match ".agentCompany/work/$WORK_ID/plan/.*/execution-plan\\.md" "$TARGET_FILE" "work breakdown references execution plan path"

CHIEF_BRIEF_PATH="$(extract_backticked_path ".agentCompany/work/$WORK_ID/plan/.*/chief-brief\\.md" "$TARGET_FILE" "work breakdown chief brief path")"
EXECUTION_PLAN_PATH="$(extract_backticked_path ".agentCompany/work/$WORK_ID/plan/.*/execution-plan\\.md" "$TARGET_FILE" "work breakdown execution plan path")"
require_plan_reference_path "$CHIEF_BRIEF_PATH" "chief-brief.md" "chief brief reference"
require_plan_reference_path "$EXECUTION_PLAN_PATH" "execution-plan.md" "execution plan reference"
require_match '\| Status \| `approved` \|' "$CHIEF_BRIEF_PATH" "chief brief approved status"
require_match '\| Work ID \| `'"$WORK_ID"'` \|' "$EXECUTION_PLAN_PATH" "execution plan references current work id"
require_match '\| Origin Work ID \| `'"$ORIGIN_WORK_ID"'` \|' "$EXECUTION_PLAN_PATH" "execution plan references origin work id"
require_match 'WS-FU2.*`implementation-engineer`' "$EXECUTION_PLAN_PATH" "execution plan WS-FU2 owner matches breakdown"
require_match 'WS-FU2.*lead-member-execution\.md.*verification-log\.md' "$EXECUTION_PLAN_PATH" "execution plan WS-FU2 deliverables match breakdown"
require_match 'WS-FU3.*`implementation-engineer`, `data-analyst`' "$EXECUTION_PLAN_PATH" "execution plan WS-FU3 owner matches breakdown"
require_match 'WS-FU3.*lead-member-review\.md.*dashboard-status-update\.md' "$EXECUTION_PLAN_PATH" "execution plan WS-FU3 deliverables match breakdown"
require_order '^1\. chief 기준선 문서 재확인' '^2\. WS-FU1 산출물 작성' "$TARGET_FILE" "execution order step1->step2"
require_order '^2\. WS-FU1 산출물 작성' "$WS_FU2_STEP3_PATTERN" "$TARGET_FILE" "execution order step2->step3"
require_order "$WS_FU2_STEP3_PATTERN" '^4\. WS-FU3 리뷰 완료/위임 근거 패킷 통합' "$TARGET_FILE" "execution order step3->step4"
require_order '^4\. WS-FU3 리뷰 완료/위임 근거 패킷 통합' '^5\. lead 최종 통합 및 WORK 완료 판정' "$TARGET_FILE" "execution order step4->step5"
require_order ".agentCompany/work/$WORK_ID/plan/.*/chief-brief\\.md" ".agentCompany/work/$WORK_ID/plan/.*/execution-plan\\.md" "$TARGET_FILE" "baseline document order chief-brief->execution-plan"
require_order '^.*Lock-1:' '^.*Lock-2:' "$TARGET_FILE" "lock strategy order lock1->lock2"
require_order '^.*Lock-2:' '^.*Lock-3:' "$TARGET_FILE" "lock strategy order lock2->lock3"
require_order '^.*Lock-3:' '^.*Lock-4:' "$TARGET_FILE" "lock strategy order lock3->lock4"
require_order 'WS-FU1' 'WS-FU2' "$TARGET_FILE" "workstream order WS-FU1->WS-FU2"
require_order 'WS-FU2' 'WS-FU3' "$TARGET_FILE" "workstream order WS-FU2->WS-FU3"

echo "[DONE] work breakdown verification passed"
