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
COMMON_ENV_SH="$SCRIPT_DIR/lib/common-env.sh"
OUTPUT_ROOT="${OUTPUT_ROOT:-$ROOT_DIR/dist}"
BUNDLE_NAME="${BUNDLE_NAME:-agent-company-local}"
BUNDLE_DIR="$OUTPUT_ROOT/$BUNDLE_NAME"
ARCHIVE_PATH="$OUTPUT_ROOT/${BUNDLE_NAME}.tar.gz"
NPM_PACKAGE_NAME="${NPM_PACKAGE_NAME:-agent-company-local}"
PACKAGE_VERSION="${PACKAGE_VERSION:-1.0.0-local}"

if [[ ! -f "$COMMON_ENV_SH" ]]; then
  echo "[error] shared script not found: $COMMON_ENV_SH" >&2
  exit 1
fi
# shellcheck source=scripts/lib/common-env.sh
source "$COMMON_ENV_SH"
prepare_uv_env >/dev/null || exit 1
UV_BIN="$AGENT_COMPANY_UV_BIN"

require_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "[error] required command not found: $1" >&2
    exit 1
  fi
}

require_cmd npm
require_cmd cargo
require_cmd rsync
require_cmd tar

mkdir -p "$OUTPUT_ROOT"
rm -rf "$BUNDLE_DIR"
mkdir -p "$BUNDLE_DIR" "$BUNDLE_DIR/bin" "$BUNDLE_DIR/scripts" "$BUNDLE_DIR/scripts/lib" "$BUNDLE_DIR/web/dist"

echo "[1/6] build web"
npm --prefix "$ROOT_DIR/web" ci
npm --prefix "$ROOT_DIR/web" run build

echo "[2/6] build mcp-server (release)"
cargo build --manifest-path "$ROOT_DIR/mcp-server/Cargo.toml" --release

echo "[3/6] sync rag-engine deps"
"$UV_BIN" sync --project "$ROOT_DIR/rag-engine" --frozen

echo "[4/6] copy runtime files"
cp "$ROOT_DIR/AGENTS.md" "$BUNDLE_DIR/AGENTS.md"
cp "$ROOT_DIR/README.md" "$BUNDLE_DIR/README.md"

rsync -a "$ROOT_DIR/knowledge-base/" "$BUNDLE_DIR/knowledge-base/"
rsync -a "$ROOT_DIR/rag-agent-core/" "$BUNDLE_DIR/rag-agent-core/"
rsync -a \
  --exclude '.venv' \
  --exclude 'data' \
  --exclude '__pycache__' \
  --exclude '.pytest_cache' \
  "$ROOT_DIR/rag-engine/" "$BUNDLE_DIR/rag-engine/"

rsync -a "$ROOT_DIR/web/dist/" "$BUNDLE_DIR/web/dist/"
cp "$ROOT_DIR/web/.env.example" "$BUNDLE_DIR/web/.env.example"

cp "$ROOT_DIR/mcp-server/target/release/mcp-server" "$BUNDLE_DIR/bin/mcp-server"
cp "$ROOT_DIR/scripts/agent-company" "$BUNDLE_DIR/bin/agent-company"
cp "$ROOT_DIR/scripts/run-local.sh" "$BUNDLE_DIR/scripts/run-local.sh"
cp "$ROOT_DIR/scripts/reindex-rag.sh" "$BUNDLE_DIR/scripts/reindex-rag.sh"
cp "$ROOT_DIR/scripts/lib/common-env.sh" "$BUNDLE_DIR/scripts/lib/common-env.sh"

chmod +x \
  "$BUNDLE_DIR/bin/mcp-server" \
  "$BUNDLE_DIR/bin/agent-company" \
  "$BUNDLE_DIR/scripts/run-local.sh" \
  "$BUNDLE_DIR/scripts/reindex-rag.sh"

echo "[5/7] write bundle package metadata"
cat > "$BUNDLE_DIR/package.json" <<EOF
{
  "name": "$NPM_PACKAGE_NAME",
  "version": "$PACKAGE_VERSION",
  "private": false,
  "description": "Portable local bundle for Virtual AI Agent Company",
  "bin": {
    "agent-company": "bin/agent-company"
  }
}
EOF

echo "[6/7] write bundle env template"
cat > "$BUNDLE_DIR/.env.example" <<'ENVEOF'
# Core runtime
AGENT_COMPANY_API_HOST=127.0.0.1
AGENT_COMPANY_API_PORT=4070
AGENT_COMPANY_GUIDELINE_PATH=./AGENTS.md
# Optional: explicit static web dist path
# AGENT_COMPANY_WEB_DIST_DIR=./web/dist
ENVEOF

echo "[7/7] create tar.gz"
rm -f "$ARCHIVE_PATH"
tar -C "$OUTPUT_ROOT" -czf "$ARCHIVE_PATH" "$BUNDLE_NAME"

echo "[done] bundle dir: $BUNDLE_DIR"
echo "[done] archive:    $ARCHIVE_PATH"
