# AGENTS.md

> **⚠️ PIVOT COMPLETE → NEXT PHASE**
> 이 프로젝트는 단일 워크스페이스 + 고정 사이클 구조에서
> **멀티 프로젝트 + 부서 기반 자율 에이전트 협업 시스템**으로 전환 완료했다 (Phase 0~7).
> 다음 단계: **자율성 강화 + 멀티 도메인 확장 + 자체 모델 구축** — [24개월 로드맵](./roadmap/external-to-own-llm-24month-roadmap.md)
> 피벗 로드맵: [roadmap/pivot-roadmap.md](./roadmap/pivot-roadmap.md)
> 아래 기존 내용 중 레거시 부분은 점진적으로 정리 중이다.

이 문서는 로컬 웹 기반 `Virtual AI Agent Company` 프로젝트의 공통 운영 기준이다.

---

## 0) 모듈별 에이전트 문서 라우팅

> 이 프로젝트는 모놀리식 레포지토리다. 작업 대상 파일 경로를 보고, 아래 테이블에서 **해당 모듈의 AGENTS.md**를 먼저 참조한다.
> 각 모듈 AGENTS.md에는 세부 문서 라우팅 테이블이 있다.

| 작업 대상 경로 패턴 | 참조할 모듈 지침 | 핵심 원칙 |
|---|---|---|
| `mcp-server/**` | [mcp-server/AGENTS.md](./mcp-server/AGENTS.md) | Hexagonal + Clean Architecture + DDD + TDD (Rust/Axum) |
| `web/**` | [web/AGENTS.md](./web/AGENTS.md) | Feature-Based Architecture (React 19 + Vite 7 + Zustand + TanStack Query) |
| `rag-engine/**` | [rag-engine/AGENTS.md](./rag-engine/AGENTS.md) | Hybrid RAG Pipeline (Python/uv + ChromaDB + BM25) |
| `rag-agent-core/**` | [rag-agent-core/AGENTS.md](./rag-agent-core/AGENTS.md) | RAG 컨텍스트 모델 (36 Query Patterns) |
| `knowledge-base/**` | 이 파일 §2, §3, §7 | 단일 SoT (RAG 지식 베이스) |
| `learning-engine/**` | [learning-engine/AGENTS.md](./learning-engine/AGENTS.md) | Self-Learning Engine (Python) |
| `designsystem/**` | [designsystem/AGENTS.md](./designsystem/AGENTS.md) | Material3 Design Tokens |
| `tools/**` | [tools/AGENTS.md](./tools/AGENTS.md) | 벤치마크 메트릭/분석 유틸리티 |

### 모듈별 세부 문서 인덱스

#### mcp-server (Rust/Axum 백엔드)

| 문서 | 읽어야 할 때 |
|---|---|
| [docs/architecture/README.md](./mcp-server/docs/architecture/README.md) | 아키텍처 개요, 레이어 구조 확인 시 |
| [docs/architecture/hexagonal-guide.md](./mcp-server/docs/architecture/hexagonal-guide.md) | Port/Adapter 추가·변경, 의존 방향 확인 시 |
| [docs/architecture/package-structure.md](./mcp-server/docs/architecture/package-structure.md) | 새 모듈/파일 추가 시 |
| [docs/domain/ddd-guide.md](./mcp-server/docs/domain/ddd-guide.md) | 도메인 모델, Entity, VO, Bounded Context 설계 시 |
| [docs/domain/usecase-guide.md](./mcp-server/docs/domain/usecase-guide.md) | UseCase/Application Service 작성 시 |
| [docs/testing/tdd-guide.md](./mcp-server/docs/testing/tdd-guide.md) | TDD 워크플로우 확인 시 |
| [docs/rust/async-guide.md](./mcp-server/docs/rust/async-guide.md) | Tokio 비동기 패턴 확인 시 |
| [docs/axum/handler-guide.md](./mcp-server/docs/axum/handler-guide.md) | HTTP/WebSocket 핸들러 작성 시 |
| [docs/convention/api-design-guide.md](./mcp-server/docs/convention/api-design-guide.md) | API 설계, 응답 형식 확인 시 |

#### web (React 프론트엔드)

