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
usage: verify-cycle-end-request-packet.sh (--file <path> | --output-dir <path>) --work-id <id> --origin-work-id <id> [--plan-dir <path>] [--shared-work-dir <path>] [--origin-review-file <path>] [--origin-work-dir <path>] [--require-kpi-risk-sections] [--require-source-change-section]
USAGE
}

SCRIPT_DIR="$(resolve_script_dir "${BASH_SOURCE[0]}")"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

FILE=""
OUTPUT_DIR=""
WORK_ID=""
ORIGIN_WORK_ID=""
PLAN_DIR=""
SHARED_WORK_DIR=""
ORIGIN_REVIEW_FILE=""
ORIGIN_WORK_DIR=""
REQUIRE_KPI_RISK_SECTIONS="false"
REQUIRE_SOURCE_CHANGE_SECTION="false"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --file)
      FILE="${2:-}"
      shift 2
      ;;
    --output-dir)
      OUTPUT_DIR="${2:-}"
      shift 2
      ;;
    --work-id)
      WORK_ID="${2:-}"
      shift 2
      ;;
    --origin-work-id)
      ORIGIN_WORK_ID="${2:-}"
      shift 2
      ;;
    --plan-dir)
      PLAN_DIR="${2:-}"
      shift 2
      ;;
    --shared-work-dir)
      SHARED_WORK_DIR="${2:-}"
      shift 2
      ;;
    --origin-review-file)
      ORIGIN_REVIEW_FILE="${2:-}"
      shift 2
      ;;
    --origin-work-dir)
      ORIGIN_WORK_DIR="${2:-}"
      shift 2
      ;;
    --require-kpi-risk-sections)
      REQUIRE_KPI_RISK_SECTIONS="true"
      shift
      ;;
    --require-source-change-section)
      REQUIRE_SOURCE_CHANGE_SECTION="true"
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

if [[ -z "$FILE" && -z "$OUTPUT_DIR" ]]; then
  echo "[error] either --file or --output-dir is required" >&2
  usage >&2
  exit 1
fi

if [[ -n "$FILE" && -n "$OUTPUT_DIR" ]]; then
  echo "[error] --file and --output-dir cannot be used together" >&2
  usage >&2
  exit 1
fi

if [[ -z "$WORK_ID" || -z "$ORIGIN_WORK_ID" ]]; then
  echo "[error] --work-id and --origin-work-id are required" >&2
  usage >&2
  exit 1
fi

