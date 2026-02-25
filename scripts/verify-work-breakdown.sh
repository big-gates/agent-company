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
usage: verify-work-breakdown.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--plan-file <path>]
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
PLAN_FILE=""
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
    --plan-file)
      PLAN_FILE="${2:-}"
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

find_plan_file() {
  local plan_root="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan"
  if [[ ! -d "$plan_root" ]]; then
    return 1
  fi

  local matched_file=""
  local match_count=0
  while IFS= read -r candidate; do
    match_count=$((match_count + 1))
    if (( match_count == 1 )); then
      matched_file="$candidate"
    fi
  done < <(find "$plan_root" -mindepth 2 -maxdepth 2 -type f -name 'execution-plan.md' | sort)

  if (( match_count == 0 )); then
    return 1
  fi
  if (( match_count > 1 )); then
    echo "[FAIL] multiple execution-plan.md files found under $plan_root. use --plan-file to specify one." >&2
    exit 1
  fi

  echo "$matched_file"
}

TARGET_FILE="$OUTPUT_DIR/work-breakdown.md"

if [[ -z "$PLAN_FILE" ]]; then
  PLAN_FILE="$(find_plan_file || true)"
fi

if [[ -z "$PLAN_FILE" ]]; then
  echo "[FAIL] execution-plan.md not found for work id: $WORK_ID" >&2
  echo "       expected under: $WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan/*/execution-plan.md" >&2
  exit 1
fi