| 문서 | 읽어야 할 때 |
|---|---|
| [docs/architecture/README.md](./web/docs/architecture/README.md) | 전체 구조, 레이어 규칙 확인 시 |
| [docs/architecture/folder-structure.md](./web/docs/architecture/folder-structure.md) | 폴더 구조, 네이밍 확인 시 |
| [docs/react/component-guide.md](./web/docs/react/component-guide.md) | 컴포넌트 작성 시 |
| [docs/react/state-guide.md](./web/docs/react/state-guide.md) | 상태 관리 전략 확인 시 |
| [docs/zustand/store-guide.md](./web/docs/zustand/store-guide.md) | Zustand 스토어 작성 시 |
| [docs/tanstack-query/query-guide.md](./web/docs/tanstack-query/query-guide.md) | TanStack Query 사용 시 |
| [docs/typescript/type-guide.md](./web/docs/typescript/type-guide.md) | 타입 규칙 확인 시 |

#### rag-engine (Python RAG 파이프라인)

| 문서 | 읽어야 할 때 |
|---|---|
| [docs/architecture/README.md](./rag-engine/docs/architecture/README.md) | 파이프라인 구조 확인 시 |
| [docs/architecture/pipeline-guide.md](./rag-engine/docs/architecture/pipeline-guide.md) | 인덱싱/검색 로직 수정 시 |
| [docs/python/naming-guide.md](./rag-engine/docs/python/naming-guide.md) | 네이밍 규칙 확인 시 |

#### rag-agent-core (RAG 컨텍스트 모델)

| 문서 | 읽어야 할 때 |
|---|---|
| [docs/architecture/README.md](./rag-agent-core/docs/architecture/README.md) | 36 쿼리 패턴, 역할별 검색 설정 확인 시 |

#### learning-engine (자기 학습 엔진)

| 문서 | 읽어야 할 때 |
|---|---|
| [docs/architecture/README.md](./learning-engine/docs/architecture/README.md) | 전체 학습 파이프라인, 출력 경로 확인 시 |
| [docs/cli/command-guide.md](./learning-engine/docs/cli/command-guide.md) | CLI 서브커맨드 추가/수정 시 |
| [docs/ml/training-guide.md](./learning-engine/docs/ml/training-guide.md) | RL/DL/Evolution/Meta 로직 수정 시 |
| [docs/python/naming-guide.md](./learning-engine/docs/python/naming-guide.md) | Python 네이밍 및 모듈 분리 규칙 확인 시 |

#### designsystem (디자인 토큰)

| 문서 | 읽어야 할 때 |
|---|---|
| [docs/architecture/README.md](./designsystem/docs/architecture/README.md) | 토큰 패키지 구조, 산출물 확인 시 |
| [docs/tokens/token-guide.md](./designsystem/docs/tokens/token-guide.md) | 토큰 추가/수정, 네임스페이스 규칙 확인 시 |
| [docs/build/build-guide.md](./designsystem/docs/build/build-guide.md) | 빌드 스크립트/출력 포맷 수정 시 |

#### tools (메트릭/벤치마크 유틸리티)

| 문서 | 읽어야 할 때 |
|---|---|
| [docs/architecture/README.md](./tools/docs/architecture/README.md) | `tools/metrics/` 구조, 입력/출력 확인 시 |
| [docs/metrics/benchmark-guide.md](./tools/docs/metrics/benchmark-guide.md) | KPI 계산, 벤치마크 포맷 수정 시 |
| [docs/node/cli-guide.md](./tools/docs/node/cli-guide.md) | Node CLI 패턴, 인자 파싱 수정 시 |

#### 추가 모듈 참조

| 모듈 | 진입점 | 참조 시점 |
|---|---|---|
| `docs` | `docs/operations/` | 빠른 시작·트러블슈팅 가이드 확인 시 |

### 우선순위 규칙

| 우선순위 | 문서 |
|---|---|
| 1 (최우선) | 이 파일 (루트 `AGENTS.md`) — 프로젝트 공통 규칙 |
| 2 | 모듈 `AGENTS.md` — 모듈별 아키텍처·코딩 규칙 |
| 3 | 모듈 `docs/**` — 세부 가이드 |
| 4 | `CLAUDE.md` / `GEMINI.md` — 에이전트별 진입점 |

