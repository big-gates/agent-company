# 테스팅 가이드 -- rag-engine

> 이 문서는 테스트 작성 규칙, pytest 패턴, 픽스처, 외부 API 모킹 방법을 정의한다.

---

## 1) 테스트 구조

### 1-1. 디렉터리 레이아웃

```
rag-engine/
├── src/
│   ├── __init__.py
│   ├── config.py
│   ├── auth.py
│   ├── embedder.py
│   ├── chunker.py
│   ├── store.py
│   ├── ingest.py
│   ├── search.py
│   └── context_header.py
├── tests/
│   ├── __init__.py
│   ├── conftest.py              # 공통 픽스처
│   ├── test_config.py           # config 모듈 테스트
│   ├── test_auth.py             # auth 모듈 테스트
│   ├── test_embedder.py         # embedder 모듈 테스트
│   ├── test_chunker.py          # chunker 모듈 테스트
│   ├── test_store.py            # store 모듈 테스트
│   ├── test_ingest.py           # ingest 모듈 테스트
│   ├── test_search.py           # search 모듈 테스트
│   ├── test_context_header.py   # context_header 모듈 테스트
│   └── test_cli.py              # CLI 통합 테스트
└── pyproject.toml
```

### 1-2. 파일 네이밍 규칙

| 규칙 | 설명 | 예시 |
|---|---|---|
| 테스트 파일 | `test_<모듈명>.py` | `test_search.py` |
| 테스트 함수 | `test_<기능_설명>` | `test_hybrid_search_returns_top_k_results` |
| 테스트 클래스 | `Test<대상클래스>` | `TestVectorStore` |
| 픽스처 | `snake_case` (명사) | `sample_chunks`, `mock_embedder` |
| conftest | `conftest.py` (고정) | 디렉터리별 하나 |

---

## 2) pytest 기본 설정

### 2-1. pyproject.toml 설정

```toml
[tool.pytest.ini_options]
testpaths = ["tests"]
python_files = ["test_*.py"]
python_classes = ["Test*"]
python_functions = ["test_*"]
addopts = "-v --tb=short --strict-markers"
markers = [
    "slow: 실행 시간이 긴 테스트 (예: 실제 임베딩 생성)",
    "integration: 외부 API 연동 테스트",
    "unit: 단위 테스트",
]
```

### 2-2. 테스트 실행

```bash
# 전체 테스트 실행
cd rag-engine && uv run pytest

# 특정 파일 실행
uv run pytest tests/test_search.py

# 특정 함수 실행
uv run pytest tests/test_search.py::test_hybrid_search_returns_top_k_results

# 마커별 실행
uv run pytest -m unit           # 단위 테스트만
uv run pytest -m "not slow"     # 느린 테스트 제외

# 커버리지 포함
uv run pytest --cov=src --cov-report=term-missing
```

---

## 3) 테스트 작성 패턴

### 3-1. 단위 테스트 기본 구조

```python
"""search 모듈 단위 테스트."""

import pytest
from src.search import (
    hybrid_search,
    reciprocal_rank_fusion,
    resolve_top_k,
    SearchResult,
)


class TestResolveTopK:
    """resolve_top_k 함수 테스트."""

    def test_명시적_값이_최우선(self):
        """명시적 top_k가 주어지면 역할 기본값을 무시한다."""
        result = resolve_top_k(role="high_level", explicit_top_k=10)
        assert result == 10

    def test_역할_기반_기본값(self):
        """역할에 따라 기본 top_k를 반환한다."""
        assert resolve_top_k(role="high_level", explicit_top_k=None) > 0

    def test_역할_없으면_전역_기본값(self):
        """역할과 명시적 값이 모두 없으면 전역 기본값을 반환한다."""
        result = resolve_top_k(role=None, explicit_top_k=None)
        assert result == DEFAULT_GLOBAL_TOP_K
```

### 3-2. Arrange-Act-Assert 패턴

모든 테스트는 AAA 패턴을 따른다.

