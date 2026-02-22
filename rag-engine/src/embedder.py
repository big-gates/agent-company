"""멀티 프로바이더 임베딩.

우선순위: (Anthropic 제외¹) OpenAI > Gemini > local
각 제공사마다 API 키 → 로컬 CLI 순으로 시도.

¹ Anthropic은 공개 임베딩 API를 제공하지 않으므로 제외.
  CLI는 텍스트 출력만 가능해 벡터를 반환할 수 없지만,
  CLI 로그인 상태에서 SDK가 로컬 인증 정보를 자동으로 사용하는 방식으로 지원.
"""

from __future__ import annotations

from .auth import EmbedProvider, detect_embed_provider, get_gemini_key, get_openai_key


# ── OpenAI ───────────────────────────────────────────────────────────────────

class OpenAIAPIEmbedder:
    """OPENAI_API_KEY로 text-embedding-3-small 사용 (dim=1536)."""

    provider = EmbedProvider.OPENAI_API
    dimension = 1536

    def __init__(self) -> None:
        from openai import OpenAI
        self._client = OpenAI(api_key=get_openai_key())

    def embed(self, texts: list[str]) -> list[list[float]]:
        response = self._client.embeddings.create(
            model="text-embedding-3-small",
            input=texts,
        )
        return [item.embedding for item in response.data]


class OpenAICLIEmbedder:
    """`codex` CLI 구독 로그인 상태에서 OpenAI SDK를 키 없이 사용.

    SDK가 환경(OPENAI_API_KEY, ~/.config/openai, keychain 등)에서
    자동으로 인증 정보를 탐색한다.
    """

    provider = EmbedProvider.OPENAI_CLI
    dimension = 1536

    def __init__(self) -> None:
        from openai import OpenAI
        # 명시적 api_key 없이 초기화 → SDK가 환경에서 자동 탐색
        self._client = OpenAI()

    def embed(self, texts: list[str]) -> list[list[float]]:
        response = self._client.embeddings.create(
            model="text-embedding-3-small",
            input=texts,
        )
        return [item.embedding for item in response.data]


# ── Gemini ───────────────────────────────────────────────────────────────────

class GeminiAPIEmbedder:
    """GEMINI_API_KEY로 text-embedding-004 사용 (dim=768)."""

    provider = EmbedProvider.GEMINI_API
    dimension = 768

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


class GeminiCLIEmbedder:
    """`gemini` CLI 구독 로그인 상태에서 Gemini SDK를 키 없이 사용.

    Google Application Default Credentials(ADC) 또는
    GOOGLE_APPLICATION_CREDENTIALS 환경변수를 통해 인증.
    `gcloud auth application-default login` 또는 `gemini` CLI 로그인으로 설정됨.
    """

    provider = EmbedProvider.GEMINI_CLI
    dimension = 768

    def __init__(self) -> None:
        import google.generativeai as genai
        # api_key 없이 configure → ADC / 환경 자동 탐색
        genai.configure()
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


# ── Local ────────────────────────────────────────────────────────────────────

class LocalEmbedder:
    """paraphrase-multilingual-mpnet-base-v2 (dim=768) — 완전 로컬 폴백."""

    provider = EmbedProvider.LOCAL
    dimension = 768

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


# ── 팩토리 ───────────────────────────────────────────────────────────────────

_PROVIDER_CLS = {
    EmbedProvider.OPENAI_API: OpenAIAPIEmbedder,
    EmbedProvider.OPENAI_CLI: OpenAICLIEmbedder,
    EmbedProvider.GEMINI_API: GeminiAPIEmbedder,
    EmbedProvider.GEMINI_CLI: GeminiCLIEmbedder,
}

# CLI 실패 시 폴백 순서
_FALLBACK: dict[EmbedProvider, EmbedProvider] = {
    EmbedProvider.OPENAI_CLI: EmbedProvider.GEMINI_API,
    EmbedProvider.GEMINI_CLI: EmbedProvider.LOCAL,
    EmbedProvider.GEMINI_API: EmbedProvider.LOCAL,
}


def build_embedder() -> OpenAIAPIEmbedder | OpenAICLIEmbedder | GeminiAPIEmbedder | GeminiCLIEmbedder | LocalEmbedder:
    """우선순위에 따라 임베더를 생성하여 반환.

    CLI 변종은 인증 실패 시 다음 프로바이더로 자동 폴백.
    """
    provider = detect_embed_provider()

    while provider != EmbedProvider.LOCAL:
        cls = _PROVIDER_CLS.get(provider)
        if cls is None:
            break
        try:
            return cls()
        except Exception:
            provider = _FALLBACK.get(provider, EmbedProvider.LOCAL)

    return LocalEmbedder()
