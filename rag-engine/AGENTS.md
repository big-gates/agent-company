# AGENTS.md -- rag-engine

> 이 문서는 `rag-engine` 모듈의 에이전트 운영 기준이다.
> 프로젝트 루트의 [AGENTS.md](../AGENTS.md)가 상위 SoT이며, 이 문서는 모듈 수준의 세부 지침을 제공한다.

---

## 1) 목적

Python RAG 파이프라인으로, 지식 문서를 인덱싱하고 **하이브리드 검색(Dense + BM25 RRF)**을 제공한다.

| 항목 | 값 |
|---|---|
| 언어 | Python ≥ 3.10 |
| 패키지 관리 | uv + hatchling |
| 벡터 DB | ChromaDB ≥ 0.5.23 |
| 희소 검색 | rank-bm25 ≥ 0.2.2 |
| CLI 프레임워크 | Typer ≥ 0.12.5 |
| 토크나이저 | tiktoken ≥ 0.8.0 |
| 임베딩 (원격) | OpenAI ≥ 1.58, Gemini ≥ 0.8.3, Anthropic ≥ 0.40 |
| 임베딩 (로컬) | sentence-transformers ≥ 3.3.1 (optional) |

- **Dense 검색**: 벡터 인덱스 기반 의미 유사도 검색
- **Sparse 검색**: BM25 역색인 기반 키워드 매칭 검색
- **RRF 융합**: Reciprocal Rank Fusion으로 두 결과를 통합 랭킹
- **CLI 진입점**: `cli.py` (`ingest` / `search` / `status`)
- **임베딩 폴백**: 환경에서 사용 가능한 프로바이더를 자동 감지하여 순차 폴백
- **컨텍스트 헤더**: LLM API 연동 시 검색 결과를 요약 헤더로 생성

---

## 2) 에이전트 문서 라우팅

에이전트가 이 모듈을 수정할 때, 변경 대상 파일 패턴에 따라 참고해야 할 문서를 아래 테이블로 안내한다.

| 파일 패턴 | 참고 문서 | 비고 |
|---|---|---|
| `cli.py` | `docs/architecture/pipeline-guide.md` | CLI 명령어 추가/수정 시 |
| `src/config.py` | `docs/architecture/README.md` | 환경변수, 도메인 분류 설정 |
| `src/auth.py` | `docs/architecture/pipeline-guide.md` | 임베딩 프로바이더 인증 |
| `src/embedder.py` | `docs/architecture/pipeline-guide.md` | 임베딩 팩토리, 폴백 로직 |
| `src/chunker.py` | `docs/architecture/pipeline-guide.md` | 청킹 전략, 도메인별 규칙 |
| `src/store.py` | `docs/architecture/README.md` | 벡터 DB + 희소 인덱스 스토리지 |
| `src/ingest.py` | `docs/architecture/pipeline-guide.md` | 인덱싱 파이프라인 |
| `src/search.py` | `docs/architecture/pipeline-guide.md` | 하이브리드 검색, RRF 알고리즘 |
| `src/context_header.py` | `docs/architecture/pipeline-guide.md` | 컨텍스트 헤더 생성 |
| `tests/test_*.py` | `docs/convention/testing-guide.md` | 테스트 작성 규칙 |
| `src/*.py` (전체) | `docs/python/naming-guide.md` | 네이밍 규칙 준수 |

---

## 3) 프로젝트 전반 원칙

### 3-1. 파이프라인 아키텍처

RAG 파이프라인은 아래 단계로 구성되며, 각 단계는 독립 모듈로 분리한다.

| 순서 | 단계 | 역할 |
|---|---|---|
| 1 | Config | 환경변수 로드, 도메인 분류, 청킹 규칙 관리 |
| 2 | Auth | 임베딩 프로바이더 감지, API 키 검증 |
| 3 | Embed | 텍스트를 벡터 임베딩으로 변환 |
| 4 | Chunk | 문서를 인덱싱 단위 청크로 분할 |
| 5 | Store | 벡터 DB + 역색인에 저장/조회 |
| 6 | Search | 하이브리드 검색 실행 + RRF 랭킹 |

