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

resolve_user_home_dir() {
  if [[ -n "${HOME:-}" ]]; then
    printf '%s\n' "$HOME"
    return 0
  fi
  if [[ -n "${USERPROFILE:-}" ]]; then
    printf '%s\n' "$USERPROFILE"
    return 0
  fi
  if [[ -n "${HOMEDRIVE:-}" && -n "${HOMEPATH:-}" ]]; then
    printf '%s%s\n' "$HOMEDRIVE" "$HOMEPATH"
    return 0
  fi
  return 1
}

resolve_rag_engine_root() {
  local candidate
  local home_dir=""
  local home_root=""
  local versioned_candidate=""

  if [[ -n "${AGENT_COMPANY_RAG_ENGINE_ROOT:-}" ]]; then
    candidate="$AGENT_COMPANY_RAG_ENGINE_ROOT"
    if [[ -f "$candidate/cli.py" && -f "$candidate/pyproject.toml" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  fi

  candidate="$ROOT_DIR/rag-engine"
  if [[ -f "$candidate/cli.py" && -f "$candidate/pyproject.toml" ]]; then
    printf '%s\n' "$candidate"
    return 0
  fi

  home_dir="$(resolve_user_home_dir || true)"
  if [[ -n "$home_dir" ]]; then
    home_root="$home_dir/.agentCompany/rag-engine"
    candidate="$home_root"
    if [[ -f "$candidate/cli.py" && -f "$candidate/pyproject.toml" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi

    candidate="$home_root/current"
    if [[ -f "$candidate/cli.py" && -f "$candidate/pyproject.toml" ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi

    if [[ -d "$home_root" ]]; then
      for candidate in "$home_root"/*; do
        [[ -d "$candidate" ]] || continue
        if [[ -f "$candidate/cli.py" && -f "$candidate/pyproject.toml" ]]; then
          versioned_candidate="$candidate"
        fi
      done
      if [[ -n "$versioned_candidate" ]]; then
        printf '%s\n' "$versioned_candidate"
        return 0
      fi
    fi
  fi

  return 1
}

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

RAG_ENGINE_ROOT="$(resolve_rag_engine_root || true)"
if [[ -z "$RAG_ENGINE_ROOT" ]]; then
  echo "[error] rag-engine root not found" >&2
  echo "[hint] set AGENT_COMPANY_RAG_ENGINE_ROOT or place rag-engine at one of:" >&2
  echo "       - $ROOT_DIR/rag-engine" >&2
  home_hint="$(resolve_user_home_dir || true)"
  if [[ -n "$home_hint" ]]; then
    echo "       - $home_hint/.agentCompany/rag-engine" >&2
  fi
  exit 1
fi

RAG_DATA_DIR="$WORKDIR/.agentCompany/rag-engine-data"
RAG_KB_ROOT="$WORKDIR/.agentCompany/knowledge-base"
mkdir -p "$RAG_DATA_DIR"

echo "[info] rag engine root: $RAG_ENGINE_ROOT"
echo "[info] rag data dir: $RAG_DATA_DIR"
if [[ ! -d "$RAG_KB_ROOT" ]]; then
  echo "[error] rag kb root not found: $RAG_KB_ROOT" >&2
  echo "[hint] run agent-company once to initialize .agentCompany first" >&2
  exit 1
fi
echo "[info] rag kb root: $RAG_KB_ROOT"
uv sync --project "$RAG_ENGINE_ROOT" --frozen

if [[ -n "$DOMAIN" ]]; then
  RAG_ENGINE_DATA_DIR="$RAG_DATA_DIR" \
    RAG_ENGINE_KB_ROOT="$RAG_KB_ROOT" \
    uv run --project "$RAG_ENGINE_ROOT" "$RAG_ENGINE_ROOT/cli.py" ingest --domain "$DOMAIN"
else
  RAG_ENGINE_DATA_DIR="$RAG_DATA_DIR" \
    RAG_ENGINE_KB_ROOT="$RAG_KB_ROOT" \
    uv run --project "$RAG_ENGINE_ROOT" "$RAG_ENGINE_ROOT/cli.py" ingest
fi

echo "[done] rag ingest completed"
