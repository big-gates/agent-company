# AGENTS.md

이 문서는 로컬 웹 기반 `Virtual AI Agent Company` 프로젝트의 공통 운영 기준이다.

## 1) 프로젝트 목표

- 사용자가 다양한 AI 에이전트(`claude`, `gemini`, `codex` 등)를 생성할 수 있어야 한다.
- 각 에이전트에 `이름`, `페르소나`, `역할`, `목표`를 부여할 수 있어야 한다.
- 에이전트들이 실제 회사처럼 상호 소통하며 공동 목표를 달성해야 한다.
- 사용자(CEO)는 Dashboard에서 지시하고, 지시는 `chief -> lead -> team` 체계로 위임되어야 한다.
- `chief`는 고정 운영하고 `lead/member`는 작업량에 따라 탄력 운영할 수 있어야 한다.

## 2) 디렉토리 규칙 (Mandatory)

- `knowledge-base/` — **단일 SoT (RAG 지식 베이스)**:
  - 에이전트 페르소나·역할·거버넌스·기술 문서를 RAG 최적화 구조로 통합.
  - 하위 도메인: `agents/`, `governance/`, `operations/`, `technical/`, `rag-pipeline/`, `history/`
  - RAG 인덱싱 설정: `_rag-config/` (domain-taxonomy, chunking-rules, index-manifest)
  - 에이전트는 이 KB에서 필요한 청크를 동적으로 검색한다.
- `rag-agent-core/` — **에이전트 RAG 컨텍스트 모델**:
  - 에이전트가 RAG를 활용하여 컨텍스트를 동적으로 조립하는 방법 정의.
  - 하위: `context-model/`, `retrieval-specs/`, `knowledge-base-ops/`
  - 역할×단계별 36가지 표준 쿼리 패턴 포함.
- `rag-engine/` — **로컬 RAG 파이프라인 구현체** (Python/uv):
  - `knowledge-base/`를 인덱싱하고 하이브리드 검색(Dense + BM25 RRF)을 제공.
  - 진입점: `rag-engine/cli.py` (`ingest` / `search` / `status`)
  - 임베딩: Gemini > OpenAI > 로컬 sentence-transformers (자동 감지)
  - 컨텍스트 헤더: Claude API (ANTHROPIC_API_KEY 설정 시)
  - 스토리지: ChromaDB (`data/.chroma/`) + BM25 (`data/bm25_index.pkl`)
  - 사용법:
    ```bash
    cd rag-engine && uv sync
    uv run --project rag-engine rag-engine/cli.py ingest
    uv run --project rag-engine rag-engine/cli.py search "Chief 의사결정 범위"
    uv run --project rag-engine rag-engine/cli.py status
    ```

## 2-1) `.agentCompany/` 워크스페이스 구조 규칙 (CRITICAL — 절대 위반 금지)

> **배경:** 배포 바이너리를 받은 B/C 사용자는 소스 레포가 없다.
> `init_workspace` 시 바이너리에 내장된 파일을 추출하여 소스 레포와 **동일한 경로 구조**를 재현해야 한다.
> 이 규칙을 깨면 AGENTS.md 7-5 섹션의 모든 링크가 배포 환경에서 작동하지 않는다.

### 필수 추출 경로 (변경 불가)

| 소스 (바이너리 내장) | 추출 대상 경로 | 비고 |
|---|---|---|
| `knowledge-base/` | `{workdir}/.agentCompany/knowledge-base/` | RAG KB Root |
| `rag-agent-core/` | `{workdir}/.agentCompany/rag-agent-core/` | RAG 컨텍스트 모델 |

### 절대 금지 사항

