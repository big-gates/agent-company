# Python 네이밍 가이드 -- rag-engine

> 이 문서는 Python 코드의 네이밍 규칙과 독스트링 컨벤션을 정의한다.

---

## 1) 네이밍 컨벤션 요약

| 대상 | 규칙 | 예시 |
|---|---|---|
| 모듈 파일 | `snake_case.py` | `context_header.py`, `search.py` |
| 패키지 디렉터리 | `snake_case/` | `src/` |
| 함수 | `snake_case` | `chunk_document()`, `hybrid_search()` |
| 메서드 | `snake_case` | `embed_texts()`, `upsert_chunks()` |
| 변수 | `snake_case` | `top_k`, `dense_results`, `query_embedding` |
| 클래스 | `PascalCase` | `EmbeddingProvider`, `VectorStore`, `SearchResult` |
| 상수 | `SCREAMING_SNAKE_CASE` | `DEFAULT_TOP_K`, `DOMAIN_TAXONOMY` |
| 타입 별칭 | `PascalCase` | `ChunkList = list[Chunk]` |
| 비공개 함수/변수 | `_snake_case` | `_validate_key()`, `_internal_cache` |
| 비공개 클래스 | `_PascalCase` | `_InternalStore` (외부 노출 불필요 시) |

---

## 2) 모듈 파일 네이밍

### 2-1. 기본 규칙

- 모든 모듈 파일은 `snake_case.py`를 사용한다.
- 하이픈(`-`)은 사용하지 않는다. 언더스코어(`_`)만 허용한다.
- 약어는 소문자로 쓴다: `bm25`, `rrf`, `api` (NOT `BM25`, `RRF`, `API`).

```
# 올바른 예
src/config.py
src/auth.py
src/embedder.py
src/chunker.py
src/context_header.py

# 잘못된 예
src/Config.py          # PascalCase 금지
src/context-header.py  # 하이픈 금지
src/contextHeader.py   # camelCase 금지
```

### 2-2. `__init__.py` 규칙

- 패키지 디렉터리에는 반드시 `__init__.py`를 둔다.
- 공개 API만 `__init__.py`에서 임포트한다.

```python
# src/__init__.py 패턴
from src.config import load_config, RagConfig
from src.search import hybrid_search, SearchResult
from src.ingest import run_ingest

__all__ = [
    "load_config",
    "RagConfig",
    "hybrid_search",
    "SearchResult",
    "run_ingest",
]
```

---

## 3) 함수 네이밍

### 3-1. 기본 규칙

- `snake_case`를 사용한다.
- 동사로 시작한다.
- 이름만으로 기능을 추론할 수 있어야 한다.

```python
# 올바른 예
def chunk_document(content: str) -> list[Chunk]: ...
def create_embedding_provider() -> EmbeddingProvider: ...
def hybrid_search(query: str) -> list[SearchResult]: ...
def validate_api_key(key: str) -> bool: ...
def build_sparse_index(chunks: list[Chunk]) -> None: ...

# 잘못된 예
def chunkDocument(): ...     # camelCase 금지
def do_stuff(): ...          # 모호한 이름 금지
def process(x): ...          # 비설명적 이름 금지
```

### 3-2. 동사 접두사 가이드

| 접두사 | 용도 | 예시 |
|---|---|---|
| `create_` | 새 객체 생성/팩토리 | `create_embedding_provider()` |
| `build_` | 복합 객체 조립 | `build_sparse_index()` |
| `load_` | 파일/저장소에서 읽기 | `load_config()` |
| `save_` | 파일/저장소에 쓰기 | `save_index()` |
| `run_` | 파이프라인/프로세스 실행 | `run_ingest()` |
| `validate_` | 검증, 불리언 반환 | `validate_api_key()` |
| `detect_` | 자동 감지 | `detect_embedding_provider()` |
| `resolve_` | 여러 옵션에서 결정 | `resolve_top_k()` |
| `parse_` | 문자열/데이터 파싱 | `parse_domain_taxonomy()` |
| `compute_` | 계산/산출 | `compute_rrf_score()` |
| `generate_` | 텍스트/콘텐츠 생성 | `generate_context_header()` |
| `scan_` | 디렉터리/파일 스캔 | `scan_documents()` |
| `classify_` | 분류 | `classify_domain()` |
| `upsert_` | 삽입/갱신 | `upsert_chunks()` |

