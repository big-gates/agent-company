"""전체 인제스천 파이프라인 오케스트레이터."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable

from .chunker import Chunk, chunk_domain
from .config import get_config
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


def _bm25_metadata(chunk: Chunk) -> dict[str, str]:
    return {
        "domain": chunk.domain,
        "source_path": chunk.source_path,
        "section_path": chunk.section_path,
    }


def _flush_embedding_batch(
    embedder: object,
    vector_store: VectorStore,
    batch_chunks: list[Chunk],
    batch_texts: list[str],
) -> int:
    if not batch_chunks:
        return 0
    embeddings = embedder.embed(batch_texts)
    vector_store.upsert(batch_chunks, embeddings, batch_texts)
    flushed = len(batch_chunks)
    batch_chunks.clear()
    batch_texts.clear()
    return flushed


def run_ingest(
    domains: list[str] | None = None,
    dry_run: bool = False,
    mode: str = "hybrid",
    progress_cb: Callable[[str, str, int], None] | None = None,
) -> list[IngestStats]:
    """
    인덱싱 파이프라인 실행.

    Args:
        domains: 인덱싱할 도메인 목록. None이면 전체 도메인.
        dry_run: True면 파일 탐색만 하고 실제 인덱싱 없음.
        mode: 인덱싱 모드. hybrid면 dense+bm25, sparse면 bm25만 수행.
        progress_cb: (domain, step, count) 콜백.
    """
    normalized_mode = mode.strip().lower()
    if normalized_mode not in {"hybrid", "sparse"}:
        raise ValueError("mode는 hybrid|sparse 중 하나여야 합니다.")
    use_dense = normalized_mode == "hybrid"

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

    # Dense 인덱싱이 필요한 경우에만 임베더/벡터스토어를 초기화한다.
    embedder = None
    vector_store = None
    if use_dense:
        embedder = build_embedder()
        vector_store = VectorStore(embedder.dimension)
    bm25_store = BM25Store()
    ctx_gen = build_context_header_generator()

    stats_map: dict[str, IngestStats] = {d: IngestStats(domain=d) for d in target_domains}
    bm25_indexed_texts: list[str] = []
    bm25_chunk_ids: list[str] = []
    bm25_metadatas: list[dict[str, str]] = []

    for domain in target_domains:
        if progress_cb:
            progress_cb(domain, "chunking", 0)

        # 기존 도메인 청크 삭제 (재인덱싱)
        if use_dense:
            vector_store.delete_by_domain(domain)

        stats = stats_map[domain]
        source_paths: set[str] = set()
        domain_chunk_count = 0
        embedded_count = 0
        batch_chunks: list[Chunk] = []
        batch_texts: list[str] = []

        # 청킹 → 헤더 생성 → 임베딩을 한 번에 스트리밍 처리한다.
        for chunk in chunk_domain(domain):
            domain_chunk_count += 1
            source_paths.add(chunk.source_path)
            if ctx_gen:
                try:
                    text = ctx_gen.prepend_header(chunk)
                except Exception as e:
                    stats.errors.append(f"context_header error {chunk.chunk_id}: {e}")
                    text = chunk.text
            else:
                text = chunk.text

            batch_chunks.append(chunk)
            batch_texts.append(text)

            bm25_indexed_texts.append(text)
            bm25_chunk_ids.append(chunk.chunk_id)
            bm25_metadatas.append(_bm25_metadata(chunk))

            if progress_cb and domain_chunk_count % 10 == 0:
                progress_cb(domain, "headers", domain_chunk_count)

            if use_dense and len(batch_chunks) >= _BATCH_SIZE:
                embedded_count += _flush_embedding_batch(
                    embedder,
                    vector_store,
                    batch_chunks,
                    batch_texts,
                )
                if progress_cb:
                    progress_cb(domain, "embedding", embedded_count)

        if use_dense and batch_chunks:
            embedded_count += _flush_embedding_batch(
                embedder,
                vector_store,
                batch_chunks,
                batch_texts,
            )
            if progress_cb:
                progress_cb(domain, "embedding", embedded_count)

        stats.files_processed = len(source_paths)
        stats.chunks_created = domain_chunk_count

        if progress_cb:
            if domain_chunk_count > 0 and domain_chunk_count % 10 != 0:
                progress_cb(domain, "headers", domain_chunk_count)
            progress_cb(domain, "chunking", domain_chunk_count)

    # BM25 전체 재빌드
    bm25_store.build_from_texts(
        indexed_texts=bm25_indexed_texts,
        chunk_ids=bm25_chunk_ids,
        metadatas=bm25_metadatas,
    )

    return list(stats_map.values())
