"""API 키 자동 감지, 로컬 CLI 감지, 프로바이더 선택."""

from __future__ import annotations

import os
import shutil
import subprocess
from enum import Enum
from functools import lru_cache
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
    """컨텍스트 헤더용 LLM 제공자."""
    OPENAI_API = "openai-api"            # OPENAI_API_KEY
    OPENAI_CLI = "openai-cli"            # `codex` CLI (구독 로그인)
    ANTHROPIC_API = "anthropic-api"      # ANTHROPIC_API_KEY
    ANTHROPIC_CLI = "anthropic-cli"      # `claude` CLI (구독 로그인)
    GEMINI_API = "gemini-api"            # GEMINI_API_KEY / GOOGLE_API_KEY
    GEMINI_CLI = "gemini-cli"            # `gemini` CLI (구독 로그인)
    NONE = "none"


# ── 환경변수 헬퍼 ────────────────────────────────────────────────────────────

_TRUTHY = {"1", "true", "yes", "on"}


def _env(*keys: str) -> str | None:
    for k in keys:
        v = os.environ.get(k, "").strip()
        if v:
            return v
    return None


def _env_bool(key: str, default: bool = False) -> bool:
    raw = os.environ.get(key)
    if raw is None:
        return default
    return raw.strip().lower() in _TRUTHY


def _parse_llm_provider(raw: str) -> LLMProvider:
    value = raw.strip().lower()
    aliases = {
        "none": LLMProvider.NONE,
        "openai": LLMProvider.OPENAI_API,
        "openai-api": LLMProvider.OPENAI_API,
        "openai-cli": LLMProvider.OPENAI_CLI,
        "anthropic": LLMProvider.ANTHROPIC_API,
        "anthropic-api": LLMProvider.ANTHROPIC_API,
        "anthropic-cli": LLMProvider.ANTHROPIC_CLI,
        "gemini": LLMProvider.GEMINI_API,
        "gemini-api": LLMProvider.GEMINI_API,
        "gemini-cli": LLMProvider.GEMINI_CLI,
    }
    provider = aliases.get(value)
    if provider is None:
        allowed = ", ".join(sorted(aliases.keys()))
        raise ValueError(
            "RAG_ENGINE_CONTEXT_HEADER_PROVIDER 값이 올바르지 않습니다. "
            f"허용값: {allowed}, auto"
        )
    return provider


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


def _sync_hf_token_env() -> None:
    """HF 토큰 alias를 동기화해 라이브러리/런타임 편차를 줄인다."""
    hf = _env("HF_TOKEN")
    hub = _env("HUGGINGFACE_HUB_TOKEN")
    legacy = _env("HUGGINGFACEHUB_API_TOKEN")

    if legacy and not hf:
        os.environ["HF_TOKEN"] = legacy
        hf = legacy
    if legacy and not hub:
        os.environ["HUGGINGFACE_HUB_TOKEN"] = legacy
        hub = legacy

    if hf and not hub:
        os.environ["HUGGINGFACE_HUB_TOKEN"] = hf
    elif hub and not hf:
        os.environ["HF_TOKEN"] = hub


_sync_hf_token_env()


def hf_token_configured() -> bool:
    return bool(_env("HF_TOKEN", "HUGGINGFACE_HUB_TOKEN", "HUGGINGFACEHUB_API_TOKEN"))


def hf_token_required() -> bool:
    """로컬 임베딩 실행 시 HF 토큰 필수 여부."""
    return _env_bool("RAG_ENGINE_REQUIRE_HF_TOKEN", default=False)


def local_embedder_hf_warning(embed_provider: EmbedProvider) -> str | None:
    if embed_provider != EmbedProvider.LOCAL or hf_token_configured():
        return None
    return (
        "HF_TOKEN 미설정: Hugging Face Hub 비인증 요청으로 속도 제한/다운로드 지연이 "
        "발생할 수 있습니다. 권장: HF_TOKEN(또는 HUGGINGFACE_HUB_TOKEN) 설정"
    )


def local_embedder_hf_error(embed_provider: EmbedProvider) -> str | None:
    if embed_provider != EmbedProvider.LOCAL:
        return None
    if not hf_token_required() or hf_token_configured():
        return None
    return (
        "RAG_ENGINE_REQUIRE_HF_TOKEN=1 이지만 "
        "HF_TOKEN/HUGGINGFACE_HUB_TOKEN/HUGGINGFACEHUB_API_TOKEN이 설정되지 않았습니다."
    )


# ── CLI 감지 ─────────────────────────────────────────────────────────────────

_WELL_KNOWN_CLI_DIRS: tuple[Path, ...] = (
    Path("/opt/homebrew/bin"),
    Path("/usr/local/bin"),
    Path.home() / ".local/bin",
)


def _is_executable(path: Path) -> bool:
    return path.is_file() and os.access(path, os.X_OK)


