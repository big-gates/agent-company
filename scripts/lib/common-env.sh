#!/usr/bin/env bash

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

path_contains_dir() {
  local target="$1"
  local path_value="${2:-${PATH:-}}"
  case ":$path_value:" in
    *":$target:"*) return 0 ;;
    *) return 1 ;;
  esac
}

prepend_path_dir_if_exists() {
  local target="$1"
  [[ -d "$target" ]] || return 0
  if path_contains_dir "$target"; then
    return 0
  fi
  if [[ -n "${PATH:-}" ]]; then
    PATH="$target:${PATH}"
  else
    PATH="$target"
  fi
  export PATH
}

move_path_dir_to_front_if_exists() {
  local target="$1"
  [[ -d "$target" ]] || return 0

  local rebuilt=""
  local entry=""
  local old_ifs="$IFS"
  IFS=':'
  for entry in ${PATH:-}; do
    [[ -z "$entry" || "$entry" == "$target" ]] && continue
    if [[ -n "$rebuilt" ]]; then
      rebuilt="${rebuilt}:$entry"
    else
      rebuilt="$entry"
    fi
  done
  IFS="$old_ifs"

  if [[ -n "$rebuilt" ]]; then
    PATH="${target}:$rebuilt"
  else
    PATH="$target"
  fi
  export PATH
}

append_path_dir_if_exists() {
  local target="$1"
  [[ -d "$target" ]] || return 0
  if path_contains_dir "$target"; then
    return 0
  fi
  if [[ -n "${PATH:-}" ]]; then
    PATH="${PATH}:$target"
  else
    PATH="$target"
  fi
  export PATH
}

init_standard_path() {
  local home_dir=""
  home_dir="$(resolve_user_home_dir || true)"

  append_path_dir_if_exists "/usr/local/bin"
  append_path_dir_if_exists "/opt/homebrew/bin"
  if [[ -n "$home_dir" ]]; then
    append_path_dir_if_exists "$home_dir/.local/bin"
    append_path_dir_if_exists "$home_dir/.cargo/bin"
  fi
}

resolve_uv_bin() {
  local configured="${AGENT_COMPANY_UV_BIN:-}"
  if [[ -n "$configured" ]]; then
    if [[ "$configured" == */* ]]; then
      if [[ -x "$configured" ]]; then
        printf '%s\n' "$configured"
        return 0
      fi
      echo "[error] AGENT_COMPANY_UV_BIN is not executable: $configured" >&2
      return 1
    fi
    init_standard_path
    local configured_discovered=""
    configured_discovered="$(command -v "$configured" || true)"
    if [[ -n "$configured_discovered" ]]; then
      printf '%s\n' "$configured_discovered"
      return 0
    fi
    echo "[error] AGENT_COMPANY_UV_BIN command not found in PATH: $configured" >&2
    return 1
  fi

  init_standard_path

  local discovered=""
  discovered="$(command -v uv || true)"
  if [[ -n "$discovered" ]]; then
    printf '%s\n' "$discovered"
    return 0
  fi

  echo "[error] uv not found. Set AGENT_COMPANY_UV_BIN or install uv in PATH." >&2
  return 1
}

prepare_uv_env() {
  local uv_bin=""
  uv_bin="$(resolve_uv_bin || return 1)"

  local uv_dir=""
  uv_dir="$(dirname "$uv_bin")"
  move_path_dir_to_front_if_exists "$uv_dir"

  export AGENT_COMPANY_UV_BIN="$uv_bin"
  printf '%s\n' "$uv_bin"
}
