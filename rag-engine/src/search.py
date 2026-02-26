"""Dense + Sparse 병렬 검색 + RRF(Reciprocal Rank Fusion) 융합."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from .auth import detect_embed_provider
from .embedder import build_embedder
from .store import BM25Store, VectorStore

# RRF 상수 (논문 권장값: 60)
_RRF_K = 60

# 역할×단계 기반 도메인 힌트
_ROLE_STAGE_DOMAIN_HINTS: dict[str, list[str]] = {
    # rag-agent-core/context-model/query-patterns.md (36 patterns) 기준
    "chief:plan": ["governance", "operations", "agents"],
    "chief:work": ["governance", "agents", "operations"],
    "chief:review": ["governance", "operations", "agents"],
    "chief:compound": ["history", "rag_pipeline", "technical"],
    "lead:plan": ["governance", "agents"],
    "lead:work": ["technical", "operations", "agents", "governance"],
    "lead:review": ["agents", "technical", "governance", "operations"],
    "lead:compound": ["history"],
    "member:plan": ["agents", "technical", "governance"],
    "member:work": ["technical", "governance", "history"],
    "member:review": ["agents", "technical"],
    "member:compound": ["history", "agents"],
}


@dataclass
class SearchResult:
    chunk_id: str
    document: str
    metadata: dict[str, Any]
    rrf_score: float
    dense_rank: int | None
    sparse_rank: int | None


def _rrf_score(rank: int) -> float:
    return 1.0 / (_RRF_K + rank)


def _fuse(
    dense_results: list[dict],
    sparse_results: list[dict],
    dense_weight: float = 0.7,
    sparse_weight: float = 0.3,
) -> list[tuple[str, float, int | None, int | None]]:
    """RRF 융합. (chunk_id, rrf_score, dense_rank, sparse_rank) 리스트 반환."""
    scores: dict[str, float] = {}
    dense_ranks: dict[str, int] = {}
    sparse_ranks: dict[str, int] = {}

    for rank, item in enumerate(dense_results, 1):
        cid = item["id"]
        dense_ranks[cid] = rank
        scores[cid] = scores.get(cid, 0.0) + dense_weight * _rrf_score(rank)

    for rank, item in enumerate(sparse_results, 1):
        cid = item["id"]
        sparse_ranks[cid] = rank
        scores[cid] = scores.get(cid, 0.0) + sparse_weight * _rrf_score(rank)

    ranked = sorted(scores.items(), key=lambda x: x[1], reverse=True)
    return [
        (cid, score, dense_ranks.get(cid), sparse_ranks.get(cid))
        for cid, score in ranked
    ]


class HybridSearcher:
    def __init__(self) -> None:
        self._embedder = None
        self._vector_store = None
        self._bm25_store = BM25Store()

    def _ensure_dense_components(self) -> None:
        if self._embedder is None:
            self._embedder = build_embedder()
        if self._vector_store is None:
            self._vector_store = VectorStore(self._embedder.dimension)

    def search(
        self,
        query: str,
        top_k: int = 10,
        role: str | None = None,
        stage: str | None = None,
        domain: str | None = None,
        mode: str = "hybrid",
        dense_weight: float = 0.7,
        sparse_weight: float = 0.3,
    ) -> list[SearchResult]:
        normalized_mode = mode.strip().lower()
        if normalized_mode not in {"hybrid", "sparse", "dense"}:
            raise ValueError("mode는 hybrid|sparse|dense 중 하나여야 합니다.")

        # 역할+단계 기반 도메인 힌트
        hint_domains: list[str] = []
        if role and stage:
            key = f"{role.lower()}:{stage.lower()}"
            hint_domains = _ROLE_STAGE_DOMAIN_HINTS.get(key, [])

        effective_domain = domain  # 명시적 도메인 필터 우선

        # Dense 검색
        dense_raw: list[dict[str, Any]] = []
        if normalized_mode in {"hybrid", "dense"}:
            self._ensure_dense_components()
            [query_embedding] = self._embedder.embed([query])
            chroma_where: dict | None = None
            if effective_domain:
                chroma_where = {"domain": effective_domain}
            dense_raw = self._vector_store.query(
                query_embedding,
                n_results=min(top_k * 3, 50),
                where=chroma_where,
            )

        # Sparse 검색
        sparse_raw: list[dict[str, Any]] = []
        if normalized_mode in {"hybrid", "sparse"}:
            sparse_raw = self._bm25_store.query(
                query,
                n_results=min(top_k * 3, 50),
                domain=effective_domain,
            )

        # 힌트 도메인 기반 추가 필터링 (도메인 미지정 시 힌트 적용)
        if hint_domains and not effective_domain:
            dense_raw = [r for r in dense_raw if r["metadata"].get("domain") in hint_domains] + [
                r for r in dense_raw if r["metadata"].get("domain") not in hint_domains
            ]
            sparse_raw = [
                r for r in sparse_raw if r["metadata"].get("domain") in hint_domains
            ] + [r for r in sparse_raw if r["metadata"].get("domain") not in hint_domains]

        # RRF 융합
        effective_dense_weight = dense_weight
        effective_sparse_weight = sparse_weight
        if normalized_mode == "dense":
            effective_dense_weight = 1.0
            effective_sparse_weight = 0.0
        elif normalized_mode == "sparse":
            effective_dense_weight = 0.0
            effective_sparse_weight = 1.0
        fused = _fuse(dense_raw, sparse_raw, effective_dense_weight, effective_sparse_weight)

        # 문서 내용 조합
        dense_by_id = {r["id"]: r for r in dense_raw}
        sparse_by_id = {r["id"]: r for r in sparse_raw}

        results: list[SearchResult] = []
        for cid, score, dr, sr in fused[:top_k]:
            item = dense_by_id.get(cid) or sparse_by_id.get(cid, {})
            results.append(SearchResult(
                chunk_id=cid,
                document=item.get("document", ""),
                metadata=item.get("metadata", {}),
                rrf_score=score,
                dense_rank=dr,
                sparse_rank=sr,
            ))
        return results
