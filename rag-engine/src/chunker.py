"""마크다운 섹션 분할기 (H1/H2/H3 기준, 코드블록 보존)."""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterator

import frontmatter
import tiktoken

from .config import get_config

# cl100k_base 토크나이저 (GPT-4 / text-embedding-3 계열 호환)
_enc = tiktoken.get_encoding("cl100k_base")


def _token_len(text: str) -> int:
    return len(_enc.encode(text))


@dataclass
class Chunk:
    doc_id: str          # 파일 경로 기준 고유 ID
    chunk_index: int     # 문서 내 청크 순번
    domain: str
    source_path: str     # knowledge-base/ 상대 경로
    section_path: str    # 예: "## 역할 > ### 책임"
    text: str            # 실제 청크 텍스트
    token_count: int
    frontmatter: dict    # MD front matter 키값
    metadata: dict = field(default_factory=dict)  # 추가 메타데이터

    @property
    def chunk_id(self) -> str:
        return f"{self.doc_id}::{self.chunk_index}"


def _split_sections(md_text: str) -> list[tuple[str, str]]:
    """마크다운을 (section_header, body) 리스트로 분할.

    코드블록(```) 안에 있는 #는 헤더로 취급하지 않는다.
    """
    # 코드블록 위치 마킹
    code_block_re = re.compile(r"```.*?```", re.DOTALL)
    placeholders: dict[str, str] = {}

    def replace_code(m: re.Match) -> str:
        ph = f"\x00CB{len(placeholders)}\x00"
        placeholders[ph] = m.group(0)
        return ph

    masked = code_block_re.sub(replace_code, md_text)

    # H1/H2/H3 헤더로 분할
    header_re = re.compile(r"^(#{1,3})\s+(.+)$", re.MULTILINE)
    sections: list[tuple[str, str]] = []
    last_end = 0
    preamble = ""

    for m in header_re.finditer(masked):
        body_before = masked[last_end : m.start()].strip()
        if last_end == 0:
            preamble = body_before
        else:
            # 이전 섹션의 body에 추가
            if sections:
                prev_header, prev_body = sections[-1]
                sections[-1] = (prev_header, prev_body + "\n\n" + body_before if body_before else prev_body)
        sections.append((m.group(0), ""))
        last_end = m.end()

    # 마지막 섹션 body
    tail = masked[last_end:].strip()
    if sections:
        prev_header, prev_body = sections[-1]
        sections[-1] = (prev_header, prev_body + "\n\n" + tail if tail else prev_body)
    else:
        # 헤더 없는 문서 전체를 하나의 섹션으로
        sections = [("", preamble + "\n\n" + tail if preamble else tail)]

    # preamble이 있으면 맨 앞에 추가
    if preamble and sections and sections[0][0] != "":
        sections.insert(0, ("", preamble))

    # 코드블록 복원
    def restore(text: str) -> str:
        for ph, original in placeholders.items():
            text = text.replace(ph, original)
        return text

    return [(restore(h), restore(b)) for h, b in sections]


def _build_section_path(header: str) -> str:
    """# Title → "Title" 형태의 섹션 경로."""
    return re.sub(r"^#+\s*", "", header).strip() if header else "(preamble)"


def chunk_file(
    file_path: Path,
    domain: str,
    kb_root: Path,
) -> list[Chunk]:
    """단일 마크다운 파일을 청킹하여 Chunk 리스트 반환."""
    config = get_config()
    rules = config.chunking_for(domain)

    max_tokens: int = rules.get("max_chunk_size", 1024)
    min_tokens: int = rules.get("min_chunk_size", 100)
    overlap_tokens: int = rules.get("chunk_overlap", 64)

    raw = file_path.read_text(encoding="utf-8")
    fm = frontmatter.loads(raw)
    fm_meta: dict = dict(fm.metadata)
    body: str = fm.content

    source_rel = str(file_path.relative_to(kb_root))
    doc_id = source_rel.replace("/", "__").replace("\\", "__").replace(".md", "")

    sections = _split_sections(body)
    chunks: list[Chunk] = []
    chunk_idx = 0

    pending_header = ""
    pending_text = ""

    def flush(header: str, text: str) -> None:
        nonlocal chunk_idx
        full = (header + "\n\n" + text).strip() if header else text.strip()
        if not full:
            return
        tcount = _token_len(full)
        if tcount < min_tokens and chunks:
            # 이전 청크에 병합
            prev = chunks[-1]
            merged = prev.text + "\n\n" + full
            chunks[-1] = Chunk(
                doc_id=prev.doc_id,
                chunk_index=prev.chunk_index,
                domain=prev.domain,
                source_path=prev.source_path,
                section_path=prev.section_path,
                text=merged,
                token_count=_token_len(merged),
                frontmatter=prev.frontmatter,
                metadata=prev.metadata,
            )
            return
        # 최대 크기 초과 시 토큰 단위 슬라이딩 윈도우 분할
        if tcount > max_tokens:
            words = full.split()
            buf: list[str] = []
            buf_tokens = 0
            for w in words:
                wt = _token_len(w + " ")
                if buf_tokens + wt > max_tokens and buf:
                    chunk_text = " ".join(buf)
                    chunks.append(Chunk(
                        doc_id=doc_id,
                        chunk_index=chunk_idx,
                        domain=domain,
                        source_path=source_rel,
                        section_path=_build_section_path(header),
                        text=chunk_text,
                        token_count=_token_len(chunk_text),
                        frontmatter=fm_meta,
                    ))
                    chunk_idx += 1
                    # 오버랩: 뒤쪽 단어 유지
                    overlap_words = buf[-max(1, overlap_tokens // 4):]
                    buf = overlap_words
                    buf_tokens = _token_len(" ".join(buf))
                buf.append(w)
                buf_tokens += wt
            if buf:
                chunk_text = " ".join(buf)
                chunks.append(Chunk(
                    doc_id=doc_id,
                    chunk_index=chunk_idx,
                    domain=domain,
                    source_path=source_rel,
                    section_path=_build_section_path(header),
                    text=chunk_text,
                    token_count=_token_len(chunk_text),
                    frontmatter=fm_meta,
                ))
                chunk_idx += 1
        else:
            chunks.append(Chunk(
                doc_id=doc_id,
                chunk_index=chunk_idx,
                domain=domain,
                source_path=source_rel,
                section_path=_build_section_path(header),
                text=full,
                token_count=tcount,
                frontmatter=fm_meta,
            ))
            chunk_idx += 1

    for header, body_text in sections:
        flush(header, body_text)

    return chunks


def chunk_domain(domain: str) -> Iterator[Chunk]:
    """도메인 디렉토리의 모든 .md 파일을 청킹하여 yield."""
    config = get_config()
    domain_dir = config.domain_directory(domain)
    kb_root = domain_dir.parent.parent if domain_dir.parent.name != "knowledge-base" else domain_dir.parent

    # knowledge-base/ 루트를 찾는다
    from .config import KB_ROOT
    for md_file in sorted(domain_dir.rglob("*.md")):
        yield from chunk_file(md_file, domain, KB_ROOT)
