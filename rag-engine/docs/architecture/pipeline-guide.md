# 파이프라인 가이드 -- rag-engine

> 인덱싱 파이프라인과 검색 파이프라인의 상세 동작, RRF 알고리즘, 코드 예제를 설명한다.

---

## 1) 인덱싱 파이프라인 (Ingest)

### 1-1. 전체 흐름

인덱싱 파이프라인은 지식 베이스 문서를 청크로 분할하고, 임베딩을 생성하여 검색 인덱스에 저장한다.

| 순서 | 단계 | 모듈 | 입력 | 출력 |
|---|---|---|---|---|
| 1 | 설정 로드 | `config.py` | 환경변수, 설정 파일 | 도메인 분류 + 청킹 규칙 |
| 2 | 인증 감지 | `auth.py` | API 키 환경변수 | 프로바이더 선택 결과 |
| 3 | 문서 청킹 | `chunker.py` | 원본 문서 | 청크 리스트 |
| 4 | 임베딩 생성 | `embedder.py` | 청크 텍스트 | 벡터 임베딩 |
| 5 | 저장 | `store.py` | 청크 + 임베딩 | 벡터 DB + BM25 인덱스 |

### 1-2. 도메인 분류

도메인 분류 설정 파일에서 문서 경로와 도메인의 매핑을 정의한다. 인덱싱 시 특정 도메인만 지정하여 증분 인덱싱이 가능하다. 도메인을 생략하면 전체 도메인을 인덱싱한다.

```python
# 도메인 분류 설정의 개념 구조
DOMAIN_TAXONOMY: dict[str, str] = {
    "도메인A": "knowledge-base/도메인A/",
    "도메인B": "knowledge-base/도메인B/",
    # ...
}
```

### 1-3. 청킹 전략

청킹 모듈은 도메인 인식 청킹을 수행한다. 문서의 구조적 특성(헤더, 문단 등)을 인식하여 의미 단위로 분할한다.

```python
# 청킹 인터페이스 패턴
@dataclass
class Chunk:
    """인덱싱 단위 청크."""
    content: str
    metadata: dict  # domain, source_file, chunk_index, heading, token_count
    token_count: int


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
    2. 섹션이 max_tokens 초과 시 문단(빈 줄) 기준 분리
    3. 문단도 초과 시 토큰 수 기반 슬라이딩 윈도우
    """
    ...
```

**청킹 규칙 요약**:

| 우선순위 | 분할 기준 | 조건 |
|---|---|---|
| 1 | 헤더 | 마크다운 2단계 이상 헤더로 섹션 분리 |
| 2 | 빈 줄 (문단) | 섹션이 `max_tokens` 초과 시 |
| 3 | 슬라이딩 윈도우 | 문단도 `max_tokens` 초과 시 |

**도메인별 토큰 설정 (참고값)**:

도메인 특성에 따라 청크 크기와 겹침 크기를 차등 설정한다. 짧고 독립적인 문서는 작은 청크를, 문맥 유지가 중요한 문서는 큰 청크와 넓은 겹침을 사용한다.

| 도메인 유형 | max_tokens | overlap_tokens | 설계 의도 |
|---|---|---|---|
| 짧은 독립 문서 (페르소나, 아카이브 등) | 512 | 50 | 의미 단위 보존 |
| 정책/거버넌스 문서 | 768 | 100 | 정책 문맥 연결 유지 |
| 기술 문서 (코드 블록 포함) | 1024 | 100 | 코드 블록 분할 방지 |
| 기본값 | 512 | 50 | 설정 없는 도메인 |

### 1-4. 임베딩 생성

임베딩 프로바이더는 팩토리 패턴으로 생성한다. 환경에서 사용 가능한 프로바이더를 자동 감지하여 순차 폴백한다.

```python
# 임베딩 프로바이더 인터페이스 패턴
class EmbeddingProvider:
    """임베딩 프로바이더 추상 인터페이스."""

    def embed_texts(self, texts: list[str]) -> list[list[float]]:
        """텍스트 리스트를 벡터 리스트로 변환한다."""
        ...

    def embed_query(self, query: str) -> list[float]:
        """단일 쿼리를 벡터로 변환한다."""
        ...


def create_embedding_provider() -> EmbeddingProvider:
    """환경변수에 따라 임베딩 프로바이더를 자동 선택한다.

    사용 가능한 API 키를 순차 탐색하여 첫 번째 유효한 프로바이더를 반환한다.
    모든 원격 프로바이더 사용이 불가능하면 로컬 모델로 폴백한다.
    """
    ...
```

**프로바이더 폴백 체인 (참고값)**:

