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
usage: verify-work-breakdown.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--policy-hash <hash>]
USAGE
}

SCRIPT_DIR="$(resolve_script_dir "${BASH_SOURCE[0]}")"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

WORK_ID=""
ORIGIN_WORK_ID=""
OUTPUT_DIR=""
POLICY_HASH=""
WS_FU2_WORKSTREAM_COMPOUND_PHRASE='COMPOUND 검증 게이트 선적용'
WS_FU2_WORKSTREAM_DASHBOARD_PHRASE='Dashboard 완료 상태/회귀 검증'
WS_FU2_STEP3_BASE_PATTERN='^3\. WS-FU2 '
WS_FU2_STEP3_COMPOUND_PATTERN='^3\. WS-FU2 .*COMPOUND 검증 게이트 선적용'
WS_FU2_STEP3_DASHBOARD_PATTERN='^3\. WS-FU2 .*Dashboard 완료 상태/회귀 검증'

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
    --policy-hash)
      POLICY_HASH="${2:-}"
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
  if ! rg -n -- "$pattern" "$target" >/dev/null; then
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

normalize_inline_whitespace() {
  local value="$1"
  value="$(printf '%s' "$value" | tr '\t' ' ')"
  value="$(printf '%s' "$value" | sed -E 's/[[:space:]]+/ /g; s/^ //; s/ $//')"
  printf '%s\n' "$value"
}

extract_workstream_row() {
  local token="$1"
  awk -F'|' -v token="$token" '
    function trim(value) {
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", value)
      return value
    }
    function workstream_id(value, id) {
      if (match(value, /^WS-FU[0-9]+/)) {
        id = substr(value, RSTART, RLENGTH)
        return id
      }
      return ""
    }
    /^## / {
      if ($0 ~ /^## Workstream 위임 표 \(Owner 고정\)/) {
        in_owner_section = 1
        in_legacy_section = 0
        next
      }
      if ($0 ~ /^## verifier 호환 Workstream 매핑 \(레거시 게이트\)/) {
        in_owner_section = 0
        in_legacy_section = 1
        next
      }
      if (in_owner_section || in_legacy_section) {
        exit
      }
    }
    in_owner_section && /^\|/ {
      workstream = trim($2)
      delegated_by = trim($4)
      id = workstream_id(workstream)
      if (id != "" && delegated_by != "") {
        owner_fixed_delegated_by[id] = delegated_by
      }
    }
    in_legacy_section && /^\|/ {
      workstream = trim($2)
      owner = trim($3)
      id = workstream_id(workstream)
      if (id == "") {
        next
      }

      if (trim($6) != "") {
        delegated_by = trim($4)
        deliverable = trim($5)
        reviewer = trim($6)
      } else {
        delegated_by = owner_fixed_delegated_by[id]
        deliverable = trim($4)
        reviewer = trim($5)
      }

      if (id == token) {
        printf "%s\t%s\t%s\t%s\t%s\n", workstream, owner, delegated_by, deliverable, reviewer
        exit
      }
    }
  ' "$TARGET_FILE"
}

read_workstream_cell() {
  local token="$1"
  local cell="$2"
  local row
  row="$(extract_workstream_row "$token")"
  if [[ -z "$row" ]]; then
    return 1
  fi

  local workstream=""
  local owner=""
  local delegated_by=""
  local deliverable=""
  local reviewer=""
  IFS=$'\t' read -r workstream owner delegated_by deliverable reviewer <<<"$row"

  case "$cell" in
    workstream)
      printf '%s\n' "$workstream"
      ;;
    owner)
      printf '%s\n' "$owner"
      ;;
    delegated_by)
      printf '%s\n' "$delegated_by"
      ;;
    deliverable)
      printf '%s\n' "$deliverable"
      ;;
    reviewer)
      printf '%s\n' "$reviewer"
      ;;
    *)
      return 1
      ;;
  esac
}