- `knowledge-base/` 내용을 `docs/` 등 **다른 이름**으로 추출하는 것 — **절대 금지**
- 경로 변경 시 반드시 아래를 모두 함께 수정해야 한다:
  1. `persistence/mod.rs` — `extract_embedded_*` 추출 경로
  2. `runtime_control.rs` — `join("knowledge-base")` 모든 참조
  3. `RAG_ENGINE_KB_ROOT` 환경변수 전달 경로
  4. 이 AGENTS.md 7-5 섹션 링크

### RAG 환경변수 (변경 불가)

```
RAG_ENGINE_DATA_DIR = {workdir}/.agentCompany/rag-engine-data
RAG_ENGINE_KB_ROOT  = {workdir}/.agentCompany/knowledge-base
```

---

## 3) 문서 생성 규칙

- 신규 에이전트 생성 시 아래 문서를 함께 만든다.
  - `knowledge-base/agents/personas/<agent-name>.md`
  - `knowledge-base/agents/roles/<role-name>.md`
- 프로젝트 레벨 정책이 추가/변경되면 아래에 기록한다.
  - `knowledge-base/governance/` 또는 `knowledge-base/technical/` 적절한 도메인
- 파일명은 `kebab-case`를 사용한다.
- 문서 추가/수정 후 `rag-engine/cli.py ingest --domain <domain>` 으로 재인덱싱한다.

## 4) 에이전트 정의 최소 항목

`knowledge-base/agents/personas/*.md`에는 최소 아래 항목을 포함한다.

- Agent Type (예: `claude`, `gemini`, `codex`)
- Display Name
- Persona Summary
- Tone / Communication Style
- Strengths / Limitations
- Primary KPIs

`knowledge-base/agents/roles/*.md`에는 최소 아래 항목을 포함한다.

- Role Name
- Responsibilities
- Decision Scope
- Input / Output Contract
- Handoff Rules

## 5) 협업 규칙

- 에이전트 간 의사소통은 추적 가능한 기록으로 남긴다.
- 목표 단위 작업은 담당 에이전트와 완료 조건(DoD)을 명시한다.
- 충돌하는 결정이 발생하면 역할 문서와 프로젝트 가이드라인을 우선 기준으로 해소한다.
- 한 사이클 종료(`COMPOUND -> CYCLE_END`) 전에는 각 담당 에이전트가 본인 변경분을 직접 커밋하고, 커밋 해시를 최종 보고에 포함한다.

## 6) 우선순위 규칙

- 모든 지식 문서는 `knowledge-base/`가 단일 SoT다.
- RAG 인덱스는 `rag-engine/`이 관리한다 (ChromaDB + BM25).

---

## 7) RAG 컨텍스트 모델

> **배경:** 에이전트가 57개 파일(158KB)을 전체 로드하는 방식에서, Advanced RAG로 필요한 청크만 동적 검색하는 방식으로 전환한다.

### 7-1. Knowledge Base 구조

| 경로 | 역할 |
|---|---|
| `knowledge-base/_rag-config/` | 인덱싱 설정 (도메인 분류, 청킹 규칙, 인덱스 매니페스트) |
| `knowledge-base/agents/` | 페르소나, 역할, 소통 프로토콜 (`docs/agents/` 미러) |
| `knowledge-base/governance/` | 조직, 헌장, 승인 규칙, Chiefs (통합) |
| `knowledge-base/operations/` | 세션 관리, CEO 지휘 절차 |
| `knowledge-base/technical/` | 아키텍처, API, 보안, 배포, 실험 |
| `knowledge-base/technical/experiments/` | 운영 모드 실험 문서 |
| `knowledge-base/rag-pipeline/` | RAG 설계 (아키텍처, 청킹, 검색) |
| `knowledge-base/history/` | 계획/솔루션/리뷰 아카이브 |

### 7-2. 에이전트 컨텍스트 조립 원칙