if [[ -n "$OUTPUT_DIR" && "$OUTPUT_DIR" != /* ]]; then
  OUTPUT_DIR="$ROOT_DIR/$OUTPUT_DIR"
fi

if [[ -n "$FILE" && "$FILE" != /* ]]; then
  FILE="$ROOT_DIR/$FILE"
fi
if [[ -n "$PLAN_DIR" && "$PLAN_DIR" != /* ]]; then
  PLAN_DIR="$ROOT_DIR/$PLAN_DIR"
fi
if [[ -n "$SHARED_WORK_DIR" && "$SHARED_WORK_DIR" != /* ]]; then
  SHARED_WORK_DIR="$ROOT_DIR/$SHARED_WORK_DIR"
fi
if [[ -n "$ORIGIN_REVIEW_FILE" && "$ORIGIN_REVIEW_FILE" != /* ]]; then
  ORIGIN_REVIEW_FILE="$ROOT_DIR/$ORIGIN_REVIEW_FILE"
fi
if [[ -n "$ORIGIN_WORK_DIR" && "$ORIGIN_WORK_DIR" != /* ]]; then
  ORIGIN_WORK_DIR="$ROOT_DIR/$ORIGIN_WORK_DIR"
fi

if [[ -n "$OUTPUT_DIR" ]]; then
  FILE="$OUTPUT_DIR/cycle-end-request-packet.md"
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

require_literal() {
  local text="$1"
  local target="$2"
  local label="$3"
  if ! rg -F -n -- "$text" "$target" >/dev/null; then
    echo "[FAIL] $label not matched in $target" >&2
    exit 1
  fi
  echo "[PASS] $label"
}

require_order() {
  local target="$1"
  local label="$2"
  shift 2

  local prev_line=0
  local pattern=""
  local line=""
  for pattern in "$@"; do
    line="$(rg -n "$pattern" "$target" | head -n 1 | cut -d: -f1 || true)"
    if [[ -z "$line" ]]; then
      echo "[FAIL] $label missing pattern '$pattern' in $target" >&2
      exit 1
    fi
    if (( line <= prev_line )); then
      echo "[FAIL] $label order violation for pattern '$pattern' in $target" >&2
      exit 1
    fi
    prev_line="$line"
  done
  echo "[PASS] $label"
}

collect_backtick_paths_in_source_change_section() {
  local target="$1"
  awk '
    /^## 프로젝트 소스 변경 근거/ {in_section=1; next}
    /^## / && in_section {exit}
    in_section {
      line=$0
      while (match(line, /`[^`]+`/)) {
        token=substr(line, RSTART + 1, RLENGTH - 2)
        if (token ~ /^[-_.\/[:alnum:]]+$/ && (token ~ /\// || token ~ /\.[[:alnum:]]+$/)) {
          print token
        }
        line=substr(line, RSTART + RLENGTH)
      }
    }
  ' "$target"
}

require_source_change_section() {
  local target="$1"
  local source_path=""
  local resolved_path=""
  local count=0

  require_match '^## 프로젝트 소스 변경 근거' "$target" "packet includes source-change section"
  require_match '코드 변경형 작업만 허용|code[- ]change[- ]only' "$target" "packet includes code-change-only policy trace"

  while IFS= read -r source_path; do
    [[ -z "$source_path" ]] && continue

    case "$source_path" in
      .agentCompany/*|*/.agentCompany/*)
        echo "[FAIL] packet source-change evidence must not point to .agentCompany path: $source_path" >&2
        exit 1
        ;;
    esac

    if [[ "$source_path" == /* ]]; then
      resolved_path="$source_path"
    else
      resolved_path="$ROOT_DIR/$source_path"
    fi

    if [[ ! -f "$resolved_path" ]]; then
      echo "[FAIL] packet source-change evidence file missing: $source_path (resolved: $resolved_path)" >&2
      exit 1
    fi

    count=$((count + 1))
  done < <(collect_backtick_paths_in_source_change_section "$target")

  if (( count < 1 )); then
    echo "[FAIL] packet source-change evidence requires at least one file path in $target" >&2
    exit 1
  fi

  echo "[PASS] packet source-change evidence includes $count file path(s)"
}

require_file "$FILE" "cycle-end request packet exists"

require_match '승인 요청 체크리스트' "$FILE" "packet includes approval checklist"
require_match '증빙 링크 체인' "$FILE" "packet includes evidence chain"
require_match "$WORK_ID" "$FILE" "packet references current work id"
require_match "$ORIGIN_WORK_ID" "$FILE" "packet references origin work id"
require_match 'REVIEW -> COMPOUND' "$FILE" "packet includes governed review gate"
require_match 'COMPOUND -> CYCLE_END' "$FILE" "packet includes governed cycle-end gate"
require_match 'chief -> lead -> member' "$FILE" "packet includes chain-of-command trace"
require_match 'chief-brief\.md' "$FILE" "packet links chief brief"
require_match 'execution-plan\.md' "$FILE" "packet links execution plan"
require_match 'dashboard-status-update\.md' "$FILE" "packet links dashboard evidence"
require_match 'lead-member-review\.md' "$FILE" "packet links lead/member review evidence"
require_match 'lead-member-execution\.md' "$FILE" "packet links lead/member execution evidence"
require_match 'verification-log\.md' "$FILE" "packet links verification-log evidence"
require_match 'review-report\.md' "$FILE" "packet links origin review evidence"
require_match '사용자 승인 SLA' "$FILE" "packet includes user approval SLA"
require_match '\| Priority \| SLA \| 기준 \|' "$FILE" "packet includes SLA table header"
require_match '대체 채널' "$FILE" "packet includes fallback channel"
require_match 'CEO Dashboard 승인 패널' "$FILE" "packet includes dashboard fallback channel"
require_match 'P1' "$FILE" "packet includes P1 SLA target"
require_match 'P2' "$FILE" "packet includes P2 SLA target"
if [[ "$REQUIRE_SOURCE_CHANGE_SECTION" == "true" ]]; then
  require_source_change_section "$FILE"
  require_order "$FILE" "packet section order" \
    '^## 승인 요청 체크리스트' \
    '^## 증빙 링크 체인' \
    '^## 프로젝트 소스 변경 근거' \
    '^## 사용자 승인 SLA' \
    '^## 대체 채널'
else
  require_order "$FILE" "packet section order" \
    '^## 승인 요청 체크리스트' \
    '^## 증빙 링크 체인' \
    '^## 사용자 승인 SLA' \
    '^## 대체 채널'
fi

if [[ "$REQUIRE_KPI_RISK_SECTIONS" == "true" ]]; then
  require_match '제품 집중 모드 KPI' "$FILE" "packet includes product-focus KPI section"
  require_literal '| KPI | 기준선 | 목표 | 측정 방식 |' "$FILE" "packet includes KPI table header"
  require_match '적극 기능개발 리스크' "$FILE" "packet includes aggressive feature risk section"
  require_literal '| Risk ID | Trigger | Impact | Mitigation | Owner |' "$FILE" "packet includes risk table header"
fi

if [[ -n "$PLAN_DIR" ]]; then
  require_file "$PLAN_DIR/chief-brief.md" "chief brief exists in plan dir"
  require_file "$PLAN_DIR/execution-plan.md" "execution plan exists in plan dir"
  require_literal "$PLAN_DIR/chief-brief.md" "$FILE" "packet links plan chief brief path"
  require_literal "$PLAN_DIR/execution-plan.md" "$FILE" "packet links plan execution path"
fi

if [[ -n "$SHARED_WORK_DIR" ]]; then
  require_file "$SHARED_WORK_DIR/dashboard-status-update.md" "shared dashboard status exists"
  require_file "$SHARED_WORK_DIR/lead-member-review.md" "shared lead-member review exists"
  require_file "$SHARED_WORK_DIR/lead-member-execution.md" "shared lead-member execution exists"
  require_file "$SHARED_WORK_DIR/verification-log.md" "shared verification log exists"
  require_literal "$SHARED_WORK_DIR/dashboard-status-update.md" "$FILE" "packet links shared dashboard path"
  require_literal "$SHARED_WORK_DIR/lead-member-review.md" "$FILE" "packet links shared review path"
  require_literal "$SHARED_WORK_DIR/lead-member-execution.md" "$FILE" "packet links shared execution path"
  require_literal "$SHARED_WORK_DIR/verification-log.md" "$FILE" "packet links shared verification log path"
fi

if [[ -n "$ORIGIN_REVIEW_FILE" ]]; then
  require_file "$ORIGIN_REVIEW_FILE" "origin review report exists"
  require_literal "$ORIGIN_REVIEW_FILE" "$FILE" "packet links origin review report path"
fi

if [[ -n "$ORIGIN_WORK_DIR" ]]; then
  require_file "$ORIGIN_WORK_DIR/lead-member-review.md" "origin lead-member review exists"
  require_file "$ORIGIN_WORK_DIR/dashboard-status-update.md" "origin dashboard status exists"
  require_literal "$ORIGIN_WORK_DIR/lead-member-review.md" "$FILE" "packet links origin lead-member review path"
  require_literal "$ORIGIN_WORK_DIR/dashboard-status-update.md" "$FILE" "packet links origin dashboard path"
fi

echo "[DONE] cycle-end request packet verification passed"