| 우선순위 | 프로바이더 | 감지 조건 | 비고 |
|---|---|---|---|
| 1 | OpenAI | `OPENAI_API_KEY` 존재 + 유효 | 최우선 |
| 2 | Gemini | `GOOGLE_API_KEY` 존재 + 유효 | 2순위 폴백 |
| 3 | 로컬 모델 | API 키 없음 | 최종 폴백, 오프라인 지원 |

### 1-5. 저장

벡터 저장소는 Dense 검색용 벡터 인덱스와 Sparse 검색용 BM25 역색인을 함께 관리한다.

```python
# 저장소 인터페이스 패턴
class VectorStore:
    """벡터 저장소 + BM25 역색인."""

    def __init__(self, data_dir: str):
        """저장소를 초기화한다."""
        ...

    def upsert_chunks(self, chunks: list[Chunk], embeddings: list[list[float]]) -> int:
        """청크와 임베딩을 저장소에 삽입/갱신한다."""
        ...

    def build_bm25_index(self, chunks: list[Chunk]) -> None:
        """BM25 역색인을 (재)생성한다."""
        ...
```

### 1-6. 인덱싱 오케스트레이션

인덱싱 진입 함수는 위 단계들을 순차 호출하여 전체 파이프라인을 실행한다.

```python
# 인덱싱 오케스트레이션 패턴
def run_ingest(
    kb_root: str,
    data_dir: str,
    domain: str | None = None,
    mode: str = "hybrid",
) -> dict:
    """인덱싱 파이프라인을 실행한다.

    Returns:
        {"indexed_files": int, "total_chunks": int, "domain": str}
    """
    # 1. 설정 로드
    config = load_config(kb_root)

    # 2. 프로바이더 감지
    provider = create_embedding_provider()

    # 3. 대상 파일 수집
    files = scan_documents(kb_root, domain)

    # 4. 청킹
    all_chunks = []
    for file_path in files:
        content = read_file(file_path)
        file_domain = classify_domain(file_path, config)
        chunks = chunk_document(content, file_path, file_domain)
        all_chunks.extend(chunks)

    # 5. 임베딩 생성 (hybrid 모드 시)
    if mode == "hybrid":
        embeddings = provider.embed_texts([c.content for c in all_chunks])
        store.upsert_chunks(all_chunks, embeddings)

    # 6. BM25 인덱스 생성
    store.build_bm25_index(all_chunks)

    return {"indexed_files": len(files), "total_chunks": len(all_chunks)}
```

---

## 2) 검색 파이프라인 (Search)

### 2-1. 전체 흐름

검색 파이프라인은 쿼리를 받아 Dense/Sparse 검색을 병렬 실행하고, RRF로 결과를 융합한다.

| 순서 | 단계 | 모듈 | 설명 |
|---|---|---|---|
| 1 | 쿼리 임베딩 | `embedder.py` | 쿼리 텍스트를 벡터로 변환 |
| 2-A | Dense 검색 | `store.py` | 벡터 DB에서 의미 유사도 검색 (병렬) |
| 2-B | Sparse 검색 | `store.py` | BM25 역색인에서 키워드 검색 (병렬) |
| 3 | RRF 융합 | `search.py` | 두 결과를 Reciprocal Rank Fusion으로 통합 |
| 4 | 헤더 생성 | `context_header.py` | (선택) 검색 결과를 LLM으로 요약 |

### 2-2. 역할별 Top-K 설정

역할별 Top-K 설정으로 검색 범위를 차별화한다. 높은 수준의 의사결정 역할에는 넓은 컨텍스트를, 구체적 실행 역할에는 최소 컨텍스트를 제공한다.

| 역할 수준 | Top-K (참고값) | 설계 의도 |
|---|---|---|
| 전략/의사결정 역할 | 높음 (예: 5) | 넓은 맥락에서 전략적 판단 |
| 중간 관리 역할 | 중간 (예: 3) | 실행 계획 수립에 적절한 범위 |
| 실행 역할 | 낮음 (예: 2) | 구체적 작업에 집중, 노이즈 최소화 |

```python
# 역할 기반 Top-K 결정 패턴
def resolve_top_k(role: str | None, explicit_top_k: int | None) -> int:
    """Top-K를 결정한다.

    우선순위: 명시적 값 > 역할 기본값 > 전역 기본값.
    """
    if explicit_top_k is not None:
        return explicit_top_k
    if role and role in DEFAULT_TOP_K:
        return DEFAULT_TOP_K[role]
    return DEFAULT_GLOBAL_TOP_K
```

### 2-3. 하이브리드 검색 실행