---

## 1) 프로젝트 목표

로컬 환경에서 여러 AI 에이전트(`claude`, `gemini`, `codex`)를 실제 회사 조직처럼 운영하는 시스템이다.

### 핵심 목표

| 목표 | 설명 |
|---|---|
| 에이전트 생성·관리 | 사용자가 다양한 AI 에이전트를 생성하고, `이름`, `페르소나`, `역할`, `목표`, `모델`을 부여 |
| 조직 위임 체계 | 사용자(CEO) → Dashboard에서 `directive` 입력 → `Chief → Lead → Member` 체계로 위임 |
| 멀티 스테이지 실행 | `PLAN → WORK → REVIEW → COMPOUND → CYCLE_END` 5단계 사이클로 작업 실행 |
| 탄력 스케일링 | `Chief`는 고정, `Lead/Member`는 backlog/SLA/risk 기준 자동 증감 |
| 승인·전결 게이트 | 단계 전환별 orgLevel 기반 승인 검증, `governed`/`silicon-valley` 운영 모드 |
| RAG 기반 컨텍스트 | 역할×단계별 36가지 쿼리 패턴으로 Knowledge Base에서 필요한 청크만 동적 검색 |
| 자기 학습 | 에피소드 기록 → 리플렉션 → 인사이트 축적 → 진화적 프롬프트 최적화 |
| 실시간 모니터링 | WebSocket 스트림으로 에이전트별 진행률, 로그, 산출물 실시간 추적 |

### 기술 스택 요약

| 모듈 | 기술 | 역할 |
|---|---|---|
| `mcp-server` | Rust 2024 + Axum 0.8 + Tokio 1.44 | 런타임 오케스트레이션, REST/WebSocket API (`:4070`) |
| `web` | React 19 + Vite 7 + Zustand 5 + TanStack Query 5 | 운영 대시보드 (`:5173`) |
| `rag-engine` | Python 3.10+ + ChromaDB + BM25 | 하이브리드 검색 파이프라인 (Dense + Sparse RRF) |
| `rag-agent-core` | Markdown/YAML | RAG 컨텍스트 모델 (36 쿼리 패턴, 역할별 검색 설정) |
| `knowledge-base` | Markdown (RAG-indexed) | 단일 SoT — 페르소나, 역할, 거버넌스, 기술 문서 |
| `learning-engine` | Python 3.10+ + PyTorch + stable-baselines3 | 자기 학습 — 진화적 프롬프트, 메타 러닝, RL 오케스트레이터 |
| `designsystem` | Node.js + DTCG 토큰 | Material 3 디자인 토큰 → CSS/Android/iOS 빌드 |
| `scripts` | Bash/Python | 운영 스크립트, 검증 스크립트, A/B 벤치마크 |
| `tools` | Node.js + JSON 템플릿 | 벤치마크 실행, KPI 집계, 결과 검증 |

## 2) 디렉토리 규칙 (Mandatory)

### 전체 모듈 맵

| 디렉토리 | 역할 | 기술 | 세부 지침 |
|---|---|---|---|
| `mcp-server/` | 런타임 오케스트레이션, REST/WebSocket API | Rust 2024, Axum 0.8, Tokio 1.44 | [mcp-server/AGENTS.md](./mcp-server/AGENTS.md) |
| `web/` | 운영 대시보드 UI | React 19, Vite 7, Zustand 5, TanStack Query 5 | [web/AGENTS.md](./web/AGENTS.md) |
| `rag-engine/` | 하이브리드 검색 파이프라인 | Python, ChromaDB, BM25, uv | [rag-engine/AGENTS.md](./rag-engine/AGENTS.md) |
| `rag-agent-core/` | RAG 컨텍스트 모델 (36 쿼리 패턴) | Markdown/YAML | [rag-agent-core/AGENTS.md](./rag-agent-core/AGENTS.md) |
| `knowledge-base/` | 단일 SoT — 에이전트 지식 베이스 | Markdown (RAG-indexed) | 이 파일 §7 |
| `learning-engine/` | 자기 학습 엔진 (진화 프롬프트, RL, DL) | Python, PyTorch, stable-baselines3 | [learning-engine/AGENTS.md](./learning-engine/AGENTS.md) |
| `designsystem/` | Material 3 디자인 토큰 빌드 | Node.js, DTCG format | [designsystem/AGENTS.md](./designsystem/AGENTS.md) |
| `scripts/` | 운영·검증·벤치마크 스크립트 | Bash/Python | — |
| `tools/` | 벤치마크 메트릭 템플릿 | Node.js, JSON | [tools/AGENTS.md](./tools/AGENTS.md) |

