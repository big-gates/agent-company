# 아키텍처 개요 -- rag-engine

> RAG 파이프라인의 전체 구조, 모듈 책임, 데이터 흐름, 환경변수 설정을 설명한다.

---

## 1) 파이프라인 단계

RAG 파이프라인은 독립된 모듈들이 순차적으로 연결되는 구조이다. 각 단계는 하나의 책임만 가지며, 의존성은 단방향으로만 흐른다.

### 인덱싱 흐름 (`ingest`)

| 순서 | 단계 | 모듈 | 역할 |
|---|---|---|---|
| 1 | 설정 로드 | `config.py` | 도메인 분류 + 청킹 규칙 로드 |
| 2 | 인증 감지 | `auth.py` | 임베딩 프로바이더 감지 + API 키 검증 |
| 3 | 문서 청킹 | `chunker.py` | 도메인별 청킹 (헤더/섹션/문단 기반) |
| 4 | 임베딩 생성 | `embedder.py` | 청크를 벡터 임베딩으로 변환 |
| 5 | 저장 | `store.py` | 벡터 DB 저장 + BM25 역색인 저장 |

최종 결과물: 벡터 인덱스 파일 + BM25 역색인 파일

### 검색 흐름 (`search`)

| 순서 | 단계 | 모듈 | 역할 |
|---|---|---|---|
| 1 | 쿼리 임베딩 | `embedder.py` | 쿼리를 벡터 임베딩으로 변환 |
| 2-A | Dense 검색 | `store.py` | 벡터 DB에서 의미 유사도 검색 |
| 2-B | Sparse 검색 | `store.py` | BM25 역색인에서 키워드 검색 |
| 3 | RRF 융합 | `search.py` | 두 검색 결과를 RRF로 통합 랭킹 |
| 4 | 헤더 생성 | `context_header.py` | (선택) 검색 결과를 요약 헤더로 생성 |

단계 2-A와 2-B는 병렬로 실행 가능하며, 결과가 단계 3에서 융합된다.

---

## 2) 모듈 책임 테이블

| 모듈 | 파일 | 책임 | 의존 대상 |
|---|---|---|---|
| **CLI** | `cli.py` | CLI 진입점, 명령어 오케스트레이션 | `src/*` 전체 |
| **Config** | `src/config.py` | 환경변수 로드, 도메인 분류(taxonomy), 청킹 규칙 | 없음 (최하위) |
| **Auth** | `src/auth.py` | 임베딩 프로바이더 감지, API 키 검증 | `config` |
| **Embedder** | `src/embedder.py` | 임베딩 팩토리, 프로바이더 폴백 체인 | `config`, `auth` |
| **Chunker** | `src/chunker.py` | 도메인 인식 청킹, 마크다운 헤더/섹션 분리 | `config` |
| **Store** | `src/store.py` | 벡터 저장소 + BM25 역색인 관리 | `config` |
| **Ingest** | `src/ingest.py` | 인덱싱 파이프라인 오케스트레이션 | `config`, `auth`, `embedder`, `chunker`, `store` |
| **Search** | `src/search.py` | 하이브리드 검색, RRF 융합 랭킹 | `config`, `embedder`, `store` |
| **Context Header** | `src/context_header.py` | LLM 기반 컨텍스트 헤더 요약 생성 | `config`, `auth` |

---

## 3) 의존성 방향

의존성은 아래 테이블 기준으로 **상위에서 하위로** 단방향만 허용한다.

| 계층 | 모듈 | 의존하는 하위 모듈 |
|---|---|---|
| L0 (진입점) | `cli.py` | `ingest.py`, `search.py`, `context_header.py` |
| L1 (오케스트레이션) | `ingest.py` | `chunker.py`, `embedder.py`, `store.py`, `config.py` |
| L1 (오케스트레이션) | `search.py` | `embedder.py`, `store.py`, `config.py` |
| L1 (오케스트레이션) | `context_header.py` | `auth.py`, `config.py` |
| L2 (핵심 로직) | `embedder.py` | `auth.py`, `config.py` |
| L2 (핵심 로직) | `chunker.py` | `config.py` |
| L2 (핵심 로직) | `store.py` | `config.py` |
| L2 (핵심 로직) | `auth.py` | `config.py` |
| L3 (기반) | `config.py` | 없음 (최하위) |

