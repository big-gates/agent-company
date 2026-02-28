# RAG 파이프라인 아키텍처

## 전체 흐름

```mermaid
flowchart LR
    KB["knowledge-base/<br/>Markdown 문서"]
    CHUNK["Chunking<br/>domain-taxonomy<br/>chunking-rules"]
    EMBED["Embedding<br/>Gemini > OpenAI > local"]
    CHROMA["ChromaDB<br/>(Dense 벡터)"]
    BM25["BM25 Index<br/>(키워드)"]
    SEARCH["Hybrid Search<br/>Dense + BM25 RRF"]
    CTX["Context Assembly<br/>역할/단계 기반"]
    PROMPT["Agent Prompt<br/>최소 컨텍스트 주입"]

    KB --> CHUNK
    CHUNK --> EMBED
    EMBED --> CHROMA
    CHUNK --> BM25
    CHROMA --> SEARCH
    BM25 --> SEARCH
    SEARCH --> CTX
    CTX --> PROMPT

    style KB fill:#ffb,stroke:#333
    style SEARCH fill:#bfb,stroke:#333
    style PROMPT fill:#bbf,stroke:#333
```

## 구성 요소

### 임베딩

우선순위에 따라 자동 감지합니다:

1. **Gemini** — `GOOGLE_API_KEY` 설정 시
2. **OpenAI** — `OPENAI_API_KEY` 설정 시
3. **로컬 sentence-transformers** — API 키 없을 때 폴백

### 스토리지

| 저장소 | 경로 | 역할 |
|---|---|---|
| ChromaDB | `data/.chroma/` | Dense 벡터 인덱스 |
| BM25 | `data/bm25_index.pkl` | 키워드 기반 인덱스 |

### 하이브리드 검색 (RRF)

Dense(ChromaDB) + BM25 결과를 Reciprocal Rank Fusion으로 결합합니다.

## 역할 기반 검색

| 역할 | Top-K | 검색 도메인 |
|---|---|---|
| `chief` | 5 | 전 도메인 (governance, technical, agents) |
| `lead` | 3 | 기술, 에이전트, 운영 |
| `member` | 2 | 기술, 구현 관련 |

## 단계 기반 쿼리

| 단계 | 검색 초점 | 예시 쿼리 |
|---|---|---|
| PLAN | 정책, 범위, 과거 사례 | "Chief 의사결정 범위", "이전 실패 패턴" |
| WORK | 구현 가이드, API 계약 | "API 계약 규칙", "보안 체크리스트" |
| REVIEW | 리뷰 기준, 품질 게이트 | "리뷰 통과 조건", "P1 에스컬레이션 기준" |
| COMPOUND | 통합 절차, 배포 규칙 | "통합 승인 규칙", "릴리즈 체크리스트" |

## 컨텍스트 조립 원칙

1. **역할 기반 검색** — Chief/Lead/Member별로 검색 도메인과 Top-K가 다름
2. **단계 기반 쿼리** — PLAN/WORK/REVIEW/COMPOUND 단계마다 표준 쿼리 패턴 사용
3. **최소 컨텍스트** — 역할+단계에 필요한 최소 청크만 로드 (5~15KB)
4. **요약으로 찾고, 원본으로 읽는다** — 검색은 summary 인덱스, LLM 입력은 원본 청크

## CLI 사용법

```bash
cd rag-engine && uv sync

# 전체 인덱싱
uv run --project rag-engine rag-engine/cli.py ingest

# 도메인별 증분 인덱싱
uv run --project rag-engine rag-engine/cli.py ingest --domain technical

# 검색
uv run --project rag-engine rag-engine/cli.py search "Chief 의사결정 범위" \
  --role chief --stage PLAN --top-k 5

# 인덱스 상태 확인
uv run --project rag-engine rag-engine/cli.py status
```

## 런타임 통합

### 환경변수

```
RAG_ENGINE_DATA_DIR = {workdir}/.agentCompany/rag-engine-data
RAG_ENGINE_KB_ROOT  = {workdir}/.agentCompany/knowledge-base
```

### 에이전트 프롬프트 주입

`build_llm_guideline_excerpt_with_rag()` 함수가:
1. RAG 검색 실행
2. 실패 시 기본 가이드라인으로 폴백
3. 결과를 `[참고 컨텍스트]` 블록으로 프롬프트에 주입

### PLAN 단계 병렬 검색

Phase 56에서 `tokio::join!`으로 RAG 검색 + KB README 직접 읽기를 병렬 실행합니다:
- `## Runtime RAG Context` — RAG 검색 결과
- `## KB Direct Context` — KB README 직접 읽기 결과
