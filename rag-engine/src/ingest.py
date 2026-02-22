"""전체 인제스천 파이프라인 오케스트레이터."""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

from .chunker import Chunk, chunk_domain
from .config import KB_ROOT, get_config
from .context_header import build_context_header_generator
from .embedder import build_embedder
from .store import BM25Store, VectorStore

_BATCH_SIZE = 32  # 임베딩 API 배치 크기


@dataclass
class IngestStats:
    domain: str
    files_processed: int = 0
    chunks_created: int = 0
    errors: list[str] = field(default_factory=list)


def _collect_all_chunks(
    domains: list[str],
    progress_cb: Callable[[str, int], None] | None = None,
) -> list[Chunk]:
    all_chunks: list[Chunk] = []
    for domain in domains:
        domain_chunks = list(chunk_domain(domain))
        all_chunks.extend(domain_chunks)
        if progress_cb:
            progress_cb(domain, len(domain_chunks))
    return all_chunks


def run_ingest(
    domains: list[str] | None = None,
    dry_run: bool = False,
    progress_cb: Callable[[str, str, int], None] | None = None,
) -> list[IngestStats]:
    """
    인덱싱 파이프라인 실행.

    Args:
        domains: 인덱싱할 도메인 목록. None이면 전체 도메인.
        dry_run: True면 파일 탐색만 하고 실제 인덱싱 없음.
        progress_cb: (domain, step, count) 콜백.
    """
    config = get_config()
    target_domains = domains or list(config.domains.keys())

    if dry_run:
        stats_list: list[IngestStats] = []
        for domain in target_domains:
            chunks = list(chunk_domain(domain))
            stats = IngestStats(domain=domain, chunks_created=len(chunks))
            # 고유 파일 수
            stats.files_processed = len({c.source_path for c in chunks})
            stats_list.append(stats)
        return stats_list

    # 임베더 초기화
    embedder = build_embedder()
    vector_store = VectorStore(embedder.dimension)
    bm25_store = BM25Store()
    ctx_gen = build_context_header_generator()

    all_chunks: list[Chunk] = []
    all_indexed_texts: list[str] = []
    stats_map: dict[str, IngestStats] = {d: IngestStats(domain=d) for d in target_domains}

    for domain in target_domains:
        if progress_cb:
            progress_cb(domain, "chunking", 0)

        # 기존 도메인 청크 삭제 (재인덱싱)
        vector_store.delete_by_domain(domain)

        domain_chunks = list(chunk_domain(domain))
        stats = stats_map[domain]
        stats.files_processed = len({c.source_path for c in domain_chunks})
        stats.chunks_created = len(domain_chunks)

        if progress_cb:
            progress_cb(domain, "chunking", len(domain_chunks))

        # 컨텍스트 헤더 생성
        indexed_texts: list[str] = []
        for i, chunk in enumerate(domain_chunks):
            if ctx_gen:
                try:
                    text = ctx_gen.prepend_header(chunk)
                except Exception as e:
                    stats.errors.append(f"context_header error {chunk.chunk_id}: {e}")
                    text = chunk.text
            else:
                text = chunk.text
            indexed_texts.append(text)

            if progress_cb and i % 10 == 0:
                progress_cb(domain, "headers", i)

        all_chunks.extend(domain_chunks)
        all_indexed_texts.extend(indexed_texts)

    # 배치 임베딩 + 벡터 DB upsert
    for i in range(0, len(all_chunks), _BATCH_SIZE):
        batch_chunks = all_chunks[i : i + _BATCH_SIZE]
        batch_texts = all_indexed_texts[i : i + _BATCH_SIZE]
        embeddings = embedder.embed(batch_texts)
        vector_store.upsert(batch_chunks, embeddings, batch_texts)
        if progress_cb:
            domain = batch_chunks[0].domain
            progress_cb(domain, "embedding", i + len(batch_chunks))

    # BM25 전체 재빌드
    bm25_store.build(all_chunks, all_indexed_texts)

    return list(stats_map.values())
