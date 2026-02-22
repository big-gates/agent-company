"""API 키 자동 감지 및 임베딩 프로바이더 선택."""

from __future__ import annotations

import os
from enum import Enum
from pathlib import Path


class EmbedProvider(str, Enum):
    GEMINI = "gemini"
    OPENAI = "openai"
    LOCAL = "local"


class LLMProvider(str, Enum):
    ANTHROPIC = "anthropic"
    NONE = "none"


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


def detect_embed_provider() -> EmbedProvider:
    """우선순위: Gemini > OpenAI > local."""
    if _env("GEMINI_API_KEY", "GOOGLE_API_KEY"):
        return EmbedProvider.GEMINI
    if _env("OPENAI_API_KEY"):
        return EmbedProvider.OPENAI
    return EmbedProvider.LOCAL


def detect_llm_provider() -> LLMProvider:
    """컨텍스트 헤더 생성용 LLM 감지."""
    if _env("ANTHROPIC_API_KEY"):
        return LLMProvider.ANTHROPIC
    return LLMProvider.NONE


def get_gemini_key() -> str:
    key = _env("GEMINI_API_KEY", "GOOGLE_API_KEY")
    if not key:
        raise ValueError("GEMINI_API_KEY 또는 GOOGLE_API_KEY 환경변수가 필요합니다.")
    return key


def get_openai_key() -> str:
    key = _env("OPENAI_API_KEY")
    if not key:
        raise ValueError("OPENAI_API_KEY 환경변수가 필요합니다.")
    return key


def get_anthropic_key() -> str:
    key = _env("ANTHROPIC_API_KEY")
    if not key:
        raise ValueError("ANTHROPIC_API_KEY 환경변수가 필요합니다.")
    return key
