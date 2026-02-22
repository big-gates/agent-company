"""멀티 프로바이더 임베딩 (Gemini > OpenAI > local sentence-transformers)."""

from __future__ import annotations

from typing import Protocol

from .auth import EmbedProvider, detect_embed_provider, get_gemini_key, get_openai_key


class Embedder(Protocol):
    provider: EmbedProvider
    dimension: int

    def embed(self, texts: list[str]) -> list[list[float]]: ...


class GeminiEmbedder:
    provider = EmbedProvider.GEMINI
    dimension = 768  # text-embedding-004

    def __init__(self) -> None:
        import google.generativeai as genai
        genai.configure(api_key=get_gemini_key())
        self._genai = genai

    def embed(self, texts: list[str]) -> list[list[float]]:
        results = []
        for text in texts:
            r = self._genai.embed_content(
                model="models/text-embedding-004",
                content=text,
                task_type="retrieval_document",
            )
            results.append(r["embedding"])
        return results


class OpenAIEmbedder:
    provider = EmbedProvider.OPENAI
    dimension = 1536  # text-embedding-3-small

    def __init__(self) -> None:
        from openai import OpenAI
        self._client = OpenAI(api_key=get_openai_key())

    def embed(self, texts: list[str]) -> list[list[float]]:
        response = self._client.embeddings.create(
            model="text-embedding-3-small",
            input=texts,
        )
        return [item.embedding for item in response.data]


class LocalEmbedder:
    provider = EmbedProvider.LOCAL
    dimension = 768  # paraphrase-multilingual-mpnet-base-v2

    def __init__(self) -> None:
        try:
            from sentence_transformers import SentenceTransformer
        except ImportError as e:
            raise ImportError(
                "로컬 임베딩을 사용하려면 sentence-transformers가 필요합니다.\n"
                "설치: uv sync --extra local"
            ) from e
        self._model = SentenceTransformer("paraphrase-multilingual-mpnet-base-v2")

    def embed(self, texts: list[str]) -> list[list[float]]:
        vecs = self._model.encode(texts, normalize_embeddings=True)
        return vecs.tolist()


def build_embedder() -> GeminiEmbedder | OpenAIEmbedder | LocalEmbedder:
    """환경에 따라 적절한 임베더를 생성하여 반환."""
    provider = detect_embed_provider()
    if provider == EmbedProvider.GEMINI:
        return GeminiEmbedder()
    if provider == EmbedProvider.OPENAI:
        return OpenAIEmbedder()
    return LocalEmbedder()
