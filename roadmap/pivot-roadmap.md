# agentCompany Pivot Roadmap

## 비전

> **사람은 결정적 순간에만 개입하고, 에이전트들이 자율적으로 협업하여 업무를 수행한다.**
> 개발뿐 아니라 재무/회계, 사업기획, 법무 등 **어떤 업무 도메인이든** 부서를 구성하면 동작한다.
> 장기적으로 **도메인 특화 자체 모델(회사 자산)**을 구축하여 외부 모델 의존을 줄인다.
>
> 상세 24개월 로드맵: [external-to-own-llm-24month-roadmap.md](./external-to-own-llm-24month-roadmap.md)

## AS-IS vs TO-BE

| 구분 | AS-IS (현재) | TO-BE (피벗 후) |
|------|-------------|-----------------|
| 최상위 단위 | 단일 워크스페이스 | **여러 프로젝트** |
| 조직 구조 | Chief → Lead → Member 고정 계층 | **사용자 정의 부서/팀** (자유 구성) |
| 워킹디렉터리 | 1개 (전체 모노레포) | **부서마다 독립 디렉터리** |
| 에이전트 배치 | 전체에 할당 | **부서별 자유 배치** |
| 실행 방식 | directive → 고정 사이클 (PLAN→WORK→REVIEW→COMPOUND) | **에이전트 자율 제안 → 승인 → 실행** |
| 협업 | 계층 내 위임 | **부서 간 크로스 컨텍스트 공유** |
| 사용자 역할 | CEO (명령자) | **승인자 + 감독자** (제안 검토) |

## 핵심 컨셉

```
사용자
 └─ 프로젝트 A ("내 스타트업")
 │   ├─ 백엔드팀     → /path/to/backend    → [claude, codex]
 │   ├─ 프론트팀     → /path/to/frontend   → [gemini, claude]
 │   ├─ ML팀        → /path/to/ml         → [claude]
 │   ├─ Android팀   → /path/to/android    → [gemini]
 │   ├─ 재무팀       → /path/to/finance    → [claude]
 │   └─ 사업팀       → /path/to/business   → [gemini]
 │
 └─ 프로젝트 B ("사이드 프로젝트")
     ├─ 풀스택       → /path/to/fullstack  → [claude]
     └─ 디자인       → /path/to/design     → [gemini]
```

## Phase 개요

| Phase | 이름 | 핵심 목표 | 상세 문서 |
|-------|------|----------|----------|
| **0** | Foundation — 데이터 모델 재설계 | Project, Department, Agent 3-tier 모델 구축 | [01-data-model.md](./01-data-model.md) | **DONE** |
| **1** | Backend API 재설계 | 새 데이터 모델 기반 REST API 전면 교체 | [02-backend-api.md](./02-backend-api.md) | **DONE** |
| **2** | Agent Execution Engine | 부서별 독립 에이전트 실행 엔진 | [03-agent-execution.md](./03-agent-execution.md) | **DONE** |
| **3** | Cross-Department Collaboration | 부서 간 컨텍스트 공유 + 이벤트 버스 | [04-cross-department.md](./04-cross-department.md) | **DONE** |
| **4** | Proposal System | 에이전트 자율 제안 → 승인 → 실행 플로우 | [05-proposal-system.md](./05-proposal-system.md) | **DONE** |
| **5** | Frontend Dashboard 재설계 | 멀티 프로젝트/부서 대시보드 UI | [06-frontend-dashboard.md](./06-frontend-dashboard.md) | **DONE** |
| **6** | Migration & Cleanup | 기존 코드 정리, 데이터 마이그레이션 | [07-migration-plan.md](./07-migration-plan.md) | **DONE** |
| **7** | Intelligence & Learning | 학습 루프, 제안 품질 개선, 자동화 고도화 | [08-future-vision.md](./08-future-vision.md) | **DONE** (7-1~7-3) |

## Phase 의존성

```
Phase 0 (Data Model)
    │
    ├──→ Phase 1 (Backend API)
    │        │
    │        ├──→ Phase 2 (Execution Engine)
    │        │        │
    │        │        ├──→ Phase 3 (Cross-Department)
    │        │        │        │
    │        │        │        └──→ Phase 4 (Proposal System)
    │        │        │
    │        │        └──→ Phase 5 (Frontend) ← Phase 1에도 의존
    │        │
    │        └──→ Phase 5 (Frontend)
    │
    └──→ Phase 6 (Migration) ← 모든 Phase 완료 후
              │
              └──→ Phase 7 (Intelligence)
```

## 재사용 가능한 기존 자산

| 기존 모듈 | 재사용 부분 | 변경 필요 |
|-----------|-----------|----------|
| `mcp-server` (Rust/Axum) | HTTP 프레임워크, WebSocket 인프라 | API 라우트 전면 재설계 |
| `web` (React/Vite) | 빌드 시스템, UI 컴포넌트 라이브러리 | 페이지 구조 전면 재설계 |
| `auto_stage_executor.rs` | CLI 실행 로직 (claude/codex/gemini 호출) | 부서별 실행으로 리팩터링 |
| `cli_resolution.rs` | 에이전트 타입별 CLI 인자 조립 | 거의 그대로 재사용 |
| `experience_store.rs` | 에피소드 저장/로드 | 부서 단위로 스코프 변경 |
| `reflection_engine.rs` | 리플렉션/인사이트 생성 | 제안 시스템에 통합 |
| `project_analyzer.rs` | 프로젝트 구조 분석 | 부서별 워킹디렉터리 분석으로 확장 |
| `designsystem` | Material3 토큰 | 그대로 재사용 |
| `rag-engine` | 하이브리드 검색 | 프로젝트/부서별 인덱스로 확장 |

## 기술 스택 (변경 없음)

| 레이어 | 기술 |
|--------|------|
| Backend | Rust 2024 + Axum 0.8 + Tokio |
| Frontend | React 19 + Vite 7 + Zustand + TanStack Query |
| Storage | File-based JSON/Markdown (기존 유지) |
| AI Agents | claude, codex, gemini CLI |
| Search | RAG Engine (ChromaDB + BM25) |