@lru_cache(maxsize=None)
def _resolve_cli_path(binary: str, override_env_key: str | None = None) -> str | None:
    if override_env_key:
        override = _env(override_env_key)
        if override:
            override_path = Path(override).expanduser()
            if _is_executable(override_path):
                return str(override_path)
            return None

    if found := shutil.which(binary):
        return found

    for base_dir in _WELL_KNOWN_CLI_DIRS:
        candidate = base_dir / binary
        if _is_executable(candidate):
            return str(candidate)
    return None


def _cli_probe(binary_path: str | None, timeout: int = 5) -> bool:
    if not binary_path:
        return False
    try:
        return (
            subprocess.run(
                [binary_path, "--version"], capture_output=True, timeout=timeout
            ).returncode
            == 0
        )
    except Exception:
        return False


def get_codex_cli_path() -> str | None:
    return _resolve_cli_path("codex", "RAG_ENGINE_CODEX_BIN")


def get_claude_cli_path() -> str | None:
    return _resolve_cli_path("claude", "RAG_ENGINE_CLAUDE_BIN")


def get_gemini_cli_path() -> str | None:
    return _resolve_cli_path("gemini", "RAG_ENGINE_GEMINI_BIN")


def codex_cli_available() -> bool:
    return _cli_probe(get_codex_cli_path())


def claude_cli_available() -> bool:
    return _cli_probe(get_claude_cli_path())


def gemini_cli_available() -> bool:
    return _cli_probe(get_gemini_cli_path())


def llm_cli_fallback_enabled() -> bool:
    """컨텍스트 헤더 CLI fallback 활성 여부."""
    return _env_bool("RAG_ENGINE_ENABLE_LLM_CLI_FALLBACK", default=False)


def hf_token_available() -> bool:
    """Hugging Face 인증 토큰 존재 여부."""
    return _env("HF_TOKEN", "HUGGINGFACE_HUB_TOKEN", "HUGGINGFACEHUB_API_TOKEN") is not None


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
    """컨텍스트 헤더 제공자 감지.

    기본 정책: OpenAI/Anthropic/Gemini API 키 기반 감지만 사용.
    CLI fallback은 RAG_ENGINE_ENABLE_LLM_CLI_FALLBACK=1 일 때만 사용.
    강제 지정: RAG_ENGINE_CONTEXT_HEADER_PROVIDER (auto|none|*-api|*-cli)
    """
    forced_provider = _env("RAG_ENGINE_CONTEXT_HEADER_PROVIDER")
    if forced_provider and forced_provider.strip().lower() != "auto":
        provider = _parse_llm_provider(forced_provider)
        if provider == LLMProvider.OPENAI_API and not _env("OPENAI_API_KEY"):
            raise ValueError(
                "RAG_ENGINE_CONTEXT_HEADER_PROVIDER=openai-api 이지만 OPENAI_API_KEY가 없습니다."
            )
        if provider == LLMProvider.ANTHROPIC_API and not _env("ANTHROPIC_API_KEY"):
            raise ValueError(
                "RAG_ENGINE_CONTEXT_HEADER_PROVIDER=anthropic-api 이지만 ANTHROPIC_API_KEY가 없습니다."
            )
        if provider == LLMProvider.GEMINI_API and not _env("GEMINI_API_KEY", "GOOGLE_API_KEY"):
            raise ValueError(
                "RAG_ENGINE_CONTEXT_HEADER_PROVIDER=gemini-api 이지만 GEMINI_API_KEY/GOOGLE_API_KEY가 없습니다."
            )
        if provider == LLMProvider.OPENAI_CLI and not codex_cli_available():
            raise ValueError(
                "RAG_ENGINE_CONTEXT_HEADER_PROVIDER=openai-cli 이지만 codex CLI를 찾을 수 없습니다."
            )
        if provider == LLMProvider.ANTHROPIC_CLI and not claude_cli_available():
            raise ValueError(
                "RAG_ENGINE_CONTEXT_HEADER_PROVIDER=anthropic-cli 이지만 claude CLI를 찾을 수 없습니다."
            )
        if provider == LLMProvider.GEMINI_CLI and not gemini_cli_available():
            raise ValueError(
                "RAG_ENGINE_CONTEXT_HEADER_PROVIDER=gemini-cli 이지만 gemini CLI를 찾을 수 없습니다."
            )
        return provider

    # 1) API key 우선 감지 (PATH 영향 제거)
    if _env("OPENAI_API_KEY"):
        return LLMProvider.OPENAI_API
    if _env("ANTHROPIC_API_KEY"):
        return LLMProvider.ANTHROPIC_API
    if _env("GEMINI_API_KEY", "GOOGLE_API_KEY"):
        return LLMProvider.GEMINI_API

    # 2) CLI fallback은 명시적으로 활성화된 경우에만 감지
    if not llm_cli_fallback_enabled():
        return LLMProvider.NONE

    if codex_cli_available():
        return LLMProvider.OPENAI_CLI
    if claude_cli_available():
        return LLMProvider.ANTHROPIC_CLI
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