1. **역할 기반 검색** — Chief/Lead/Member별로 검색 도메인과 Top-K가 다르다.
2. **단계 기반 쿼리** — PLAN/WORK/REVIEW/COMPOUND 단계마다 표준 쿼리 패턴 사용.
3. **최소 컨텍스트** — 역할+단계에 필요한 최소 청크만 로드 (5~15KB).
4. **요약으로 찾고, 원본으로 읽는다** — 검색은 summary 인덱스, LLM 입력은 원본 청크.

### 7-3. 표준 쿼리 패턴

역할(Chief/Lead/Member) × 단계(PLAN/WORK/REVIEW/COMPOUND) × 질문 유형(3가지)의
36가지 표준 쿼리 패턴은 아래에서 확인:
→ [`rag-agent-core/context-model/query-patterns.md`](./rag-agent-core/context-model/query-patterns.md)

### 7-4. 문서 생성/수정 시 KB 갱신 규칙

- `knowledge-base/` 하위 문서를 추가/수정하면:
  1. `knowledge-base/_rag-config/index-manifest.yaml`에 엔트리를 추가한다.
  2. 증분 인덱싱을 실행한다:
     ```bash
     uv run --project rag-engine rag-engine/cli.py ingest --domain <domain>
     ```

### 7-5. 관련 문서

- [`knowledge-base/README.md`](./knowledge-base/README.md) — KB 전체 구조 및 도메인 가이드
- [`rag-agent-core/README.md`](./rag-agent-core/README.md) — 에이전트 RAG 컨텍스트 모델 개요
- [`rag-agent-core/context-model/query-patterns.md`](./rag-agent-core/context-model/query-patterns.md) — 36가지 표준 쿼리 패턴
- [`rag-agent-core/retrieval-specs/hybrid-search-config.md`](./rag-agent-core/retrieval-specs/hybrid-search-config.md) — 검색 가중치 설정
- [`rag-engine/README.md`](./rag-engine/README.md) — RAG 파이프라인 구현체 사용법

---

## 8) 전결 매트릭스

> 에이전트 사이클의 단계 전환 시 어떤 orgLevel이 승인해야 하는지 정의한다.
> 런타임이 이 섹션의 마크다운 테이블을 직접 파싱하므로 형식을 유지해야 한다.

### 4-1) 전결 매트릭스 (governed)

| 전환 | 필요 orgLevel | 비고 |
|---|---|---|
| `PLAN -> WORK` | `chief` | chief가 WORK 착수를 승인한다 |
| `WORK -> REVIEW` | `lead` 또는 `chief` | lead가 검토를 승인; lead 부재 시 chief 대행 |
| `REVIEW -> ADDITIONAL_WORK` | `chief` | 추가 작업 복귀는 chief 승인 필수 |
| `ADDITIONAL_WORK -> REVIEW` | `lead` 또는 `chief` | lead가 검토를 승인; lead 부재 시 chief 대행 |
| `REVIEW -> COMPOUND` | `chief` | 최종 통합 단계는 chief 승인 필수 |
| `COMPOUND -> CYCLE_END` | `chief` (사용자 승인 필요) | 사이클 종료는 chief + 사용자 확인 필수 |

### 4-2) 전결 매트릭스 (silicon-valley)

| 전환 | 필요 orgLevel | 비고 |
|---|---|---|
| `PLAN -> WORK` | `lead` 또는 `chief` | 저위험은 lead 자율 승인, 고위험은 chief 승인 |
| `WORK -> REVIEW` | `lead` 또는 `member` | lead 또는 위임된 member가 승인 |
| `REVIEW -> ADDITIONAL_WORK` | `lead` | lead가 추가 작업 복귀를 결정 |
| `ADDITIONAL_WORK -> REVIEW` | `lead` 또는 `member` | lead 또는 위임된 member |
| `REVIEW -> COMPOUND` | `lead` 또는 `chief` | 고위험은 chief 필요, 저위험은 lead 자율 |
| `COMPOUND -> CYCLE_END` | `chief` (사용자 승인 필요) | 사이클 종료는 chief + 사용자 확인 필수 |
