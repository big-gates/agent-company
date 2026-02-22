"""API 키 자동 감지, 로컬 CLI 감지, 프로바이더 선택."""

from __future__ import annotations

import os
import shutil
import subprocess
from enum import Enum
from pathlib import Path


# ── Enum ────────────────────────────────────────────────────────────────────

class EmbedProvider(str, Enum):
    """임베딩 프로바이더 우선순위: OpenAI > Gemini > local.

    - Anthropic: 공개 임베딩 API 없음 → 제외
    - CLI: 벡터 출력 불가 → API 키 기반만 지원
    """
    OPENAI = "openai"      # OPENAI_API_KEY
    GEMINI = "gemini"      # GEMINI_API_KEY / GOOGLE_API_KEY
    LOCAL = "local"        # sentence-transformers BAAI/bge-m3 (폴백)


class LLMProvider(str, Enum):
    """컨텍스트 헤더용 LLM 우선순위: OpenAI > Anthropic > Gemini.

    각 제공사마다 API 키 → 로컬 CLI 순.
    """
    OPENAI_API = "openai-api"            # OPENAI_API_KEY
    OPENAI_CLI = "openai-cli"            # `codex` CLI (구독 로그인)
    ANTHROPIC_API = "anthropic-api"      # ANTHROPIC_API_KEY
    ANTHROPIC_CLI = "anthropic-cli"      # `claude` CLI (구독 로그인)
    GEMINI_API = "gemini-api"            # GEMINI_API_KEY / GOOGLE_API_KEY
    GEMINI_CLI = "gemini-cli"            # `gemini` CLI (구독 로그인)
    NONE = "none"


# ── 환경변수 헬퍼 ────────────────────────────────────────────────────────────

def _env(*keys: str) -> str | None:
    for k in keys:
        v = os.environ.get(k, "").strip()
        if v:
            return v
    return None


def _load_dotenv() -> None:
    env_path = Path(__file__).parent.parent / ".env"
    if not env_path.exists():
        return
    with open(env_path, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, _, value = line.partition("=")
            key = key.strip()
            value = value.strip().strip('"').strip("'")
            if key and key not in os.environ:
                os.environ[key] = value


_load_dotenv()


# ── CLI 감지 ─────────────────────────────────────────────────────────────────

def _cli_probe(cmd: list[str], timeout: int = 5) -> bool:
    if not shutil.which(cmd[0]):
        return False
    try:
        return subprocess.run(cmd, capture_output=True, timeout=timeout).returncode == 0
    except Exception:
        return False


def codex_cli_available() -> bool:
    return _cli_probe(["codex", "--version"])


def claude_cli_available() -> bool:
    return _cli_probe(["claude", "--version"])


def gemini_cli_available() -> bool:
    return _cli_probe(["gemini", "--version"])


# ── 프로바이더 감지 ──────────────────────────────────────────────────────────

def detect_embed_provider() -> EmbedProvider:
    """임베딩: OpenAI(API) > Gemini(API) > local.

    CLI는 벡터 출력 불가 → API 키만 확인.
    """
    if _env("OPENAI_API_KEY"):
        return EmbedProvider.OPENAI
    if _env("GEMINI_API_KEY", "GOOGLE_API_KEY"):
        return EmbedProvider.GEMINI
    return EmbedProvider.LOCAL


def detect_llm_provider() -> LLMProvider:
    """컨텍스트 헤더: OpenAI > Anthropic > Gemini (API 키 → CLI 순)."""
    # 1. OpenAI
    if _env("OPENAI_API_KEY"):
        return LLMProvider.OPENAI_API
    if codex_cli_available():
        return LLMProvider.OPENAI_CLI
    # 2. Anthropic
    if _env("ANTHROPIC_API_KEY"):
        return LLMProvider.ANTHROPIC_API
    if claude_cli_available():
        return LLMProvider.ANTHROPIC_CLI
    # 3. Gemini
    if _env("GEMINI_API_KEY", "GOOGLE_API_KEY"):
        return LLMProvider.GEMINI_API
    if gemini_cli_available():
        return LLMProvider.GEMINI_CLI
    return LLMProvider.NONE


# ── 키 접근자 ────────────────────────────────────────────────────────────────

def get_openai_key() -> str:
    key = _env("OPENAI_API_KEY")
    if not key:
        raise ValueError("OPENAI_API_KEY 환경변수가 필요합니다.")
    return key


def get_gemini_key() -> str:
    key = _env("GEMINI_API_KEY", "GOOGLE_API_KEY")
    if not key:
        raise ValueError("GEMINI_API_KEY 또는 GOOGLE_API_KEY 환경변수가 필요합니다.")
    return key


def get_anthropic_key() -> str:
    key = _env("ANTHROPIC_API_KEY")
    if not key:
        raise ValueError("ANTHROPIC_API_KEY 환경변수가 필요합니다.")
    return key
