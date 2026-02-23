#!/usr/bin/env bash
# Agent Company 서버 시작 스크립트
#
# 종료 방법:
#   - Ctrl+C (SIGINT)
#   - 터미널 세션 끊김 (SIGHUP) — 자동 감지 후 정리
#   - 다른 터미널에서: scripts/agent-company stop
#
# 종료 시 정리 대상:
#   mcp-server / web dev server / 실행 중인 claude·gemini·codex CLI 프로세스

set -uo pipefail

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
COMMON_ENV_SH="$SCRIPT_DIR/lib/common-env.sh"
OPEN_BROWSER="true"
DEV_MODE="false"  # --dev: debug 빌드 + Vite dev server

while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-open) OPEN_BROWSER="false"; shift ;;
    --dev)     DEV_MODE="true";      shift ;;
    *)
      echo "[error] 알 수 없는 인자: $1" >&2
      echo "사용법: $0 [--no-open] [--dev]" >&2
      exit 1
      ;;
  esac
done

# ── 표준 PATH / uv 바이너리 초기화 ──────────────────────────────────────────
if [[ ! -f "$COMMON_ENV_SH" ]]; then
  echo "[error] shared script not found: $COMMON_ENV_SH" >&2
  exit 1
fi
# shellcheck source=scripts/lib/common-env.sh
source "$COMMON_ENV_SH"
prepare_uv_env >/dev/null || exit 1

# ── 환경 변수 기본값 ────────────────────────────────────────────────────────
export AGENT_COMPANY_API_HOST="${AGENT_COMPANY_API_HOST:-127.0.0.1}"
export AGENT_COMPANY_API_PORT="${AGENT_COMPANY_API_PORT:-4070}"
export AGENT_COMPANY_GUIDELINE_PATH="${AGENT_COMPANY_GUIDELINE_PATH:-$ROOT_DIR/AGENTS.md}"
export AGENT_COMPANY_RAG_ENGINE_ROOT="${AGENT_COMPANY_RAG_ENGINE_ROOT:-$ROOT_DIR/rag-engine}"
export AGENT_COMPANY_RAG_REINDEX_ON_INIT="${AGENT_COMPANY_RAG_REINDEX_ON_INIT:-true}"
if [[ "$DEV_MODE" != "true" ]]; then
  export AGENT_COMPANY_WEB_DIST_DIR="${AGENT_COMPANY_WEB_DIST_DIR:-$ROOT_DIR/web/dist}"
fi

SERVER_URL="http://${AGENT_COMPANY_API_HOST}:${AGENT_COMPANY_API_PORT}"
PID_FILE="/tmp/agent-company-${AGENT_COMPANY_API_PORT}.pid"

# ── 바이너리 결정 ────────────────────────────────────────────────────────────
if [[ "$DEV_MODE" == "true" ]]; then
  echo "[agent-company] dev 모드 — debug 빌드 중..."
  cargo build --manifest-path "$ROOT_DIR/mcp-server/Cargo.toml" 2>&1
  SERVER_BIN="$ROOT_DIR/mcp-server/target/debug/mcp-server"
  WITH_WEB="true"
else
  SERVER_BIN="$ROOT_DIR/bin/mcp-server"
  [[ ! -x "$SERVER_BIN" ]] && SERVER_BIN="$ROOT_DIR/mcp-server/target/release/mcp-server"
  [[ ! -x "$SERVER_BIN" ]] && SERVER_BIN="$ROOT_DIR/mcp-server/target/debug/mcp-server"
  if [[ ! -x "$SERVER_BIN" ]]; then
    echo "[agent-company] 바이너리를 찾지 못했습니다. release 빌드 중..."
    cargo build --manifest-path "$ROOT_DIR/mcp-server/Cargo.toml" --release 2>&1
    SERVER_BIN="$ROOT_DIR/mcp-server/target/release/mcp-server"
  fi
  WITH_WEB="false"
fi

if [[ ! -x "$SERVER_BIN" ]]; then
  echo "[error] mcp-server 바이너리를 찾지 못했습니다: $SERVER_BIN" >&2
  exit 1
fi