### knowledge-base/ — 단일 SoT (RAG 지식 베이스)

- 에이전트 페르소나·역할·거버넌스·기술 문서를 RAG 최적화 구조로 통합한다.
- 하위 도메인: `agents/`, `governance/`, `operations/`, `technical/`, `rag-pipeline/`, `history/`
- RAG 인덱싱 설정: `_rag-config/` (domain-taxonomy, chunking-rules, index-manifest)
- 에이전트는 이 KB에서 역할×단계에 필요한 청크만 동적으로 검색한다.

### rag-agent-core/ — 에이전트 RAG 컨텍스트 모델

- 에이전트가 RAG를 활용하여 컨텍스트를 동적으로 조립하는 방법을 정의한다.
- 하위: `context-model/`, `retrieval-specs/`, `knowledge-base-ops/`
- 역할(Chief/Lead/Member) × 단계(PLAN/WORK/REVIEW/COMPOUND) × 질문 유형(3) = 36가지 표준 쿼리 패턴 포함.

### rag-engine/ — 로컬 RAG 파이프라인 (Python/uv)

- `knowledge-base/`를 인덱싱하고 하이브리드 검색(Dense + BM25 RRF)을 제공한다.
- 진입점: `rag-engine/cli.py` (`ingest` / `search` / `status`)
- 임베딩 우선순위: OpenAI > Gemini > 로컬 sentence-transformers (자동 감지)
- 스토리지: ChromaDB (`data/.chroma/`) + BM25 (`data/bm25_index.pkl`)
- 사용법:
  ```bash
  cd rag-engine && uv sync
  uv run --project rag-engine rag-engine/cli.py ingest
  uv run --project rag-engine rag-engine/cli.py search "query" --role chief --stage plan --top-k 5
  uv run --project rag-engine rag-engine/cli.py status
  ```

### learning-engine/ — 자기 학습 엔진 (Python)

- 에피소드 기반 학습 데이터 추출, RL 오케스트레이터 훈련, DL 품질 예측을 제공한다.
- 진화적 프롬프트 최적화: 게놈 초기화(`evo-init`) → 선택(`evo-select`) → 진화(`evo-evolve`)
- 메타 러닝: 병목 감지(`meta-analyze`), A/B 테스트 관리(`meta-status`)
- 진입점: `learning-engine/learning_engine/cli.py` (13개 서브커맨드)
- 데이터 출력: `{workdir}/.agentCompany/learning-data/`

### designsystem/ — Material 3 디자인 토큰

- SoT 토큰: `tokens/material3.tokens.json` (DTCG 형식)
- 빌드: `scripts/build.mjs` → CSS/Android/iOS/Portable 4개 플랫폼 출력
- 웹 동기화: `cd web && npm run sync:designsystem-css`

### tools/ — 메트릭/벤치마크 유틸리티

- 하위 도메인: `tools/metrics/`
- 포맷: Node.js ESM CLI + JSON 템플릿
- 주요 유틸리티: KPI 집계(`benchmark-ab-kpi.mjs`), 벤치마크 실행(`run-benchmark-ab.mjs`), 태스크셋 검증(`validate-benchmark-set.mjs`)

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

### Knowledge Base 문서

| 상황 | 생성할 문서 | 위치 |
|---|---|---|
| 신규 에이전트 생성 | 페르소나 문서 | `knowledge-base/agents/personas/<agent-name>.md` |
| 신규 에이전트 생성 | 역할 문서 | `knowledge-base/agents/roles/<role-name>.md` |
| 프로젝트 정책 추가/변경 | 거버넌스 또는 기술 문서 | `knowledge-base/governance/` 또는 `knowledge-base/technical/` |
| 운영 절차 추가/변경 | 운영 문서 | `knowledge-base/operations/` |
| RAG 파이프라인 변경 | RAG 설계 문서 | `knowledge-base/rag-pipeline/` |