```python
def test_rrf_융합_두_랭커_결과_통합(self):
    """Dense와 Sparse 결과를 RRF로 통합한다."""
    # Arrange -- 테스트 데이터 준비
    dense_results = [
        {"id": "doc_a", "content": "내용 A", "score": 0.9},
        {"id": "doc_b", "content": "내용 B", "score": 0.7},
    ]
    sparse_results = [
        {"id": "doc_b", "content": "내용 B", "score": 5.2},
        {"id": "doc_c", "content": "내용 C", "score": 3.1},
    ]

    # Act -- 실행
    fused = reciprocal_rank_fusion(dense_results, sparse_results, k=60)

    # Assert -- 검증
    assert len(fused) == 3  # doc_a, doc_b, doc_c
    # doc_b는 양쪽 모두에 있으므로 최상위
    assert fused[0].content == "내용 B"
    assert fused[0].dense_rank == 2
    assert fused[0].sparse_rank == 1
```

### 3-3. 파라미터화 테스트

```python
@pytest.mark.parametrize(
    "role, expected_top_k",
    [
        ("high_level", 5),
        ("mid_level", 3),
        ("executor", 2),
        (None, 5),
        ("unknown", 5),
    ],
    ids=["high=5", "mid=3", "exec=2", "none=default", "unknown=default"],
)
def test_역할별_top_k_기본값(role: str | None, expected_top_k: int):
    """각 역할의 기본 Top-K 값을 검증한다."""
    result = resolve_top_k(role=role, explicit_top_k=None)
    assert result == expected_top_k
```

### 3-4. 예외 테스트

```python
def test_빈_문서_청킹_시_에러(self):
    """빈 문자열을 청킹하면 ValueError가 발생한다."""
    with pytest.raises(ValueError, match="content가 빈 문자열"):
        chunk_document(content="", source_file="test.md", domain="test")


def test_존재하지않는_인덱스_로드_시_에러(self):
    """인덱스 파일이 없으면 IndexNotFoundError가 발생한다."""
    with pytest.raises(IndexNotFoundError):
        store.load_sparse_index("/nonexistent/path/index.pkl")
```

---

## 4) 픽스처 패턴

### 4-1. 공통 픽스처 (conftest.py)

```python
"""공통 테스트 픽스처."""

import os
import tempfile
from pathlib import Path

import pytest
from src.chunker import Chunk
from src.config import RagConfig


@pytest.fixture
def sample_chunks() -> list[Chunk]:
    """테스트용 청크 리스트를 반환한다."""
    return [
        Chunk(
            content="## 섹션 제목\n정책 관련 내용을 서술한다.",
            metadata={
                "domain": "governance",
                "source_file": "knowledge-base/governance/sample.md",
                "chunk_index": 0,
                "heading": "섹션 제목",
                "token_count": 42,
            },
            token_count=42,
        ),
        Chunk(
            content="## 에이전트 설명\n역할과 페르소나를 정의한다.",
            metadata={
                "domain": "agents",
                "source_file": "knowledge-base/agents/sample.md",
                "chunk_index": 0,
                "heading": "에이전트 설명",
                "token_count": 38,
            },
            token_count=38,
        ),
    ]


@pytest.fixture
def temp_data_dir() -> str:
    """임시 데이터 디렉터리를 생성하고 경로를 반환한다."""
    with tempfile.TemporaryDirectory() as tmpdir:
        yield tmpdir


@pytest.fixture
def temp_kb_root(tmp_path: Path) -> Path:
    """테스트용 지식 베이스 구조를 생성한다."""
    kb = tmp_path / "knowledge-base"

    # 도메인 디렉터리 생성
    for domain in ["agents", "governance", "operations", "technical"]:
        domain_dir = kb / domain
        domain_dir.mkdir(parents=True)

    # 샘플 문서 생성
    (kb / "agents" / "test-agent.md").write_text(
        "# Test Agent\n\n## 페르소나\n테스트 에이전트입니다.\n"
    )
    (kb / "governance" / "test-policy.md").write_text(
        "# Test Policy\n\n## 규칙\n테스트 정책입니다.\n"
    )

    return kb


@pytest.fixture
def rag_config(temp_kb_root: Path, temp_data_dir: str) -> RagConfig:
    """테스트용 RAG 설정을 반환한다."""
    return RagConfig(
        kb_root=str(temp_kb_root),
        data_dir=temp_data_dir,
        config_dir=str(temp_kb_root / "_rag-config"),
    )


@pytest.fixture
def mock_env_vars(monkeypatch: pytest.MonkeyPatch):
    """테스트용 환경변수를 설정한다."""
    monkeypatch.setenv("RAG_ENGINE_DATA_DIR", "/tmp/test-data")
    monkeypatch.setenv("RAG_ENGINE_KB_ROOT", "/tmp/test-kb")
    monkeypatch.delenv("OPENAI_API_KEY", raising=False)
    monkeypatch.delenv("GOOGLE_API_KEY", raising=False)
    monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)
```