**규칙**:
- 같은 계층 또는 하위 계층으로만 의존한다.
- `config.py`는 최하위 모듈로 다른 `src/` 모듈에 의존하지 않는다.
- `cli.py`는 `src/` 모듈만 호출하며 비즈니스 로직을 직접 포함하지 않는다.
- 모듈 간 순환 의존을 금지한다.

---

## 4) 환경변수 설정 테이블

| 환경변수 | 기본값 | 설명 |
|---|---|---|
| `RAG_ENGINE_DATA_DIR` | `data/` | 벡터 인덱스 + BM25 인덱스 저장 경로 |
| `RAG_ENGINE_KB_ROOT` | `../knowledge-base/` | 지식 베이스 루트 경로 |
| `RAG_ENGINE_CONFIG_DIR` | `{KB_ROOT}/_rag-config/` | RAG 설정 파일 경로 (도메인 분류, 청킹 규칙) |
| `RAG_ENGINE_CONTEXT_HEADER_PROVIDER` | `anthropic` | 컨텍스트 헤더 생성에 사용할 LLM 프로바이더 |
| `RAG_ENGINE_ENABLE_LLM_CLI_FALLBACK` | `false` | LLM CLI 폴백 활성화 여부 |
| `OPENAI_API_KEY` | (없음) | OpenAI 임베딩 사용 시 필수 |
| `GOOGLE_API_KEY` | (없음) | Gemini 임베딩 사용 시 필수 |
| `ANTHROPIC_API_KEY` | (없음) | 컨텍스트 헤더 생성 시 사용 |

### 워크스페이스 배포 시 경로

배포 환경에서는 워크스페이스 기반 경로를 사용한다.

```
{workdir}/.agentCompany/rag-engine-data/     <- RAG_ENGINE_DATA_DIR
{workdir}/.agentCompany/knowledge-base/      <- RAG_ENGINE_KB_ROOT
```

---

## 5) 기술 스택

| 영역 | 기술 | 버전/비고 |
|---|---|---|
| 언어 | Python | ≥ 3.10 |
| 패키지 매니저 | uv + hatchling | pyproject.toml 기반 |
| CLI 프레임워크 | Typer | ≥ 0.12.5 |
| 벡터 DB | ChromaDB | ≥ 0.5.23 (로컬 파일 저장) |
| 희소 인덱스 | rank-bm25 | ≥ 0.2.2 (pickle 직렬화) |
| 임베딩 (원격) | OpenAI ≥ 1.58 / Gemini ≥ 0.8.3 | 자동 감지, 폴백 |
| 임베딩 (로컬) | sentence-transformers ≥ 3.3.1 | 오프라인 폴백 (optional) |
| 토크나이저 | tiktoken | ≥ 0.8.0 (청크 크기 계산) |
| LLM SDK | anthropic ≥ 0.40 / openai / google-generativeai | 컨텍스트 헤더 생성 |

---

## 6) 데이터 저장소

### 벡터 인덱스

- 벡터 임베딩과 메타데이터를 저장한다.
- 메타데이터 예: `domain`, `source_file`, `chunk_index`, `heading`, `token_count`
- Dense 검색 시 코사인 유사도로 Top-K를 반환한다.

### BM25 인덱스

- 토큰화된 문서 코퍼스를 직렬화하여 저장한다.
- Sparse 검색 시 BM25 점수로 Top-K를 반환한다.
- 인덱싱 시마다 전체 재생성된다.

---

## 7) 관련 문서

- [파이프라인 가이드](./pipeline-guide.md) -- 인덱싱/검색 상세, RRF 알고리즘, 코드 예제
- [Python 네이밍 가이드](../python/naming-guide.md) -- 네이밍 컨벤션, 독스트링 규칙
- [테스팅 가이드](../convention/testing-guide.md) -- pytest 패턴, 픽스처, 모킹
- [모듈 AGENTS.md](../../AGENTS.md) -- 에이전트 운영 기준
- [프로젝트 AGENTS.md](../../../AGENTS.md) -- 프로젝트 상위 SoT