if [[ "$PLAN_FILE" != /* ]]; then
  PLAN_FILE="$ROOT_DIR/$PLAN_FILE"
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

normalize_inline_text() {
  local value="$1"
  printf '%s\n' "$value" | tr '\n' ' ' | sed -E 's/[[:space:]]+/ /g; s/^ //; s/ $//'
}

extract_workstream_row() {
  local target="$1"
  local workstream_id="$2"
  awk -v id="$workstream_id" '
    function trim(s) {
      gsub(/^[ \t]+|[ \t]+$/, "", s)
      return s
    }
    /^\|/ {
      n = split($0, cols, "|")
      if (n < 3) {
        next
      }
      first_col = trim(cols[2])
      if (first_col ~ "^" id "([[:space:]]|$)") {
        print $0
        exit
      }
    }
  ' "$target"
}

extract_table_column_from_row() {
  local row="$1"
  local column_number="$2"
  awk -F'|' -v col="$column_number" '
    function trim(s) {
      gsub(/^[ \t]+|[ \t]+$/, "", s)
      return s
    }
    {
      idx = col + 1
      if (idx > NF) {
        exit 1
      }
      print trim($idx)
    }
  ' <<<"$row"
}

require_token_in_text() {
  local token="$1"
  local text="$2"
  local label="$3"
  if [[ -z "$token" ]]; then
    return 0
  fi
  if ! printf '%s\n' "$text" | rg -F "$token" >/dev/null; then
    echo "[FAIL] $label missing token: $token" >&2
    exit 1
  fi
  echo "[PASS] $label token present: $token"
}

verify_workstream_alignment() {
  local workstream_id="$1"
  local plan_row
  local breakdown_row

  plan_row="$(extract_workstream_row "$PLAN_FILE" "$workstream_id" || true)"
  if [[ -z "$plan_row" ]]; then
    echo "[FAIL] plan row missing for $workstream_id in $PLAN_FILE" >&2
    exit 1
  fi

  breakdown_row="$(extract_workstream_row "$TARGET_FILE" "$workstream_id" || true)"
  if [[ -z "$breakdown_row" ]]; then
    echo "[FAIL] work breakdown row missing for $workstream_id in $TARGET_FILE" >&2
    exit 1
  fi

  local plan_workstream
  local plan_owner
  local breakdown_owner
  local plan_delegated_by
  local breakdown_delegated_by
  local plan_reviewer
  local breakdown_reviewer
  local plan_deliverable
  local breakdown_deliverable

  plan_workstream="$(extract_table_column_from_row "$plan_row" 1)"
  require_token_in_text "$workstream_id" "$plan_workstream" "$workstream_id plan row"
  echo "[PASS] $workstream_id row found in execution plan"

  plan_owner="$(extract_table_column_from_row "$plan_row" 2)"
  breakdown_owner="$(extract_table_column_from_row "$breakdown_row" 2)"
  if [[ "$(normalize_inline_text "$plan_owner")" != "$(normalize_inline_text "$breakdown_owner")" ]]; then
    echo "[FAIL] $workstream_id owner mismatch" >&2
    echo "       plan:      $plan_owner" >&2
    echo "       breakdown: $breakdown_owner" >&2
    exit 1
  fi
  echo "[PASS] $workstream_id owner matches execution plan"

  plan_delegated_by="$(extract_table_column_from_row "$plan_row" 3)"
  breakdown_delegated_by="$(extract_table_column_from_row "$breakdown_row" 3)"
  if [[ "$(normalize_inline_text "$plan_delegated_by")" != "$(normalize_inline_text "$breakdown_delegated_by")" ]]; then
    echo "[FAIL] $workstream_id delegated-by mismatch" >&2
    echo "       plan:      $plan_delegated_by" >&2
    echo "       breakdown: $breakdown_delegated_by" >&2
    exit 1
  fi
  echo "[PASS] $workstream_id delegated-by matches execution plan"

  plan_reviewer="$(extract_table_column_from_row "$plan_row" 6)"
  breakdown_reviewer="$(extract_table_column_from_row "$breakdown_row" 5)"
  if [[ "$(normalize_inline_text "$plan_reviewer")" != "$(normalize_inline_text "$breakdown_reviewer")" ]]; then
    echo "[FAIL] $workstream_id reviewer mismatch" >&2
    echo "       plan:      $plan_reviewer" >&2
    echo "       breakdown: $breakdown_reviewer" >&2
    exit 1
  fi
  echo "[PASS] $workstream_id reviewer matches execution plan"

  plan_deliverable="$(extract_table_column_from_row "$plan_row" 4)"
  breakdown_deliverable="$(extract_table_column_from_row "$breakdown_row" 4)"

  local deliverable_token_count=0
  while IFS= read -r deliverable_token; do
    [[ -z "$deliverable_token" ]] && continue
    deliverable_token_count=$((deliverable_token_count + 1))
    require_token_in_text "$deliverable_token" "$breakdown_deliverable" "$workstream_id deliverable"
  done < <(printf '%s\n' "$plan_deliverable" | rg -o '`[^`]+\.md`' || true)

  if (( deliverable_token_count == 0 )); then
    if [[ "$(normalize_inline_text "$plan_deliverable")" != "$(normalize_inline_text "$breakdown_deliverable")" ]]; then
      echo "[FAIL] $workstream_id deliverable mismatch" >&2
      echo "       plan:      $plan_deliverable" >&2
      echo "       breakdown: $breakdown_deliverable" >&2
      exit 1
    fi
    echo "[PASS] $workstream_id deliverable matches execution plan"
  fi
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
require_file "$PLAN_FILE" "execution plan exists"

require_match "$WORK_ID" "$TARGET_FILE" "work breakdown references current work id"
require_match "$ORIGIN_WORK_ID" "$TARGET_FILE" "work breakdown references origin work id"
require_match '`chief -> lead -> member`' "$TARGET_FILE" "work breakdown chain of command"
require_match 'Workstream 위임 표 \(Owner 고정\)' "$TARGET_FILE" "work breakdown owner-fixed table section"
require_match 'Workstream Assignment' "$PLAN_FILE" "execution plan workstream section"
require_match 'WS-FU2 COMPOUND 검증 게이트 선적용 \+ Dashboard 완료 상태/회귀 검증' "$TARGET_FILE" "WS-FU2 workstream title matches plan intent"
verify_workstream_alignment 'WS-FU1'
verify_workstream_alignment 'WS-FU2'
verify_workstream_alignment 'WS-FU3'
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