- 모듈 간 의존성은 **단방향** (숫자 작은 쪽 -> 큰 쪽)으로만 허용한다.
- `cli.py`는 오케스트레이션만 수행하고, 비즈니스 로직을 포함하지 않는다.

### 3-2. 임베딩 프로바이더 폴백

환경에서 사용 가능한 프로바이더를 순차 감지하여 선택한다.

| 우선순위 | 프로바이더 | 감지 조건 |
|---|---|---|
| 1 | OpenAI (`openai` ≥ 1.58) | `OPENAI_API_KEY` 환경변수 존재 + 유효성 검증 통과 |
| 2 | Gemini (`google-generativeai` ≥ 0.8.3) | `GOOGLE_API_KEY` 환경변수 존재 + 유효성 검증 통과 |
| 3 | 로컬 (`sentence-transformers` ≥ 3.3.1) | API 키 없음 (오프라인 폴백, `pip install rag-engine[local]`) |

- 자동 감지 순서를 변경하지 않는다.
- API 키 검증 실패 시 다음 프로바이더로 폴백한다.

### 3-3. 하이브리드 검색

- Dense(벡터 DB)와 Sparse(BM25)를 각각 실행한 후 RRF로 융합한다.
- 검색 모드를 선택하여 하이브리드(기본값) 또는 희소 검색만 사용할 수 있다.
- 역할별 Top-K 설정으로 검색 범위를 차별화한다.

### 3-4. CLI 패턴

- CLI 프레임워크 기반으로 3개 명령어를 제공한다: `ingest`, `search`, `status`.
- 실행 방법:
  ```bash
  uv run --project rag-engine rag-engine/cli.py ingest [--domain <domain>]
  uv run --project rag-engine rag-engine/cli.py search "쿼리" [--role <role>] [--stage <stage>] [--top-k N]
  uv run --project rag-engine rag-engine/cli.py status
  ```

---

## 4) 에이전트 판단 규칙

### 새 모듈 추가 시

- `src/` 디렉터리 하위에 `snake_case.py` 파일로 생성한다.
- `__init__.py`에 공개 API를 등록한다.
- 해당 모듈의 단위 테스트를 `tests/test_<모듈명>.py`로 함께 생성한다.
- 파이프라인 단계에 해당하면 `cli.py`에 서브커맨드를 추가한다.

### 환경변수 추가 시

- `src/config.py`에 변수를 정의하고 기본값을 명시한다.
- `docs/architecture/README.md`의 환경변수 테이블을 갱신한다.
- 이 문서의 라우팅 테이블도 필요 시 갱신한다.

### 검색 알고리즘 변경 시

- 검색 모듈에서 RRF 파라미터를 수정한다.
- 변경 전후 검색 품질을 `tests/`의 검색 테스트로 검증한다.
- `docs/architecture/pipeline-guide.md`의 RRF 섹션을 갱신한다.

---

## 5) 세부 지침 문서 위치

| 문서 | 경로 | 내용 |
|---|---|---|
| 아키텍처 개요 | `docs/architecture/README.md` | 파이프라인 구조, 모듈 책임, 데이터 흐름 |
| 파이프라인 가이드 | `docs/architecture/pipeline-guide.md` | 인덱싱/검색 상세, RRF 알고리즘, 코드 예제 |
| Python 네이밍 | `docs/python/naming-guide.md` | 네이밍 컨벤션, 독스트링 규칙 |
| 테스팅 가이드 | `docs/convention/testing-guide.md` | pytest 패턴, 픽스처, 모킹 |

---

## 6) 문서 운영 규칙

1. **문서 갱신 시점**: 코드 변경과 동시에 관련 문서를 갱신한다.
2. **언어**: 모든 문서는 한국어로 작성한다.
3. **형식**: Markdown을 사용하며, 코드 블록에는 반드시 언어 태그를 붙인다.
4. **라우팅 테이블 유지**: 새 파일이 추가되면 섹션 2의 라우팅 테이블을 갱신한다.
5. **상위 AGENTS.md 준수**: 이 문서와 상위 AGENTS.md가 충돌하면 상위 문서를 우선한다.
6. **RAG 재인덱싱**: 지식 베이스 하위 문서를 변경하면 인덱싱 CLI를 재실행한다.