### 4-2. 픽스처 스코프

| 스코프 | 용도 | 예시 |
|---|---|---|
| `function` (기본) | 각 테스트 함수마다 새로 생성 | `sample_chunks` |
| `class` | 테스트 클래스 내 공유 | 상태를 가진 store 객체 |
| `module` | 파일 내 공유 | 무거운 초기화 (임베딩 모델 로드) |
| `session` | 전체 세션 공유 | 극히 드물게 사용 |

```python
@pytest.fixture(scope="module")
def local_embedder():
    """로컬 임베딩 모델을 로드한다 (무거우므로 모듈 스코프)."""
    from src.embedder import LocalEmbedder
    return LocalEmbedder()
```

---

## 5) 외부 API 모킹

### 5-1. 임베딩 프로바이더 모킹

```python
"""embedder 모듈 테스트 -- 외부 API 모킹."""

from unittest.mock import MagicMock, patch

import pytest
from src.embedder import (
    create_embedding_provider,
    OpenAIEmbedder,
    GeminiEmbedder,
    LocalEmbedder,
)


class TestCreateEmbeddingProvider:
    """임베딩 프로바이더 팩토리 테스트."""

    def test_1순위_키_있으면_1순위_선택(self, monkeypatch: pytest.MonkeyPatch):
        """1순위 API 키가 유효하면 해당 프로바이더를 선택한다."""
        monkeypatch.setenv("OPENAI_API_KEY", "sk-test-valid-key")

        with patch("src.auth.validate_openai_key", return_value=True):
            provider = create_embedding_provider()

        assert isinstance(provider, OpenAIEmbedder)

    def test_1순위_키_무효시_2순위_폴백(self, monkeypatch: pytest.MonkeyPatch):
        """1순위 키가 무효하고 2순위 키가 유효하면 2순위로 폴백한다."""
        monkeypatch.setenv("OPENAI_API_KEY", "sk-invalid")
        monkeypatch.setenv("GOOGLE_API_KEY", "valid-google-key")

        with patch("src.auth.validate_openai_key", return_value=False), \
             patch("src.auth.validate_google_key", return_value=True):
            provider = create_embedding_provider()

        assert isinstance(provider, GeminiEmbedder)

    def test_api_키_모두_없으면_로컬_폴백(self, monkeypatch: pytest.MonkeyPatch):
        """API 키가 없으면 로컬 모델을 사용한다."""
        monkeypatch.delenv("OPENAI_API_KEY", raising=False)
        monkeypatch.delenv("GOOGLE_API_KEY", raising=False)

        provider = create_embedding_provider()
        assert isinstance(provider, LocalEmbedder)


class TestRemoteEmbedder:
    """원격 임베딩 API 모킹 테스트."""

    @pytest.fixture
    def mock_api_client(self):
        """API 클라이언트를 모킹한다."""
        mock_client = MagicMock()
        mock_response = MagicMock()
        mock_response.data = [
            MagicMock(embedding=[0.1, 0.2, 0.3] * 512)  # 1536 차원
        ]
        mock_client.embeddings.create.return_value = mock_response
        return mock_client

    def test_단일_텍스트_임베딩(self, mock_api_client: MagicMock):
        """단일 텍스트를 임베딩하여 벡터를 반환한다."""
        embedder = OpenAIEmbedder(client=mock_api_client)

        result = embedder.embed_query("테스트 쿼리")

        assert len(result) == 1536
        mock_api_client.embeddings.create.assert_called_once()

    def test_배치_텍스트_임베딩(self, mock_api_client: MagicMock):
        """여러 텍스트를 배치로 임베딩한다."""
        mock_api_client.embeddings.create.return_value.data = [
            MagicMock(embedding=[0.1] * 1536),
            MagicMock(embedding=[0.2] * 1536),
        ]
        embedder = OpenAIEmbedder(client=mock_api_client)

        results = embedder.embed_texts(["텍스트 1", "텍스트 2"])

        assert len(results) == 2
        assert all(len(v) == 1536 for v in results)
```