require_workstream_cell_equals() {
  local token="$1"
  local cell="$2"
  local expected="$3"
  local label="$4"
  local actual
  actual="$(read_workstream_cell "$token" "$cell" || true)"
  if [[ -z "$actual" ]]; then
    echo "[FAIL] $label row/cell missing in $TARGET_FILE ($token/$cell)" >&2
    exit 1
  fi

  local actual_normalized=""
  local expected_normalized=""
  actual_normalized="$(normalize_inline_whitespace "$actual")"
  expected_normalized="$(normalize_inline_whitespace "$expected")"
  if [[ "$actual_normalized" != "$expected_normalized" ]]; then
    echo "[FAIL] $label mismatch in $TARGET_FILE ($token/$cell): expected='$expected_normalized' actual='$actual_normalized'" >&2
    exit 1
  fi

  echo "[PASS] $label"
}

require_workstream_cell_contains() {
  local token="$1"
  local cell="$2"
  local pattern="$3"
  local label="$4"
  local actual
  actual="$(read_workstream_cell "$token" "$cell" || true)"
  if [[ -z "$actual" ]]; then
    echo "[FAIL] $label row/cell missing in $TARGET_FILE ($token/$cell)" >&2
    exit 1
  fi

  if ! printf '%s\n' "$actual" | rg -n -- "$pattern" >/dev/null; then
    echo "[FAIL] $label not matched in $TARGET_FILE ($token/$cell)" >&2
    exit 1
  fi

  echo "[PASS] $label"
}

require_file "$TARGET_FILE" "work breakdown exists"

require_match "$WORK_ID" "$TARGET_FILE" "work breakdown references current work id"
require_match "$ORIGIN_WORK_ID" "$TARGET_FILE" "work breakdown references origin work id"
require_match '- stage: `WORK`' "$TARGET_FILE" "work breakdown stage metadata"
require_match '- operatingMode: `governed`' "$TARGET_FILE" "work breakdown governed mode metadata"
if [[ -n "$POLICY_HASH" ]]; then
  require_match "- policyHash: \`$POLICY_HASH\`" "$TARGET_FILE" "work breakdown policy hash metadata"
