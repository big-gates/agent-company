"""멀티 프로바이더 임베딩.

우선순위: OpenAI(API) > Gemini(API) > local(BAAI/bge-m3)

- Anthropic: 공개 임베딩 API 없음 → 제외
- CLI: 벡터 출력 불가 → API 키 기반만 지원
- 로컬 폴백: sentence-transformers + BAAI/bge-m3 (다국어 고성능 모델)
"""

from __future__ import annotations

import os
import warnings

from .auth import (
    EmbedProvider,
    detect_embed_provider,
    get_gemini_key,
    get_openai_key,
    hf_token_available,
)

_LOCAL_MODEL_ID = "BAAI/bge-m3"

_EMBED_DIMENSION = {
    EmbedProvider.OPENAI: 1536,
    EmbedProvider.GEMINI: 768,
    EmbedProvider.LOCAL: 1024,
}


def embedder_dimension(provider: EmbedProvider) -> int:
    """프로바이더별 임베딩 차원 반환."""
    return _EMBED_DIMENSION[provider]


def check_embedder_requirements(provider: EmbedProvider) -> str | None:
    """프로바이더 초기화 전 필수 의존성 점검."""
    if provider != EmbedProvider.LOCAL:
        return None
    try:
        import sentence_transformers  # noqa: F401
    except ImportError:
        return (
            "로컬 임베딩 사용 시 sentence-transformers가 필요합니다. "
            "설치: uv sync --extra local"
        )
    return None


def _local_model_cached(model_id: str = _LOCAL_MODEL_ID) -> bool:
    """Hugging Face 캐시에 모델이 이미 있는지 빠르게 확인."""
    try:
        from huggingface_hub import try_to_load_from_cache
    except Exception:
        return False
    cached = try_to_load_from_cache(model_id, filename="config.json")
    return isinstance(cached, str) and bool(cached)


class OpenAIEmbedder:
    """OPENAI_API_KEY → text-embedding-3-small (dim=1536)."""

    provider = EmbedProvider.OPENAI
    dimension = embedder_dimension(provider)

    def __init__(self) -> None:
        from openai import OpenAI
        self._client = OpenAI(api_key=get_openai_key())

    def embed(self, texts: list[str]) -> list[list[float]]:
        response = self._client.embeddings.create(
            model="text-embedding-3-small",
            input=texts,
        )
        return [item.embedding for item in response.data]


class GeminiEmbedder:
    """GEMINI_API_KEY → text-embedding-004 (dim=768)."""

    provider = EmbedProvider.GEMINI
    dimension = embedder_dimension(provider)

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


class LocalEmbedder:
    """sentence-transformers + BAAI/bge-m3 (dim=1024) — 완전 로컬 폴백.

    bge-m3: 100개 이상 언어 지원, dense/sparse/colbert 다중 벡터 출력 가능.
    여기서는 dense 벡터만 사용.
    설치: uv sync --extra local
    """

    provider = EmbedProvider.LOCAL
    dimension = embedder_dimension(provider)

    def __init__(self) -> None:
        # 최초 모델 다운로드 시 과도한 진행바 로그를 줄인다.
        os.environ.setdefault("HF_HUB_DISABLE_PROGRESS_BARS", "1")

        if not hf_token_available() and not _local_model_cached():
            warnings.warn(
                "HF_TOKEN 미설정 상태에서 BAAI/bge-m3 최초 다운로드를 수행합니다. "
                "허브 rate limit으로 초기 인덱싱이 느려질 수 있습니다. "
                "권장: HF_TOKEN 설정 후 재시도.",
                RuntimeWarning,
                stacklevel=2,
            )

        try:
            from sentence_transformers import SentenceTransformer
        except ImportError as e:
            raise ImportError(
                "로컬 임베딩을 사용하려면 sentence-transformers가 필요합니다.\n"
                "설치: uv sync --extra local"
            ) from e
        self._model = SentenceTransformer(_LOCAL_MODEL_ID)

    def embed(self, texts: list[str]) -> list[list[float]]:
        vecs = self._model.encode(texts, normalize_embeddings=True)
        return vecs.tolist()


def build_embedder() -> OpenAIEmbedder | GeminiEmbedder | LocalEmbedder:
    """우선순위에 따라 임베더를 생성하여 반환: OpenAI > Gemini > local."""
    provider = detect_embed_provider()
    if provider == EmbedProvider.OPENAI:
        return OpenAIEmbedder()
    if provider == EmbedProvider.GEMINI:
        return GeminiEmbedder()
    return LocalEmbedder()