### 3-3. 비공개 함수

- 모듈 내부에서만 사용하는 함수는 `_` 접두사를 붙인다.
- `__init__.py`에 노출하지 않는다.

```python
def hybrid_search(query: str) -> list[SearchResult]:
    """공개 API."""
    ...

def _normalize_scores(results: list[dict]) -> list[dict]:
    """내부 전용 -- 점수 정규화."""
    ...
```

---

## 4) 클래스 네이밍

### 4-1. 기본 규칙

- `PascalCase`를 사용한다.
- 명사 또는 명사구로 짓는다.
- 역할을 명확히 드러낸다.

```python
# 올바른 예
class EmbeddingProvider: ...
class VectorStore: ...
class SearchResult: ...
class Chunk: ...
class RagConfig: ...

# 잘못된 예
class embedding_provider: ...  # snake_case 금지
class EP: ...                   # 약어 금지
class Helper: ...               # 모호한 이름 금지
```

### 4-2. 데이터 클래스

- 단순 데이터 컨테이너는 `@dataclass`를 사용한다.
- 불변이 적절한 경우 `@dataclass(frozen=True)`를 쓴다.

```python
from dataclasses import dataclass

@dataclass
class Chunk:
    """인덱싱 단위 청크."""
    content: str
    metadata: dict
    token_count: int

@dataclass(frozen=True)
class SearchResult:
    """검색 결과 (불변)."""
    content: str
    metadata: dict
    score: float
    dense_rank: int | None
    sparse_rank: int | None
```

### 4-3. 예외 클래스

- `Error` 접미사를 붙인다.
- 내장 예외를 상속한다.

```python
class EmbeddingProviderError(RuntimeError):
    """임베딩 프로바이더 관련 에러."""
    ...

class IndexNotFoundError(FileNotFoundError):
    """인덱스 파일을 찾을 수 없을 때."""
    ...

class ConfigValidationError(ValueError):
    """설정 값이 유효하지 않을 때."""
    ...
```

---

## 5) 상수 네이밍

### 5-1. 기본 규칙

- `SCREAMING_SNAKE_CASE`를 사용한다.
- 모듈 최상단에 정의한다.
- 타입 힌트를 명시한다.

```python
# 상수 정의 패턴
DEFAULT_MAX_TOKENS: int = 512
DEFAULT_OVERLAP_TOKENS: int = 50
DEFAULT_RRF_K: int = 60
DEFAULT_DATA_DIR: str = "data/"
```

### 5-2. 환경변수 이름

- 프로젝트 접두사를 붙여 환경변수를 네임스페이스한다.
- 코드 내에서는 상수로 변수명을 정의한다.

```python
# 환경변수 상수 패턴
ENV_DATA_DIR: str = "RAG_ENGINE_DATA_DIR"
ENV_KB_ROOT: str = "RAG_ENGINE_KB_ROOT"
ENV_CONFIG_DIR: str = "RAG_ENGINE_CONFIG_DIR"
```

---

## 6) 변수 네이밍

### 6-1. 기본 규칙

- `snake_case`를 사용한다.
- 축약하지 않는다 (`q` 대신 `query`, `res` 대신 `results`).
- 단, 관례적 약어는 허용한다: `i`, `k`, `n`, `df`, `idx`.

```python
# 올바른 예
query_embedding = provider.embed_query(query)
dense_results = store.dense_search(query_embedding, fetch_k)
sparse_results = store.sparse_search(query, fetch_k)
fused_results = reciprocal_rank_fusion(dense_results, sparse_results)
top_k = resolve_top_k(role, explicit_top_k)
chunk_count = len(all_chunks)

# 잘못된 예
qe = provider.embed_query(query)      # 축약 금지
denseRes = store.dense_search(...)     # camelCase 금지
RESULT = store.sparse_search(...)      # 대문자 금지 (상수가 아님)
```

### 6-2. 불리언 변수

- `is_`, `has_`, `can_`, `should_` 접두사를 사용한다.

```python
is_valid = validate_api_key(key)
has_sparse_index = os.path.exists(index_path)
can_use_dense = mode == "hybrid"
should_generate_header = api_key is not None
```

### 6-3. 컬렉션 변수

- 복수형을 사용한다.

```python
chunks: list[Chunk] = []
results: list[SearchResult] = []
domains: list[str] = ["domain_a", "domain_b"]
scores: dict[str, float] = {}
file_paths: list[str] = scan_documents(kb_root)
```