### 모듈 개발 문서

| 상황 | 생성할 문서 | 위치 |
|---|---|---|
| mcp-server에 새 Adapter 추가 | 아키텍처 가이드 갱신 | `mcp-server/docs/architecture/README.md` 인덱스 등록 |
| mcp-server에 새 API 엔드포인트 추가 | API 설계 문서 갱신 | `mcp-server/docs/convention/api-design-guide.md` |
| web에 새 Feature 모듈 추가 | 폴더 구조 가이드 갱신 | `web/docs/architecture/folder-structure.md` |
| rag-engine에 새 모듈 추가 | 파이프라인 가이드 갱신 | `rag-engine/docs/architecture/pipeline-guide.md` |
| learning-engine에 새 학습 서브시스템 추가 | 아키텍처/CLI 가이드 갱신 | `learning-engine/docs/architecture/README.md`, `learning-engine/docs/cli/command-guide.md` |
| designsystem에 새 토큰 네임스페이스 추가 | 토큰/빌드 가이드 갱신 | `designsystem/docs/tokens/token-guide.md`, `designsystem/docs/build/build-guide.md` |
| tools에 새 메트릭 CLI 추가 | 벤치마크 가이드 갱신 | `tools/docs/metrics/benchmark-guide.md` |

### 공통 규칙

- 파일명은 `kebab-case`를 사용한다.
- KB 문서 추가/수정 후 반드시 재인덱싱한다:
  ```bash
  uv run --project rag-engine rag-engine/cli.py ingest --domain <domain>
  ```
- KB 문서 추가 시 `knowledge-base/_rag-config/index-manifest.yaml`에 엔트리를 등록한다.

## 4) 에이전트 정의 최소 항목

### 페르소나 문서 (`knowledge-base/agents/personas/*.md`)

| 필드 | 필수 | 설명 | 예시 |
|---|---|---|---|
| Agent Type | Y | 사용할 AI 프로바이더 | `claude`, `gemini`, `codex` |
| Display Name | Y | 표시 이름 | `Strategy Chief` |
| Org Level | Y | 조직 계층 | `chief`, `lead`, `member` |
| Persona Summary | Y | 역할 요약 (1~2문장) | "전략 의사결정과 작업 위임을 총괄한다" |
| Tone / Communication Style | Y | 소통 스타일 | `formal`, `concise`, `collaborative` |
| Strengths | Y | 강점 (3~5개) | "아키텍처 설계, 리스크 평가" |
| Limitations | Y | 제한 사항 (2~3개) | "UI 구현 세부사항은 Lead에게 위임" |
| Primary KPIs | Y | 핵심 성과 지표 (2~4개) | "계획 달성률, 사이클 완료 시간" |
| Model Override | N | 모델 지정 (미지정 시 org_level 기본값 적용) | `claude-opus-4-20250514` |

### 역할 문서 (`knowledge-base/agents/roles/*.md`)

| 필드 | 필수 | 설명 |
|---|---|---|
| Role Name | Y | 역할 이름 (kebab-case) |
| Org Level | Y | `chief` / `lead` / `member` |
| Responsibilities | Y | 담당 업무 목록 |
| Decision Scope | Y | 자율 판단 가능 범위와 에스컬레이션 조건 |
| Input / Output Contract | Y | 이전/다음 단계와의 인터페이스 |
| Handoff Rules | Y | 위임 조건, 위임 대상, 위임 시 전달 정보 |
| Expertise Domains | N | 전문 영역 (work routing 가중치에 반영) |

### 런타임 에이전트 필드 (API 등록 시)

mcp-server의 `RuntimeUserAgent` 구조체와 대응하는 필드:

| API 필드 | KB 문서 필드 | 설명 |
|---|---|---|
| `agent_type` | Agent Type | `claude` / `gemini` / `codex` |
| `display_name` | Display Name | UI 표시 이름 |
| `org_level` | Org Level | `chief` / `lead` / `member` |
| `role_name` | Role Name | 역할 식별자 |
| `tone` | Tone | 소통 스타일 |
| `strengths` | Strengths | 강점 목록 |
| `limitations` | Limitations | 제한 사항 목록 |
| `primary_kpis` | Primary KPIs | 성과 지표 목록 |
| `model_override` | Model Override | 모델 지정 (선택) |

