"""ChromaDB 벡터 스토어 + BM25 인덱스 통합 저장소."""

from __future__ import annotations

import os
import pickle
from pathlib import Path
from typing import Any

from rank_bm25 import BM25Okapi

from .chunker import Chunk

_DATA_DIR = Path(
    os.environ.get("RAG_ENGINE_DATA_DIR", str(Path(__file__).parent.parent / "data"))
)
_CHROMA_DIR = _DATA_DIR / ".chroma"
_BM25_PATH = _DATA_DIR / "bm25_index.pkl"
_COLLECTION_NAME = "knowledge_base"


def _get_collection(embedding_dim: int):
    """ChromaDB 컬렉션을 반환 (없으면 생성)."""
    import chromadb
    from chromadb.config import Settings

    _CHROMA_DIR.mkdir(parents=True, exist_ok=True)
    client = chromadb.PersistentClient(
        path=str(_CHROMA_DIR),
        settings=Settings(anonymized_telemetry=False),
    )
    collection = client.get_or_create_collection(
        name=_COLLECTION_NAME,
        metadata={"hnsw:space": "cosine"},
    )
    return client, collection


class VectorStore:
    def __init__(self, embedding_dim: int) -> None:
        self._client, self._col = _get_collection(embedding_dim)

    def upsert(
        self,
        chunks: list[Chunk],
        embeddings: list[list[float]],
        indexed_texts: list[str],  # 컨텍스트 헤더 포함 텍스트
    ) -> None:
        ids = [c.chunk_id for c in chunks]
        metadatas = [
            {
                "domain": c.domain,
                "source_path": c.source_path,
                "section_path": c.section_path,
                "token_count": c.token_count,
                **{k: str(v) for k, v in c.frontmatter.items()},
            }
            for c in chunks
        ]
        self._col.upsert(
            ids=ids,
            embeddings=embeddings,
            documents=indexed_texts,
            metadatas=metadatas,
        )

    def query(
        self,
        query_embedding: list[float],
        n_results: int = 10,
        where: dict | None = None,
    ) -> list[dict[str, Any]]:
        kwargs: dict[str, Any] = {
            "query_embeddings": [query_embedding],
            "n_results": n_results,
            "include": ["documents", "metadatas", "distances"],
        }
        if where:
            kwargs["where"] = where
        res = self._col.query(**kwargs)
        results = []
        for i, doc_id in enumerate(res["ids"][0]):
            results.append({
                "id": doc_id,
                "document": res["documents"][0][i],
                "metadata": res["metadatas"][0][i],
                "distance": res["distances"][0][i],
            })
        return results

    def count(self) -> int:
        return self._col.count()

    def delete_by_domain(self, domain: str) -> None:
        self._col.delete(where={"domain": domain})


class BM25Store:
    """BM25 인덱스를 pickle로 직렬화/역직렬화."""

    def __init__(self) -> None:
        self._index: BM25Okapi | None = None
        self._chunk_ids: list[str] = []
        self._metadatas: list[dict] = []
        self._documents: list[str] = []
        self._load()

    def _load(self) -> None:
        if _BM25_PATH.exists():
            with open(_BM25_PATH, "rb") as f:
                data = pickle.load(f)
            self._index = data["index"]
            self._chunk_ids = data["chunk_ids"]
            self._metadatas = data["metadatas"]
            documents = data.get("documents")
            if isinstance(documents, list):
                self._documents = documents
            else:
                # 이전 포맷 호환: 문서 본문이 없으면 빈 문자열로 채운다.
                self._documents = [""] * len(self._chunk_ids)

    def save(self) -> None:
        _DATA_DIR.mkdir(parents=True, exist_ok=True)
        with open(_BM25_PATH, "wb") as f:
            pickle.dump(
                {
                    "index": self._index,
                    "chunk_ids": self._chunk_ids,
                    "metadatas": self._metadatas,
                    "documents": self._documents,
                },
                f,
            )

    def build(
        self,
        chunks: list[Chunk],
        indexed_texts: list[str],
    ) -> None:
        """전체 재빌드 (도메인 필터 없이 전체)."""
        chunk_ids = [c.chunk_id for c in chunks]
        metadatas = [
            {"domain": c.domain, "source_path": c.source_path, "section_path": c.section_path}
            for c in chunks
        ]
        self.build_from_texts(indexed_texts, chunk_ids, metadatas)

    def build_from_texts(
        self,
        indexed_texts: list[str],
        chunk_ids: list[str],
        metadatas: list[dict[str, Any]],
    ) -> None:
        """원문 텍스트를 받아 BM25 인덱스를 재빌드한다."""
        tokenized_corpus = [text.lower().split() for text in indexed_texts]
        self.build_from_tokenized(tokenized_corpus, chunk_ids, metadatas, indexed_texts)

    def build_from_tokenized(
        self,
        tokenized_corpus: list[list[str]],
        chunk_ids: list[str],
        metadatas: list[dict[str, Any]],
        documents: list[str] | None = None,
    ) -> None:
        """토큰화된 코퍼스를 직접 받아 BM25 인덱스를 재빌드한다."""
        if not tokenized_corpus:
            self._index = None
            self._chunk_ids = []
            self._metadatas = []
            self._documents = []
            self.save()
            return
        self._index = BM25Okapi(tokenized_corpus)
        self._chunk_ids = chunk_ids
        self._metadatas = metadatas
        if documents is None:
            self._documents = [""] * len(chunk_ids)
        else:
            self._documents = documents
        self.save()

    def query(
        self,
        query: str,
        n_results: int = 10,
        domain: str | None = None,
    ) -> list[dict[str, Any]]:
        if self._index is None or not self._chunk_ids:
            return []
        tokens = query.lower().split()
        scores = self._index.get_scores(tokens)

        ranked_indices = sorted(
            range(len(self._chunk_ids)),
            key=lambda idx: scores[idx],
            reverse=True,
        )
        results = []
        for idx in ranked_indices:
            score = scores[idx]
            cid = self._chunk_ids[idx]
            meta = self._metadatas[idx]
            if domain and meta.get("domain") != domain:
                continue
            doc = self._documents[idx] if idx < len(self._documents) else ""
            results.append(
                {"id": cid, "score": float(score), "metadata": meta, "document": doc}
            )
            if len(results) >= n_results:
                break
        return results

    def count(self) -> int:
        return len(self._chunk_ids)