---

## 7) 타입 힌트

### 7-1. 필수 적용 대상

- 모든 공개 함수의 매개변수와 반환 타입에 타입 힌트를 명시한다.
- 비공개 함수도 가급적 타입 힌트를 붙인다.

```python
# 올바른 예
def hybrid_search(
    query: str,
    role: str | None = None,
    stage: str | None = None,
    top_k: int | None = None,
    mode: str = "hybrid",
) -> list[SearchResult]:
    ...

# 잘못된 예
def hybrid_search(query, role=None, stage=None, top_k=None, mode="hybrid"):
    ...
```

### 7-2. Python 3.12+ 문법

- `Union[X, Y]` 대신 `X | Y`를 사용한다.
- `Optional[X]` 대신 `X | None`을 사용한다.
- `list[X]`, `dict[K, V]` 소문자 제네릭을 사용한다 (Python 3.9+).

```python
# 올바른 예 (Python 3.12+)
def resolve_top_k(role: str | None, explicit_top_k: int | None) -> int: ...
def scan_documents(kb_root: str, domain: str | None = None) -> list[str]: ...

# 피할 것 (구버전 문법)
from typing import Optional, Union, List, Dict
def resolve_top_k(role: Optional[str], explicit_top_k: Optional[int]) -> int: ...
```

---

## 8) 독스트링 컨벤션

### 8-1. 형식

Google 스타일 독스트링을 사용한다.

```python
def chunk_document(
    content: str,
    source_file: str,
    domain: str,
    max_tokens: int = 512,
    overlap_tokens: int = 50,
) -> list[Chunk]:
    """마크다운 문서를 청크로 분할한다.

    분할 우선순위:
    1. 헤더 기준 섹션 분리
    2. 섹션이 max_tokens 초과 시 문단 기준 분리
    3. 문단도 초과 시 토큰 수 기반 슬라이딩 윈도우

    Args:
        content: 마크다운 문서 원문
        source_file: 원본 파일 경로
        domain: 도메인 이름
        max_tokens: 청크당 최대 토큰 수
        overlap_tokens: 청크 간 겹침 토큰 수

    Returns:
        Chunk 리스트. 각 Chunk에 metadata가 포함된다.

    Raises:
        ValueError: content가 빈 문자열일 때
    """
    ...
```

### 8-2. 독스트링 필수 대상

| 대상 | 필수 여부 | 비고 |
|---|---|---|
| 공개 함수 | 필수 | 한 줄 요약 + Args/Returns |
| 공개 클래스 | 필수 | 한 줄 요약 + Attributes (있으면) |
| 공개 메서드 | 필수 | 한 줄 요약 + Args/Returns |
| 비공개 함수 (`_`) | 권장 | 최소 한 줄 요약 |
| 모듈 | 권장 | 파일 최상단에 모듈 설명 |
| 상수 | 선택 | 인라인 주석으로 대체 가능 |

### 8-3. 모듈 독스트링

```python
"""하이브리드 검색 모듈.

Dense(벡터 DB) + Sparse(BM25) 검색을 RRF로 융합하여
지식 베이스 문서에 대한 하이브리드 검색을 제공한다.

주요 공개 API:
    - hybrid_search(): 하이브리드 검색 실행
    - SearchResult: 검색 결과 데이터 클래스
"""
```

### 8-4. 한 줄 독스트링

- 간단한 함수는 한 줄 독스트링으로 충분하다.
- `"""` 시작과 끝이 같은 줄에 있어야 한다.

```python
def resolve_top_k(role: str | None, explicit_top_k: int | None) -> int:
    """Top-K를 결정한다. 명시적 값 > 역할 기본값 > 전역 기본값."""
    ...
```

---

## 9) 임포트 순서

```python
# 1. 표준 라이브러리
import os
import json
from pathlib import Path
from dataclasses import dataclass

# 2. 서드파티 라이브러리
import typer
import chromadb
from rank_bm25 import BM25Okapi
from sentence_transformers import SentenceTransformer

# 3. 로컬 모듈
from src.config import load_config, RagConfig
from src.embedder import create_embedding_provider
from src.store import VectorStore
```

- 각 그룹 사이에 빈 줄을 하나 둔다.
- 같은 그룹 내에서는 알파벳 순으로 정렬한다.
- `isort` 도구의 기본 설정을 따른다.
