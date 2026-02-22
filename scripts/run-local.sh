#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OPEN_BROWSER="true"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-open)
      OPEN_BROWSER="false"
      shift
      ;;
    *)
      echo "[error] unknown arg: $1" >&2
      echo "usage: $0 [--no-open]" >&2
      exit 1
      ;;
  esac
done

if [[ -z "${AGENT_COMPANY_API_HOST:-}" ]]; then
  export AGENT_COMPANY_API_HOST="127.0.0.1"
fi
if [[ -z "${AGENT_COMPANY_API_PORT:-}" ]]; then
  export AGENT_COMPANY_API_PORT="4070"
fi
if [[ -z "${AGENT_COMPANY_GUIDELINE_PATH:-}" ]]; then
  export AGENT_COMPANY_GUIDELINE_PATH="$ROOT_DIR/AGENTS.md"
fi
if [[ -z "${AGENT_COMPANY_WEB_DIST_DIR:-}" ]]; then
  export AGENT_COMPANY_WEB_DIST_DIR="$ROOT_DIR/web/dist"
fi
if [[ -z "${AGENT_COMPANY_RAG_ENGINE_ROOT:-}" ]]; then
  export AGENT_COMPANY_RAG_ENGINE_ROOT="$ROOT_DIR/rag-engine"
fi
if [[ -z "${AGENT_COMPANY_RAG_REINDEX_ON_INIT:-}" ]]; then
  export AGENT_COMPANY_RAG_REINDEX_ON_INIT="true"
fi

SERVER_BIN="$ROOT_DIR/bin/mcp-server"
if [[ ! -x "$SERVER_BIN" ]]; then
  SERVER_BIN="$ROOT_DIR/mcp-server/target/release/mcp-server"
fi
if [[ ! -x "$SERVER_BIN" ]]; then
  echo "[info] release binary not found, building mcp-server"
  cargo build --manifest-path "$ROOT_DIR/mcp-server/Cargo.toml" --release
fi
if [[ ! -x "$SERVER_BIN" ]]; then
  echo "[error] mcp-server binary not found after build: $SERVER_BIN" >&2
  exit 1
fi

SERVER_URL="http://${AGENT_COMPANY_API_HOST}:${AGENT_COMPANY_API_PORT}"

open_browser() {
  local url="$1"
  if command -v open >/dev/null 2>&1; then
    open "$url" >/dev/null 2>&1 && return 0
  fi
  if command -v xdg-open >/dev/null 2>&1; then
    xdg-open "$url" >/dev/null 2>&1 && return 0
  fi
  if command -v cmd.exe >/dev/null 2>&1; then
    cmd.exe /c start "" "$url" >/dev/null 2>&1 && return 0
  fi
  return 1
}

echo "[info] api/web starting"
echo "[info] web url: $SERVER_URL"
echo "[info] health:  $SERVER_URL/api/runtime/health"
if [[ "$OPEN_BROWSER" != "true" ]]; then
  exec "$SERVER_BIN"
fi

"$SERVER_BIN" &
SERVER_PID="$!"
trap 'kill "$SERVER_PID" >/dev/null 2>&1 || true' INT TERM EXIT

if command -v curl >/dev/null 2>&1; then
  for _ in $(seq 1 30); do
    if curl -sS -o /dev/null "$SERVER_URL/api/runtime/health"; then
      break
    fi
    sleep 0.2
  done
else
  sleep 1
fi

if open_browser "$SERVER_URL"; then
  echo "[info] browser opened: $SERVER_URL"
else
  echo "[warn] browser auto-open failed. open manually: $SERVER_URL" >&2
fi

wait "$SERVER_PID"
