#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'USAGE'
usage: verify-followup-plan-title.sh --file <chief-brief.md> --origin-work-id <id>
USAGE
}

FILE=""
ORIGIN_WORK_ID=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --file)
      FILE="${2:-}"
      shift 2
      ;;
    --origin-work-id)
      ORIGIN_WORK_ID="${2:-}"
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

if [[ -z "$FILE" || -z "$ORIGIN_WORK_ID" ]]; then
  echo "[error] --file and --origin-work-id are required" >&2
  usage >&2
  exit 1
fi

if [[ ! -s "$FILE" ]]; then
  echo "[FAIL] chief brief file missing: $FILE" >&2
  exit 1
fi

grep_match() {
  local pattern="$1"
  local label="$2"
  if ! rg -n "$pattern" "$FILE" >/dev/null; then
    echo "[FAIL] $label not matched in $FILE" >&2
    exit 1
  fi
  echo "[PASS] $label"
}

grep_match '\| Stage \| `PLAN` \|' 'plan stage metadata exists'
grep_match '\| Status \| `approved` \|' 'approved status metadata exists'
grep_match '^## Title$' 'title section exists'
grep_match '\[FOLLOW-UP:' 'follow-up token exists'
grep_match 'COMPOUND 후속 작업 착수' 'compound follow-up phrase exists'
grep_match "$ORIGIN_WORK_ID" 'origin work id exists in title'
grep_match '^- `\[FOLLOW-UP:.*originWorkId: .* -\.\.\.`$' 'title bullet format is stable'

echo "[DONE] follow-up plan title verification passed"