### 5-2. 벡터 DB 모킹

```python
"""store 모듈 테스트 -- 벡터 DB 모킹."""

from unittest.mock import MagicMock, patch

import pytest
from src.store import VectorStore


class TestVectorStore:
    """VectorStore 연동 테스트."""

    @pytest.fixture
    def mock_collection(self):
        """벡터 DB 컬렉션을 모킹한다."""
        collection = MagicMock()
        collection.count.return_value = 100
        collection.query.return_value = {
            "ids": [["doc_1", "doc_2"]],
            "documents": [["내용 1", "내용 2"]],
            "metadatas": [[
                {"domain": "agents", "source_file": "test.md"},
                {"domain": "governance", "source_file": "policy.md"},
            ]],
            "distances": [[0.1, 0.3]],
        }
        return collection

    @pytest.fixture
    def store(self, temp_data_dir: str, mock_collection: MagicMock):
        """모킹된 벡터 DB를 사용하는 VectorStore를 생성한다."""
        with patch("chromadb.PersistentClient") as mock_client:
            mock_client.return_value.get_or_create_collection.return_value = (
                mock_collection
            )
            return VectorStore(data_dir=temp_data_dir)

    def test_dense_검색_결과_반환(
        self,
        store: VectorStore,
        mock_collection: MagicMock,
    ):
        """Dense 검색이 결과를 올바르게 반환한다."""
        query_embedding = [0.1] * 1536
        results = store.dense_search(query_embedding, top_k=2)

        assert len(results) == 2
        mock_collection.query.assert_called_once()

    def test_upsert_청크_저장(
        self,
        store: VectorStore,
        sample_chunks: list,
        mock_collection: MagicMock,
    ):
        """청크와 임베딩을 벡터 DB에 저장한다."""
        embeddings = [[0.1] * 1536] * len(sample_chunks)

        count = store.upsert_chunks(sample_chunks, embeddings)

        assert count == len(sample_chunks)
        mock_collection.upsert.assert_called_once()
```

### 5-3. LLM API 모킹 (컨텍스트 헤더)

```python
"""context_header 모듈 테스트."""

from unittest.mock import MagicMock, patch

import pytest
from src.context_header import generate_context_header
from src.search import SearchResult


class TestGenerateContextHeader:
    """컨텍스트 헤더 생성 테스트."""

    @pytest.fixture
    def sample_results(self) -> list[SearchResult]:
        """테스트용 검색 결과를 반환한다."""
        return [
            SearchResult(
                content="정책 관련 내용을 서술한다.",
                metadata={"domain": "governance", "source_file": "sample.md"},
                score=0.032,
                dense_rank=1,
                sparse_rank=3,
            ),
        ]

    def test_api_키_없으면_none_반환(
        self,
        sample_results: list[SearchResult],
        monkeypatch: pytest.MonkeyPatch,
    ):
        """LLM API 키가 없으면 None을 반환한다."""
        monkeypatch.delenv("ANTHROPIC_API_KEY", raising=False)

        result = generate_context_header(sample_results, "테스트 쿼리")

        assert result is None

    def test_api_키_있으면_헤더_생성(
        self,
        sample_results: list[SearchResult],
        monkeypatch: pytest.MonkeyPatch,
    ):
        """LLM API 키가 있으면 컨텍스트 헤더를 생성한다."""
        monkeypatch.setenv("ANTHROPIC_API_KEY", "sk-ant-test-key")

        mock_message = MagicMock()
        mock_message.content = [MagicMock(text="요약된 컨텍스트 헤더")]

        with patch("anthropic.Anthropic") as mock_anthropic:
            mock_anthropic.return_value.messages.create.return_value = mock_message

            result = generate_context_header(sample_results, "테스트 쿼리")

        assert result is not None
        assert "요약된 컨텍스트 헤더" in result
```

