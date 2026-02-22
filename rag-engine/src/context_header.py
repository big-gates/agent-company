"""컨텍스트 헤더 생성 — Anthropic > OpenAI > Gemini 캐스케이드.

각 제공사마다 API 키 → 로컬 CLI 순으로 자동 시도.
"""

from __future__ import annotations

import subprocess
from abc import ABC, abstractmethod

from .auth import (
    LLMProvider,
    detect_llm_provider,
    get_anthropic_key,
    get_gemini_key,
    get_openai_key,
)
from .chunker import Chunk

_PROMPT_TEMPLATE = """\
다음은 문서의 일부 청크입니다. 이 청크가 RAG 검색에서 잘 검색되도록
50자 이내의 한 줄 컨텍스트 헤더를 한국어로 작성하세요.
헤더는 "문서명 > 섹션 > 핵심 주제" 형식으로 작성합니다.

문서 경로: {source_path}
섹션: {section_path}
청크 내용:
{chunk_text}

컨텍스트 헤더 (한 줄만):"""


def _make_prompt(chunk: Chunk) -> str:
    return _PROMPT_TEMPLATE.format(
        source_path=chunk.source_path,
        section_path=chunk.section_path,
        chunk_text=chunk.text[:800],
    )


# ── 추상 기반 ────────────────────────────────────────────────────────────────

class BaseHeaderGenerator(ABC):
    provider_name: str = ""

    @abstractmethod
    def _call(self, prompt: str) -> str: ...

    def generate(self, chunk: Chunk) -> str:
        return self._call(_make_prompt(chunk)).strip()

    def prepend_header(self, chunk: Chunk) -> str:
        header = self.generate(chunk)
        return f"[{header}]\n\n{chunk.text}"


# ── API 기반 ─────────────────────────────────────────────────────────────────

class AnthropicAPIGenerator(BaseHeaderGenerator):
    provider_name = "anthropic-api"

    def __init__(self) -> None:
        import anthropic
        self._client = anthropic.Anthropic(api_key=get_anthropic_key())

    def _call(self, prompt: str) -> str:
        msg = self._client.messages.create(
            model="claude-haiku-4-5-20251001",
            max_tokens=100,
            messages=[{"role": "user", "content": prompt}],
        )
        return msg.content[0].text


class OpenAIAPIGenerator(BaseHeaderGenerator):
    provider_name = "openai-api"

    def __init__(self) -> None:
        from openai import OpenAI
        self._client = OpenAI(api_key=get_openai_key())

    def _call(self, prompt: str) -> str:
        resp = self._client.chat.completions.create(
            model="gpt-4o-mini",
            max_tokens=100,
            messages=[{"role": "user", "content": prompt}],
        )
        return resp.choices[0].message.content or ""


class GeminiAPIGenerator(BaseHeaderGenerator):
    provider_name = "gemini-api"

    def __init__(self) -> None:
        import google.generativeai as genai
        genai.configure(api_key=get_gemini_key())
        self._model = genai.GenerativeModel("gemini-2.0-flash")

    def _call(self, prompt: str) -> str:
        resp = self._model.generate_content(
            prompt,
            generation_config={"max_output_tokens": 100},
        )
        return resp.text


# ── CLI 기반 ─────────────────────────────────────────────────────────────────

class _CLIGenerator(BaseHeaderGenerator):
    """서브프로세스로 로컬 CLI를 호출하는 공통 기반."""

    # 하위 클래스에서 정의: [cmd, ...flag_template...]
    # {prompt} 플레이스홀더에 프롬프트가 삽입됨
    _cmd_template: list[str] = []
    _timeout: int = 30

    def _call(self, prompt: str) -> str:
        cmd = [p.replace("{prompt}", prompt) for p in self._cmd_template]
        result = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=self._timeout,
        )
        if result.returncode != 0:
            raise RuntimeError(
                f"{self.provider_name} CLI 오류: {result.stderr[:200]}"
            )
        return result.stdout.strip()


class ClaudeCLIGenerator(_CLIGenerator):
    """claude CLI (Claude Code) — 구독 로그인 상태에서 API 키 없이 사용."""
    provider_name = "anthropic-cli"
    # `claude -p "prompt"` : non-interactive print mode
    _cmd_template = ["claude", "-p", "{prompt}"]


class CodexCLIGenerator(_CLIGenerator):
    """codex CLI (OpenAI Codex CLI) — 구독 로그인 상태에서 API 키 없이 사용."""
    provider_name = "openai-cli"
    # `codex --quiet "prompt"` : non-interactive quiet mode
    _cmd_template = ["codex", "--quiet", "{prompt}"]


class GeminiCLIGenerator(_CLIGenerator):
    """gemini CLI (Google Gemini CLI) — 구독 로그인 상태에서 API 키 없이 사용."""
    provider_name = "gemini-cli"
    # `gemini -p "prompt"` : non-interactive print mode
    _cmd_template = ["gemini", "-p", "{prompt}"]


# ── 팩토리 ───────────────────────────────────────────────────────────────────

_PROVIDER_MAP: dict[LLMProvider, type[BaseHeaderGenerator]] = {
    LLMProvider.ANTHROPIC_API: AnthropicAPIGenerator,
    LLMProvider.ANTHROPIC_CLI: ClaudeCLIGenerator,
    LLMProvider.OPENAI_API: OpenAIAPIGenerator,
    LLMProvider.OPENAI_CLI: CodexCLIGenerator,
    LLMProvider.GEMINI_API: GeminiAPIGenerator,
    LLMProvider.GEMINI_CLI: GeminiCLIGenerator,
}


def build_context_header_generator() -> BaseHeaderGenerator | None:
    """우선순위에 따라 사용 가능한 헤더 생성기 반환.

    우선순위: Anthropic(API→CLI) > OpenAI(API→CLI) > Gemini(API→CLI) > None
    """
    provider = detect_llm_provider()
    cls = _PROVIDER_MAP.get(provider)
    if cls is None:
        return None
    return cls()