fi
require_match '`chief -> lead -> member`' "$TARGET_FILE" "work breakdown chain of command"
require_match 'Workstream 위임 표 \(Owner 고정\)' "$TARGET_FILE" "work breakdown owner-fixed table section"
require_workstream_cell_contains 'WS-FU2' workstream "$WS_FU2_WORKSTREAM_COMPOUND_PHRASE" "WS-FU2 workstream includes compound gate pre-apply intent"
require_workstream_cell_contains 'WS-FU2' workstream "$WS_FU2_WORKSTREAM_DASHBOARD_PHRASE" "WS-FU2 workstream includes dashboard regression intent"
require_workstream_cell_equals 'WS-FU1' owner '`data-analyst`' "WS-FU1 owner matches plan"
require_workstream_cell_equals 'WS-FU1' delegated_by '`delivery-lead`' "WS-FU1 delegated-by matches plan"
require_workstream_cell_equals 'WS-FU1' reviewer '`delivery-lead`' "WS-FU1 reviewer matches plan"
require_workstream_cell_equals 'WS-FU2' owner '`implementation-engineer`' "WS-FU2 owner matches plan"
require_workstream_cell_equals 'WS-FU2' delegated_by '`delivery-lead`' "WS-FU2 delegated-by matches plan"
require_workstream_cell_equals 'WS-FU2' deliverable '`lead-member-execution.md`, `verification-log.md`' "WS-FU2 deliverables match plan"
require_workstream_cell_equals 'WS-FU2' reviewer '`delivery-lead`' "WS-FU2 reviewer matches plan"
require_workstream_cell_equals 'WS-FU3' owner '`implementation-engineer`, `data-analyst`' "WS-FU3 owner matches plan"
require_workstream_cell_equals 'WS-FU3' delegated_by '`delivery-lead`' "WS-FU3 delegated-by matches plan"
require_workstream_cell_equals 'WS-FU3' deliverable '`lead-member-review.md`, `dashboard-status-update.md`' "WS-FU3 deliverables match plan"
require_workstream_cell_equals 'WS-FU3' reviewer '`strategy-chief`' "WS-FU3 reviewer matches plan"
require_match '파일 잠금 전략 \(동일 파일 동시 수정 금지\)' "$TARGET_FILE" "work breakdown lock strategy section"
require_match 'Lock-1' "$TARGET_FILE" "work breakdown lock strategy item 1"
require_match 'Lock-2' "$TARGET_FILE" "work breakdown lock strategy item 2"
require_match 'Lock-3' "$TARGET_FILE" "work breakdown lock strategy item 3"
require_match 'Lock-4' "$TARGET_FILE" "work breakdown lock strategy item 4"
require_lock_spec '1' 'Lock-1: `scripts/verify-work-breakdown\.sh`' 'owner: `implementation-engineer`' "lock-1 target/owner"
require_lock_spec '2' 'Lock-2: `cycle-end-request-packet\.md`' 'owner: `data-analyst`' "lock-2 target/owner"
require_lock_spec '3' 'Lock-3: `dashboard-status-update\.md`, `verification-log\.md`' 'owner: `implementation-engineer`' "lock-3 target/owner"
require_lock_spec '4' 'Lock-4: `lead-member-review\.md`, `lead-member-execution\.md`' 'owner: `delivery-lead`' "lock-4 target/owner"
require_match 'Lock-1 해제 전 `verification-log\.md` 최종 확정 금지' "$TARGET_FILE" "lock-1 release guard"
require_match 'WS-FU2 검증 결과 반영 전 lead 통합 문서 편집 금지' "$TARGET_FILE" "lock-3 release guard"
require_match '실행 순서 선언' "$TARGET_FILE" "work breakdown execution order section"
require_match '^1\. chief 기준선 문서 재확인' "$TARGET_FILE" "work breakdown execution order step 1"
require_match '^2\. WS-FU1 산출물 작성' "$TARGET_FILE" "work breakdown execution order step 2"
require_match "$WS_FU2_STEP3_BASE_PATTERN" "$TARGET_FILE" "work breakdown execution order step 3 exists"
require_match "$WS_FU2_STEP3_COMPOUND_PATTERN" "$TARGET_FILE" "work breakdown execution order step 3 includes compound gate pre-apply intent"
require_match "$WS_FU2_STEP3_DASHBOARD_PATTERN" "$TARGET_FILE" "work breakdown execution order step 3 includes dashboard regression intent"
require_match '^4\. WS-FU3 리뷰 완료/위임 근거 패킷 통합' "$TARGET_FILE" "work breakdown execution order step 4"
require_match '^5\. lead 최종 통합 및 WORK 완료 판정' "$TARGET_FILE" "work breakdown execution order step 5"
require_match '기준선 문서 경로' "$TARGET_FILE" "work breakdown baseline document path section"
require_match ".agentCompany/work/$WORK_ID/plan/.*/chief-brief\\.md" "$TARGET_FILE" "work breakdown references chief brief path"
require_match ".agentCompany/work/$WORK_ID/plan/.*/execution-plan\\.md" "$TARGET_FILE" "work breakdown references execution plan path"
require_order '^1\. chief 기준선 문서 재확인' '^2\. WS-FU1 산출물 작성' "$TARGET_FILE" "execution order step1->step2"
require_order '^2\. WS-FU1 산출물 작성' "$WS_FU2_STEP3_BASE_PATTERN" "$TARGET_FILE" "execution order step2->step3"
require_order "$WS_FU2_STEP3_BASE_PATTERN" '^4\. WS-FU3 리뷰 완료/위임 근거 패킷 통합' "$TARGET_FILE" "execution order step3->step4"
require_order '^4\. WS-FU3 리뷰 완료/위임 근거 패킷 통합' '^5\. lead 최종 통합 및 WORK 완료 판정' "$TARGET_FILE" "execution order step4->step5"
require_order ".agentCompany/work/$WORK_ID/plan/.*/chief-brief\\.md" ".agentCompany/work/$WORK_ID/plan/.*/execution-plan\\.md" "$TARGET_FILE" "baseline document order chief-brief->execution-plan"
require_order '^.*Lock-1:' '^.*Lock-2:' "$TARGET_FILE" "lock strategy order lock1->lock2"
require_order '^.*Lock-2:' '^.*Lock-3:' "$TARGET_FILE" "lock strategy order lock2->lock3"
require_order '^.*Lock-3:' '^.*Lock-4:' "$TARGET_FILE" "lock strategy order lock3->lock4"
require_order '^\| WS-FU1 ' '^\| WS-FU2 ' "$TARGET_FILE" "workstream row order WS-FU1->WS-FU2"
require_order '^\| WS-FU2 ' '^\| WS-FU3 ' "$TARGET_FILE" "workstream row order WS-FU2->WS-FU3"

echo "[DONE] work breakdown verification passed"