---

## 6) CLI 테스트

### 6-1. CLI 테스트 패턴

```python
"""CLI 통합 테스트."""

from unittest.mock import patch

import pytest
from typer.testing import CliRunner
from cli import app

runner = CliRunner()


class TestIngestCommand:
    """ingest 명령어 테스트."""

    @patch("cli.run_ingest")
    def test_전체_인덱싱(self, mock_ingest):
        """인자 없이 호출하면 전체 인덱싱을 실행한다."""
        mock_ingest.return_value = {"indexed_files": 10, "total_chunks": 85}

        result = runner.invoke(app, ["ingest"])

        assert result.exit_code == 0
        mock_ingest.assert_called_once()

    @patch("cli.run_ingest")
    def test_도메인_지정_인덱싱(self, mock_ingest):
        """--domain 옵션으로 특정 도메인만 인덱싱한다."""
        mock_ingest.return_value = {"indexed_files": 5, "total_chunks": 40}

        result = runner.invoke(app, ["ingest", "--domain", "agents"])

        assert result.exit_code == 0
        call_kwargs = mock_ingest.call_args
        assert "agents" in str(call_kwargs)

    @patch("cli.run_ingest")
    def test_sparse_모드_인덱싱(self, mock_ingest):
        """--mode sparse로 BM25만 인덱싱한다."""
        mock_ingest.return_value = {"indexed_files": 10, "total_chunks": 85}

        result = runner.invoke(app, ["ingest", "--mode", "sparse"])

        assert result.exit_code == 0


class TestSearchCommand:
    """search 명령어 테스트."""

    @patch("cli.hybrid_search")
    def test_기본_검색(self, mock_search):
        """기본 인자로 검색을 실행한다."""
        mock_search.return_value = []

        result = runner.invoke(app, ["search", "테스트 쿼리"])

        assert result.exit_code == 0
        mock_search.assert_called_once()

    @patch("cli.hybrid_search")
    def test_역할_단계_지정_검색(self, mock_search):
        """--role, --stage, --top-k 옵션을 전달한다."""
        mock_search.return_value = []

        result = runner.invoke(app, [
            "search", "테스트 쿼리",
            "--role", "high_level",
            "--stage", "plan",
            "--top-k", "5",
        ])

        assert result.exit_code == 0


class TestStatusCommand:
    """status 명령어 테스트."""

    @patch("cli.get_status")
    def test_상태_출력(self, mock_status):
        """상태 정보를 출력한다."""
        mock_status.return_value = {
            "provider": "openai",
            "chroma_count": 524,
            "bm25_count": 524,
        }

        result = runner.invoke(app, ["status"])

        assert result.exit_code == 0
```

---

## 7) 테스트 데이터 관리

### 7-1. 인라인 데이터

- 간단한 데이터는 테스트 함수 내에 직접 정의한다.
- 3줄 이내의 작은 데이터에 적합하다.

```python
def test_단일_문서_청킹(self):
    content = "# 제목\n\n내용입니다.\n\n## 섹션\n\n섹션 내용."
    chunks = chunk_document(content, "test.md", "agents")
    assert len(chunks) == 2
```

### 7-2. 픽스처 데이터

- 여러 테스트에서 재사용하는 데이터는 `conftest.py`에 픽스처로 정의한다.
- 섹션 4 참조.

### 7-3. 파일 기반 데이터

- 복잡한 마크다운 문서는 `tests/fixtures/` 디렉터리에 파일로 관리한다.

```
tests/
├── fixtures/
│   ├── sample-agent.md
│   ├── sample-governance.md
│   └── sample-technical.md
└── ...
```

