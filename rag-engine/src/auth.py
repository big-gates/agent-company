"""API 키 자동 감지, 로컬 CLI 감지, 프로바이더 선택."""

from __future__ import annotations

import os
import shutil
import subprocess
from enum import Enum
from pathlib import Path


# ── Enum ────────────────────────────────────────────────────────────────────

class EmbedProvider(str, Enum):
    # Anthropic: 공개 임베딩 API 없음 → 제외
    OPENAI_API = "openai-api"        # OPENAI_API_KEY
    OPENAI_CLI = "openai-cli"        # `codex` CLI (구독 로그인)
    GEMINI_API = "gemini-api"        # GEMINI_API_KEY / GOOGLE_API_KEY
    GEMINI_CLI = "gemini-cli"        # `gemini` CLI (구독 → ADC)
    LOCAL = "local"                  # sentence-transformers (폴백)


class LLMProvider(str, Enum):
    # Anthropic
    ANTHROPIC_API = "anthropic-api"      # ANTHROPIC_API_KEY
    ANTHROPIC_CLI = "anthropic-cli"      # `claude` CLI (구독 로그인)
    # OpenAI
    OPENAI_API = "openai-api"            # OPENAI_API_KEY
    OPENAI_CLI = "openai-cli"            # `codex` CLI (구독 로그인)
    # Gemini
    GEMINI_API = "gemini-api"            # GEMINI_API_KEY / GOOGLE_API_KEY
    GEMINI_CLI = "gemini-cli"            # `gemini` CLI (구독 로그인)
    # 없음
    NONE = "none"


# ── 환경변수 헬퍼 ────────────────────────────────────────────────────────────

def _env(*keys: str) -> str | None:
    """여러 환경변수 이름 중 처음 값이 있는 것 반환."""
    for k in keys:
        v = os.environ.get(k, "").strip()
        if v:
            return v
    return None


def _load_dotenv() -> None:
    """rag-engine/.env 파일을 os.environ에 로드 (python-dotenv 없이)."""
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


# 모듈 임포트 시 .env 로드
_load_dotenv()


# ── CLI 감지 ─────────────────────────────────────────────────────────────────

def _cli_available(name: str) -> bool:
    """PATH에서 CLI 실행 파일이 존재하는지 확인."""
    return shutil.which(name) is not None


def _cli_probe(cmd: list[str], timeout: int = 5) -> bool:
    """CLI를 가볍게 호출해 실제로 작동하는지 확인 (--version 등)."""
    try:
        result = subprocess.run(
            cmd, capture_output=True, text=True, timeout=timeout
        )
        return result.returncode == 0
    except Exception:
        return False


def claude_cli_available() -> bool:
    """claude CLI(Claude Code)가 로그인 상태로 사용 가능한지 확인."""
    if not _cli_available("claude"):
        return False
    return _cli_probe(["claude", "--version"])


def codex_cli_available() -> bool:
    """codex CLI(OpenAI Codex CLI)가 사용 가능한지 확인."""
    if not _cli_available("codex"):
        return False
    return _cli_probe(["codex", "--version"])


def gemini_cli_available() -> bool:
    """gemini CLI(Google Gemini CLI)가 사용 가능한지 확인."""
    if not _cli_available("gemini"):
        return False
    return _cli_probe(["gemini", "--version"])


# ── 프로바이더 감지 ──────────────────────────────────────────────────────────

def detect_embed_provider() -> EmbedProvider:
    """임베딩 프로바이더 우선순위: (Anthropic 제외) OpenAI > Gemini > local.

    각 제공사마다 API 키 → 로컬 CLI 순으로 시도.
    CLI 감지 시 SDK가 로컬 인증 정보(env var / ADC)를 사용하도록 시도.
    """
    # Anthropic: 공개 임베딩 API 없음 → 건너뜀
    # 1. OpenAI
    if _env("OPENAI_API_KEY"):
        return EmbedProvider.OPENAI_API
    if codex_cli_available():
        return EmbedProvider.OPENAI_CLI
    # 2. Gemini
    if _env("GEMINI_API_KEY", "GOOGLE_API_KEY"):
        return EmbedProvider.GEMINI_API
    if gemini_cli_available():
        return EmbedProvider.GEMINI_CLI
    # 3. 로컬 폴백
    return EmbedProvider.LOCAL


def detect_llm_provider() -> LLMProvider:
    """컨텍스트 헤더용 LLM 우선순위: Anthropic > OpenAI > Gemini.

    각 제공사마다 API 키 → 로컬 CLI 순으로 시도.
    """
    # 1. Anthropic
    if _env("ANTHROPIC_API_KEY"):
        return LLMProvider.ANTHROPIC_API
    if claude_cli_available():
        return LLMProvider.ANTHROPIC_CLI
    # 2. OpenAI
    if _env("OPENAI_API_KEY"):
        return LLMProvider.OPENAI_API
    if codex_cli_available():
        return LLMProvider.OPENAI_CLI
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
