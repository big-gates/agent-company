"""Anthropic Contextual Retrieval 방식 컨텍스트 헤더 생성."""

from __future__ import annotations

from .auth import LLMProvider, detect_llm_provider, get_anthropic_key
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


class ContextHeaderGenerator:
    def __init__(self) -> None:
        import anthropic
        self._client = anthropic.Anthropic(api_key=get_anthropic_key())

    def generate(self, chunk: Chunk) -> str:
        prompt = _PROMPT_TEMPLATE.format(
            source_path=chunk.source_path,
            section_path=chunk.section_path,
            chunk_text=chunk.text[:800],  # 비용 절감: 앞 800자만
        )
        message = self._client.messages.create(
            model="claude-haiku-4-5-20251001",
            max_tokens=100,
            messages=[{"role": "user", "content": prompt}],
        )
        return message.content[0].text.strip()

    def prepend_header(self, chunk: Chunk) -> str:
        """청크 텍스트 앞에 컨텍스트 헤더를 붙인 전체 텍스트 반환."""
        header = self.generate(chunk)
        return f"[{header}]\n\n{chunk.text}"


def build_context_header_generator() -> ContextHeaderGenerator | None:
    """ANTHROPIC_API_KEY 있으면 생성기 반환, 없으면 None."""
    if detect_llm_provider() == LLMProvider.ANTHROPIC:
        return ContextHeaderGenerator()
    return None