```python
# 하이브리드 검색 인터페이스 패턴
@dataclass
class SearchResult:
    """검색 결과 단위."""
    content: str
    metadata: dict
    score: float       # RRF 융합 점수
    dense_rank: int | None   # Dense 검색 순위 (없으면 None)
    sparse_rank: int | None  # Sparse 검색 순위 (없으면 None)


def hybrid_search(
    query: str,
    role: str | None = None,
    stage: str | None = None,
    top_k: int | None = None,
    mode: str = "hybrid",
) -> list[SearchResult]:
    """하이브리드 검색을 실행한다.

    내부적으로 Top-K의 2배 후보를 가져온 뒤 RRF로 재랭킹하여 Top-K를 반환한다.
    """
    k = resolve_top_k(role, top_k)
    fetch_k = k * 2  # 후보 확장

    if mode == "hybrid":
        query_embedding = provider.embed_query(query)
        dense_results = store.dense_search(query_embedding, fetch_k)
        sparse_results = store.sparse_search(query, fetch_k)
        fused = reciprocal_rank_fusion(dense_results, sparse_results, k=60)
    else:
        fused = store.sparse_search(query, fetch_k)

    return fused[:k]
```

---

## 3) RRF (Reciprocal Rank Fusion) 알고리즘

### 3-1. 개요

RRF는 서로 다른 검색 시스템의 랭킹을 하나로 통합하는 알고리즘이다. 각 문서의 순위(rank)를 역수로 변환하여 점수를 매긴다.

### 3-2. 수식

```
RRF_score(d) = sum( 1 / (k + rank_i(d)) )  for each ranker i
```

- `d`: 문서
- `k`: 스무딩 상수 (기본값 60)
- `rank_i(d)`: i번째 랭커에서의 순위 (1부터 시작)

### 3-3. 구현 예제

```python
def reciprocal_rank_fusion(
    dense_results: list[dict],
    sparse_results: list[dict],
    k: int = 60,
) -> list[SearchResult]:
    """두 검색 결과를 RRF로 융합한다.

    Args:
        dense_results: Dense 검색 결과 (순위순)
        sparse_results: Sparse 검색 결과 (순위순)
        k: RRF 스무딩 상수

    Returns:
        RRF 점수 내림차순으로 정렬된 결과
    """
    scores: dict[str, float] = {}
    rank_info: dict[str, dict] = {}

    # Dense 결과에서 RRF 점수 누적
    for rank, result in enumerate(dense_results, start=1):
        doc_id = result["id"]
        scores[doc_id] = scores.get(doc_id, 0.0) + 1.0 / (k + rank)
        rank_info.setdefault(doc_id, {})["dense_rank"] = rank

    # Sparse 결과에서 RRF 점수 누적
    for rank, result in enumerate(sparse_results, start=1):
        doc_id = result["id"]
        scores[doc_id] = scores.get(doc_id, 0.0) + 1.0 / (k + rank)
        rank_info.setdefault(doc_id, {})["sparse_rank"] = rank

    # 점수 내림차순 정렬
    sorted_ids = sorted(scores.keys(), key=lambda d: scores[d], reverse=True)

    results = []
    for doc_id in sorted_ids:
        info = rank_info[doc_id]
        results.append(SearchResult(
            content=get_content(doc_id),
            metadata=get_metadata(doc_id),
            score=scores[doc_id],
            dense_rank=info.get("dense_rank"),
            sparse_rank=info.get("sparse_rank"),
        ))

    return results
```

### 3-4. RRF 파라미터 가이드

| 파라미터 | 기본값 | 효과 |
|---|---|---|
| `k` | 60 | 값이 클수록 순위 차이에 둔감 (스무딩 강화) |
| `k` 감소 | 30 | 상위 순위 문서에 더 큰 가중치 부여 |
| `k` 증가 | 120 | 순위 간 점수 차이 축소, 더 균등한 통합 |

**참고**: `k=60`은 원논문(Cormack et al., 2009) 권장값이며, 대부분의 경우 변경할 필요가 없다.

---

## 4) 임베딩 프로바이더 선택 로직

### 4-1. 자동 감지 패턴

프로바이더 감지 함수는 환경변수에서 API 키를 순차 탐색하여 첫 번째 유효한 프로바이더를 반환한다.

```python
def detect_embedding_provider() -> str:
    """사용 가능한 임베딩 프로바이더를 자동 감지한다.

    감지 순서: 환경변수에 정의된 우선순위대로 순차 시도.
    API 키가 존재하지만 유효하지 않으면 다음 프로바이더로 폴백한다.

    Returns:
        프로바이더 이름 문자열
    """
    for provider_name, env_var in PROVIDER_PRIORITY:
        api_key = os.environ.get(env_var)
        if api_key and validate_key(provider_name, api_key):
            return provider_name
    return "local"  # 최종 폴백
```

### 4-2. 폴백 시나리오