# ── 이미 실행 중인지 확인 ────────────────────────────────────────────────────
if [[ -f "$PID_FILE" ]]; then
  OLD_PID="$(cat "$PID_FILE" 2>/dev/null || true)"
  if [[ -n "$OLD_PID" ]] && kill -0 "$OLD_PID" 2>/dev/null; then
    echo "[agent-company] 이미 실행 중입니다 (PID=$OLD_PID, port=$AGENT_COMPANY_API_PORT)"
    echo "[agent-company] 종료하려면: scripts/agent-company stop"
    exit 1
  fi
  rm -f "$PID_FILE"
fi

# ── 정리 함수 (모든 종료 경로에서 호출) ────────────────────────────────────
_CLEANUP_DONE="false"
SERVER_PID=""

cleanup() {
  [[ "$_CLEANUP_DONE" == "true" ]] && return 0
  _CLEANUP_DONE="true"

  echo ""
  echo "[agent-company] 종료 신호 수신 — 리소스 정리 중..."

  rm -f "$PID_FILE"

  if [[ -z "$SERVER_PID" ]] || ! kill -0 "$SERVER_PID" 2>/dev/null; then
    echo "[agent-company] 종료 완료 (프로세스 없음)"
    return 0
  fi

  # 1단계: mcp-server의 자식 프로세스들(web dev server, CLI 에이전트 등) 먼저 SIGTERM
  pkill -TERM -P "$SERVER_PID" 2>/dev/null || true

  # 2단계: mcp-server 자체에 SIGTERM (graceful shutdown — runtime loop 중지)
  kill -TERM "$SERVER_PID" 2>/dev/null || true

  # 3단계: 최대 8초 대기
  local waited=0
  while kill -0 "$SERVER_PID" 2>/dev/null && [[ $waited -lt 80 ]]; do
    sleep 0.1
    (( waited++ )) || true
  done

  # 4단계: 아직 살아있으면 강제 종료
  if kill -0 "$SERVER_PID" 2>/dev/null; then
    echo "[agent-company] 응답 없음 — 강제 종료..."
    pkill -9 -P "$SERVER_PID" 2>/dev/null || true
    kill -9 "$SERVER_PID" 2>/dev/null || true
    sleep 0.3
  fi

  echo "[agent-company] 종료 완료"
}

# INT(Ctrl+C) / TERM(kill) / HUP(터미널 세션 끊김) / EXIT(스크립트 종료)
trap cleanup INT TERM HUP EXIT

# ── 서버 시작 ────────────────────────────────────────────────────────────────
echo "[agent-company] 서버 시작 중..."
echo "[agent-company] API: $SERVER_URL"
echo "[agent-company] 헬스체크: $SERVER_URL/api/runtime/health"
if [[ "$DEV_MODE" == "true" ]]; then
  echo "[agent-company] Web: http://127.0.0.1:5173 (Vite dev server)"
fi
echo "[agent-company] 종료: Ctrl+C  또는  scripts/agent-company stop"
echo ""

# set -u 환경에서 빈 배열 전개 버그를 피하기 위해 분기로 처리
if [[ "$WITH_WEB" == "true" ]]; then
  "$SERVER_BIN" "--with-web" &
else
  "$SERVER_BIN" &
fi
SERVER_PID="$!"

# PID 파일 기록 (다른 터미널에서 stop 명령으로 종료 가능)
echo "$SERVER_PID" > "$PID_FILE"

# ── 헬스체크 후 브라우저 오픈 ────────────────────────────────────────────────
if [[ "$OPEN_BROWSER" == "true" ]] && command -v curl >/dev/null 2>&1; then
  for _ in $(seq 1 50); do
    if curl -sS -o /dev/null "$SERVER_URL/api/runtime/health" 2>/dev/null; then
      break
    fi
    sleep 0.2
    # 서버가 조기 종료된 경우 대기 중단
    kill -0 "$SERVER_PID" 2>/dev/null || break
  done
fi

if [[ "$OPEN_BROWSER" == "true" ]]; then
  _url="$SERVER_URL"
  [[ "$DEV_MODE" == "true" ]] && _url="http://127.0.0.1:5173"
  if command -v open >/dev/null 2>&1; then
    open "$_url" >/dev/null 2>&1 || true
  elif command -v xdg-open >/dev/null 2>&1; then
    xdg-open "$_url" >/dev/null 2>&1 || true
  fi
fi

# ── 서버가 끝날 때까지 대기 (foreground 유지) ──────────────────────────────
wait "$SERVER_PID" 2>/dev/null || true