## 5) 협업 규칙

### 런타임 사이클

| 단계 | 담당 | 핵심 산출물 |
|---|---|---|
| PLAN | Chief | `execution-plan.md` (목표, DoD, Workstream 테이블, 검증 명령) |
| WORK | Lead/Member | 소스 코드 변경, 테스트 통과, 검증 명령 실행 결과 |
| REVIEW | Chief/Lead | 코드 리뷰, 계획 대비 달성도 평가, 추가 작업 여부 판단 |
| COMPOUND | Chief | 통합 보고 (PLAN/WORK/REVIEW 산출물 체인, 커밋 해시, DoD 충족 증빙) |
| CYCLE_END | Orchestrator + 사용자 | 사이클 종료 승인, 후속 directive 제안 |

### 실행 규칙

- 에이전트 간 의사소통은 추적 가능한 기록(`experience_store` 에피소드)으로 남긴다.
- 목표 단위 작업은 담당 에이전트와 완료 조건(DoD)을 `execution-plan.md`에 명시한다.
- 충돌하는 결정이 발생하면 역할 문서와 이 AGENTS.md를 우선 기준으로 해소한다.
- `COMPOUND → CYCLE_END` 전에는 각 담당 에이전트가 본인 변경분을 커밋하고, 커밋 해시를 최종 보고에 포함한다.
- 멀티 에이전트 모드(`selected_agents.len() > 1`)에서는 Lead가 먼저 실행 후 Member들이 격리된 worktree에서 병렬 실행한다.

### 학습 루프

- 매 사이클 종료 시 `reflection_engine`이 에피소드를 기록하고 인사이트를 축적한다.
- 5회 에피소드마다 인사이트를 통합(`consolidate_insights`)하여 패턴을 정리한다.
- 10회 에피소드마다 성과 보고서(`performance-report-YYYY-WW.md`)를 자동 생성한다.
- 실패 에피소드는 다음 사이클 PLAN 단계에 `failure_hints_block`으로 주입된다.

## 6) 우선순위 규칙

| 우선순위 | 대상 | 설명 |
|---|---|---|
| 1 | `knowledge-base/` | 모든 에이전트 지식의 단일 SoT |
| 2 | 이 파일 (`AGENTS.md`) | 프로젝트 공통 운영 규칙 |
| 3 | 모듈 `AGENTS.md` | 모듈별 아키텍처·코딩 규칙 |
| 4 | `rag-engine/` | RAG 인덱스 관리 (ChromaDB + BM25) |
| 5 | `learning-engine/` | 학습 데이터·모델 관리 |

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
> 실행 모드(Solo/Standard/Full)에 따라 사이클에 포함되는 단계가 다르다.

### 4-1) 전결 매트릭스 (adaptive)

| 전환 | 필요 orgLevel | 비고 |
|---|---|---|
| `SOLO_EXECUTE -> CYCLE_END` | `orchestrator` (사용자 승인 필요) | Solo 모드 단일 실행 후 사이클 종료 |
| `PLAN -> WORK` | `orchestrator` | orchestrator가 WORK 착수를 승인한다 |
| `WORK -> REVIEW` | `orchestrator` 또는 `worker` | worker가 검토 승인; 부재 시 orchestrator 대행 |
| `REVIEW -> ADDITIONAL_WORK` | `orchestrator` | 추가 작업 복귀는 orchestrator 승인 필수 |
| `ADDITIONAL_WORK -> REVIEW` | `orchestrator` 또는 `worker` | worker가 검토 승인; 부재 시 orchestrator 대행 |
| `REVIEW -> CYCLE_END` | `orchestrator` (사용자 승인 필요) | Standard 모드: REVIEW 후 바로 사이클 종료 |
| `REVIEW -> COMPOUND` | `orchestrator` | Full 모드: 최종 통합 단계는 orchestrator 승인 필수 |
| `COMPOUND -> CYCLE_END` | `orchestrator` (사용자 승인 필요) | Full 모드: 사이클 종료는 orchestrator + 사용자 확인 필수 |
