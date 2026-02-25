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
usage: verify-compound-integration.sh --work-id <id> --origin-work-id <id> --output-dir <path> [--lead-id <id>] [--plan-id <id>] [--compound-id <id>] [--skip-typecheck]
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
COMPOUND_ID="edb25086-ac9a-4638-8ab8-6108098c3998"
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
    --compound-id)
      COMPOUND_ID="${2:-}"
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

output_has_non_artifact_source_change() {
  local target="$1"
  while IFS= read -r line; do
    [[ "$line" == "- "* ]] || continue
    local path="${line#- }"
    if [[ "$path" == "$WORKSPACE_HOST_ROOT/"* ]]; then
      local rel="${path#"$WORKSPACE_HOST_ROOT/"}"
      if [[ "$rel" != .agentCompany/* ]]; then
        return 0
      fi
      if [[ "$rel" == .agentCompany/worktrees/* ]]; then
        local after_worktree="${rel#.agentCompany/worktrees/}"
        after_worktree="${after_worktree#*/}"
        if [[ -n "$after_worktree" && "$after_worktree" != .agentCompany/* ]]; then
          return 0
        fi
      fi
      continue
    fi
    if [[ "$path" == /* ]]; then
      continue
    fi
    local rel="${path#./}"
    if [[ -n "$rel" && "$rel" != .agentCompany/* ]]; then
      return 0
    fi
  done <"$target"
  return 1
}

VERIFY_CMD=(
  "$SCRIPT_DIR/verify-followup-dod.sh"
  --work-id "$WORK_ID"
  --origin-work-id "$ORIGIN_WORK_ID"
  --lead-id "$LEAD_ID"
  --plan-id "$PLAN_ID"
  --compound-id "$COMPOUND_ID"
  --stage compound
)
if [[ "$SKIP_TYPECHECK" == "true" ]]; then
  VERIFY_CMD+=(--skip-typecheck)
fi
"${VERIFY_CMD[@]}"

FINAL_INTEGRATION="$OUTPUT_DIR/final-integration.md"
OUTPUT_MD="$OUTPUT_DIR/output.md"
REVIEW_REPORT="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/review/$LEAD_ID/review-report.md"
PLAN_DIR="$WORKSPACE_HOST_ROOT/.agentCompany/work/$WORK_ID/plan/$PLAN_ID"
CHIEF_BRIEF="$PLAN_DIR/chief-brief.md"
EXECUTION_PLAN="$PLAN_DIR/execution-plan.md"

require_file "$FINAL_INTEGRATION" "final integration exists"
require_file "$OUTPUT_MD" "output summary exists"
require_file "$REVIEW_REPORT" "review report exists"
require_file "$CHIEF_BRIEF" "chief brief exists"
require_file "$EXECUTION_PLAN" "execution plan exists"

require_match "Chief 최종 통합 결과" "$FINAL_INTEGRATION" "integration contains chief verdict section"
require_match '결론: `승인' "$FINAL_INTEGRATION" "integration contains approval verdict"
require_match "Chief -> Lead -> Member 통합 근거" "$FINAL_INTEGRATION" "integration contains chain-of-command evidence"
require_match 'stage: `COMPOUND`' "$FINAL_INTEGRATION" "integration stage metadata is compound"
require_match "$WORK_ID" "$FINAL_INTEGRATION" "integration references current work id"
require_match "$ORIGIN_WORK_ID" "$FINAL_INTEGRATION" "integration references origin work id"
require_match "chief-brief\\.md" "$FINAL_INTEGRATION" "integration references chief brief evidence"
require_match "execution-plan\\.md" "$FINAL_INTEGRATION" "integration references execution plan evidence"
require_match "review-report\\.md" "$FINAL_INTEGRATION" "integration references review evidence"
require_match "risk-register\\.md" "$FINAL_INTEGRATION" "integration references risk evidence"
require_match "dashboard-status-update\\.md" "$FINAL_INTEGRATION" "integration references dashboard evidence"
require_match "cycle-end-request-packet\\.md" "$FINAL_INTEGRATION" "integration references cycle-end packet evidence"
require_match "lead-member-execution\\.md" "$FINAL_INTEGRATION" "integration references lead-member execution evidence"
require_match "lead-member-review\\.md" "$FINAL_INTEGRATION" "integration references lead-member review evidence"
require_match "verification-log\\.md" "$FINAL_INTEGRATION" "integration references verification evidence"
require_match "## 실행/검증 명령" "$FINAL_INTEGRATION" "integration contains execution/verification commands section"
require_match "verify-followup-dod\\.sh" "$FINAL_INTEGRATION" "integration references follow-up verification script"
require_match "verify-compound-integration\\.sh" "$FINAL_INTEGRATION" "integration references compound verification script"
require_match "npm --prefix .*web run typecheck" "$FINAL_INTEGRATION" "integration references web typecheck command"
require_match "즉시 실행 후속 액션" "$FINAL_INTEGRATION" "integration contains next actions"
require_match "\\[x\\] Chief brief가 작성/확정되었다\\." "$FINAL_INTEGRATION" "integration dod chief brief"
require_match "\\[x\\] Lead/Member 실행 결과가 리뷰 완료되었다\\." "$FINAL_INTEGRATION" "integration dod execution review"
require_match "\\[x\\] CEO 대시보드에 완료 상태가 반영되었다\\." "$FINAL_INTEGRATION" "integration dod dashboard"
require_match "COMPOUND -> CYCLE_END" "$FINAL_INTEGRATION" "integration contains governed final gate"

require_match "^변경 요약$" "$OUTPUT_MD" "output has change summary section"
require_match "^변경 파일 목록$" "$OUTPUT_MD" "output has changed files section"
require_match "^실행/검증 명령과 결과$" "$OUTPUT_MD" "output has verification section"
require_match "^커밋 해시$" "$OUTPUT_MD" "output has commit hash section"
require_match "^[0-9a-f]{7,40}$" "$OUTPUT_MD" "output includes commit hash value"
require_match "^남은 리스크$" "$OUTPUT_MD" "output has risk section"
require_match "$WORK_ID" "$OUTPUT_MD" "output references current work id"
require_match "$ORIGIN_WORK_ID" "$OUTPUT_MD" "output references origin work id"
require_match "Chief brief가 작성/확정되었다" "$OUTPUT_MD" "output summarizes dod chief brief"
require_match "Lead/Member 실행 결과가 리뷰 완료되었다" "$OUTPUT_MD" "output summarizes dod execution review"
require_match "CEO 대시보드에 완료 상태가 반영되었다" "$OUTPUT_MD" "output summarizes dod dashboard"
require_match "chief -> lead -> member" "$OUTPUT_MD" "output summarizes chain of command"
require_match "COMPOUND -> CYCLE_END" "$OUTPUT_MD" "output includes final approval gate action"
if ! output_has_non_artifact_source_change "$OUTPUT_MD"; then
  echo "[FAIL] output changed files section does not include non-artifact source path" >&2
  exit 1
fi
echo "[PASS] output includes non-artifact source change"

echo "[DONE] compound integration verification passed"
