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

SCRIPT_DIR="$(resolve_script_dir "${BASH_SOURCE[0]}")"
ROOT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
WORKDIR=""
DOMAIN=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --workdir)
      WORKDIR="$2"
      shift 2
      ;;
    --domain)
      DOMAIN="$2"
      shift 2
      ;;
    *)
      echo "[error] unknown arg: $1" >&2
      echo "usage: $0 --workdir /abs/path [--domain agents]" >&2
      exit 1
      ;;
  esac
done

if [[ -z "$WORKDIR" ]]; then
  echo "[error] --workdir is required" >&2
  exit 1
fi

if [[ ! -d "$WORKDIR" ]]; then
  echo "[error] workdir does not exist: $WORKDIR" >&2
  exit 1
fi

if ! command -v uv >/dev/null 2>&1; then
  echo "[error] uv not found in PATH" >&2
  exit 1
fi

RAG_DATA_DIR="$WORKDIR/.agentCompany/rag-engine-data"
RAG_KB_ROOT="$WORKDIR/.agentCompany/docs"
mkdir -p "$RAG_DATA_DIR"

echo "[info] rag data dir: $RAG_DATA_DIR"
if [[ ! -d "$RAG_KB_ROOT" ]]; then
  echo "[error] rag kb root not found: $RAG_KB_ROOT" >&2
  echo "[hint] run agent-company once to initialize .agentCompany first" >&2
  exit 1
fi
echo "[info] rag kb root: $RAG_KB_ROOT"
uv sync --project "$ROOT_DIR/rag-engine" --frozen

if [[ -n "$DOMAIN" ]]; then
  RAG_ENGINE_DATA_DIR="$RAG_DATA_DIR" \
    RAG_ENGINE_KB_ROOT="$RAG_KB_ROOT" \
    uv run --project "$ROOT_DIR/rag-engine" "$ROOT_DIR/rag-engine/cli.py" ingest --domain "$DOMAIN"
else
  RAG_ENGINE_DATA_DIR="$RAG_DATA_DIR" \
    RAG_ENGINE_KB_ROOT="$RAG_KB_ROOT" \
    uv run --project "$ROOT_DIR/rag-engine" "$ROOT_DIR/rag-engine/cli.py" ingest
fi

echo "[done] rag ingest completed"