| 시나리오 | 조건 | 결과 |
|---|---|---|
| 1순위 프로바이더 사용 | 1순위 API 키 유효 | 1순위 프로바이더 선택 |
| 2순위 폴백 | 1순위 키 없음/무효, 2순위 키 유효 | 2순위 프로바이더 선택 |
| 로컬 폴백 | 모든 원격 API 키 없음/무효 | 로컬 모델 사용 (오프라인) |
| 런타임 에러 | 감지 성공 후 API 호출 실패 | 해당 요청 실패 (초기 감지 시에만 폴백) |

---

## 5) 컨텍스트 헤더 생성

검색 결과를 LLM에 전달하기 전에 요약 헤더를 생성할 수 있다. LLM API 키가 설정되어 있을 때만 동작하며, 미설정 시 None을 반환한다.

```python
def generate_context_header(
    results: list[SearchResult],
    query: str,
    provider: str = "anthropic",
) -> str | None:
    """검색 결과를 요약하여 컨텍스트 헤더를 생성한다.

    LLM API 키가 미설정이면 None을 반환한다.
    """
    ...
```

**컨텍스트 헤더 형식 예시**:

```markdown
## Runtime RAG Context
> 쿼리: "검색 키워드"
> 검색 결과: N건 (RRF hybrid)

### 요약
검색 결과를 종합한 핵심 내용 요약.

### 출처
1. domain/source-file.md (score: 0.032)
2. domain/another-file.md (score: 0.028)
```

---

## 6) CLI 명령어 상세

### 6-1. `ingest` -- 인덱싱

```bash
# 전체 인덱싱
uv run cli.py ingest

# 특정 도메인만 인덱싱
uv run cli.py ingest --domain <domain-name>

# Sparse 모드 (BM25만, 임베딩 생략)
uv run cli.py ingest --mode sparse
```

### 6-2. `search` -- 검색

```bash
# 기본 검색 (hybrid)
uv run cli.py search "검색 쿼리"

# 역할/단계 지정
uv run cli.py search "검색 쿼리" --role <role> --stage <stage> --top-k N

# Top-K 직접 지정
uv run cli.py search "검색 쿼리" --top-k 10
```

**출력 형식 (JSON)**:
```json
[
  {
    "content": "## 섹션 제목\n...",
    "metadata": {
      "domain": "도메인명",
      "source_file": "knowledge-base/도메인/파일.md",
      "heading": "섹션 제목"
    },
    "score": 0.032,
    "dense_rank": 1,
    "sparse_rank": 3
  }
]
```

### 6-3. `status` -- 상태 확인

```bash
uv run cli.py status
```

상태 명령은 현재 프로바이더, 인덱스 문서 수, 지식 베이스 파일 수, 마지막 인덱싱 시각, 도메인별 청크 수를 출력한다.

---

## 7) 단계(Stage) 기반 검색 최적화

실행 단계별로 우선 검색 도메인을 설정하여 컨텍스트 정밀도를 높인다. 각 단계에서 필요한 정보 유형에 따라 특정 도메인에 가중치를 부여한다.

| 단계 유형 | 검색 보강 전략 | 설계 의도 |
|---|---|---|
| 계획 수립 단계 | 거버넌스 + 역할 도메인 우선 | 전략 수립에 필요한 정책/역할 정보 |
| 실행 단계 | 기술 + 운영 도메인 우선 | 구현에 필요한 기술 정보 |
| 검토 단계 | 이력 + 거버넌스 도메인 우선 | 리뷰 기준과 과거 사례 참조 |
| 통합 단계 | 전체 도메인 균등 | 통합 보고에 폭넓은 컨텍스트 |

```python
# 단계별 도메인 가중치 패턴
STAGE_DOMAIN_BOOST: dict[str, dict[str, float]] = {
    "plan":     {"governance_domain": 1.5, "role_domain": 1.3},
    "work":     {"technical_domain": 1.5, "operations_domain": 1.3},
    "review":   {"history_domain": 1.5, "governance_domain": 1.3},
    "compound": {},  # 부스트 없음 (균등)
}
```

---

## 8) 에러 처리 원칙

| 에러 상황 | 처리 방식 | 비고 |
|---|---|---|
| 임베딩 API 키 무효 | 다음 프로바이더로 폴백 | 초기 감지 시에만 |
| 임베딩 API 런타임 에러 | 해당 요청 실패, None 반환 | 사이클은 계속 진행 |
| 벡터 DB 손상 | 전체 재인덱싱 안내 | `ingest` 재실행 |
| BM25 인덱스 없음 | Sparse 검색 건너뜀, Dense만 반환 | 경고 로그 출력 |
| KB 경로 없음 | 즉시 에러 종료 | 환경변수 확인 안내 |
| 컨텍스트 헤더 생성 실패 | None 반환, 검색 결과만 전달 | 비필수 기능 |