```python
@pytest.fixture
def sample_agent_doc(tmp_path: Path) -> str:
    """테스트 픽스처 디렉터리에서 샘플 문서를 읽는다."""
    fixture_path = Path(__file__).parent / "fixtures" / "sample-agent.md"
    return fixture_path.read_text(encoding="utf-8")
```

---

## 8) 모킹 원칙

### 8-1. 모킹 대상과 비대상

| 대상 | 모킹 여부 | 이유 |
|---|---|---|
| 외부 API (임베딩, LLM 등) | 모킹 | 비용, 속도, 재현성 |
| 벡터 DB (원격 연결 시) | 모킹 | 외부 의존성 제거 |
| 벡터 DB (로컬 인메모리) | 모킹 안 함 | 빠르고 결정적 |
| 파일 시스템 (읽기) | `tmp_path` 사용 | pytest 내장 임시 디렉터리 |
| 환경변수 | `monkeypatch` 사용 | pytest 내장, 자동 복원 |
| 내부 순수 함수 | 모킹 안 함 | 실제 로직 검증 필요 |

### 8-2. monkeypatch vs unittest.mock

```python
# 환경변수 -> monkeypatch 사용
def test_데이터_경로_환경변수(monkeypatch: pytest.MonkeyPatch):
    monkeypatch.setenv("RAG_ENGINE_DATA_DIR", "/custom/path")
    config = load_config()
    assert config.data_dir == "/custom/path"

# 외부 API -> unittest.mock.patch 사용
@patch("src.embedder.openai.OpenAI")
def test_openai_임베딩_호출(mock_openai):
    mock_openai.return_value.embeddings.create.return_value = ...
```

### 8-3. 모킹 범위 최소화

- `patch` 대상은 **사용하는 쪽의 임포트 경로**를 지정한다.

```python
# 올바른 예 -- embedder.py가 openai를 임포트하므로
@patch("src.embedder.openai.OpenAI")

# 잘못된 예 -- 라이브러리 자체를 패치
@patch("openai.OpenAI")
```

---

## 9) 테스트 마커 활용

```python
import pytest

@pytest.mark.unit
def test_rrf_점수_계산():
    """RRF 점수 계산 단위 테스트."""
    ...

@pytest.mark.slow
def test_전체_인덱싱_파이프라인():
    """전체 인덱싱 엔드투엔드 테스트 (느림)."""
    ...

@pytest.mark.integration
def test_실제_임베딩_api():
    """실제 임베딩 API를 호출하는 통합 테스트."""
    ...
```

---

## 10) 커버리지 기준

모듈별로 최소 커버리지 기준을 설정한다. 핵심 로직 모듈은 높은 커버리지를, 외부 연동 모듈은 모킹 기반 커버리지를 목표로 한다.

| 모듈 유형 | 최소 커버리지 | 비고 |
|---|---|---|
| 설정/구성 모듈 | 90% | 설정 로직은 높은 커버리지 필요 |
| 인증/감지 모듈 | 85% | 프로바이더 감지 + 키 검증 |
| 임베딩 모듈 | 80% | 외부 API 호출은 모킹으로 커버 |
| 청킹 모듈 | 90% | 핵심 분할 로직 |
| 저장소 모듈 | 85% | 저장/조회 로직 |
| 오케스트레이션 모듈 | 80% | 단계 연결 로직 |
| 검색 모듈 | 90% | 핵심 검색/RRF 로직 |
| 헤더 생성 모듈 | 75% | LLM 호출은 모킹 |
| CLI 진입점 | 80% | CLI 명령어 통합 |
| **전체** | **85%** | 프로젝트 전체 최소 기준 |

---

## 11) CI 연동 시 주의사항

```bash
# CI에서 실행 시 (외부 API 없이)
uv run pytest -m "not integration" --cov=src --cov-report=xml

# 로컬 개발 시 (모든 테스트)
uv run pytest --cov=src --cov-report=term-missing
```

- CI 환경에서는 `integration` 마커가 붙은 테스트를 제외한다.
- API 키가 필요한 테스트는 반드시 `@pytest.mark.integration`을 붙인다.
- 민감 정보(API 키 등)는 CI 시크릿으로 관리한다.
