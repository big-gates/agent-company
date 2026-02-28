# 시스템 아키텍처 개요

## 전체 구성도

```mermaid
graph TB
    CEO["CEO (사용자)"]
    Dashboard["Web Dashboard<br/>React/Vite :5173"]
    MCP["MCP Server<br/>Rust/Axum :4070"]
    Runtime["Agent Runtime"]
    RAG["RAG Engine<br/>Python/uv"]
    KB["Knowledge Base<br/>knowledge-base/"]
    Storage[".agentCompany/<br/>워크스페이스 스토리지"]

    Claude["claude CLI"]
    Gemini["gemini CLI"]
    Codex["codex CLI"]

    CEO -->|"Directive 지시"| Dashboard
    Dashboard <-->|"REST API<br/>HTTP"| MCP
    Dashboard <-->|"WebSocket<br/>ws://:4070/ws/runtime"| MCP

    MCP --> Runtime
    Runtime -->|"CLI 실행"| Claude
    Runtime -->|"CLI 실행"| Gemini
    Runtime -->|"CLI 실행"| Codex

    MCP -->|"검색 쿼리"| RAG
    RAG -->|"인덱싱/검색"| KB
    MCP -->|"읽기/쓰기"| Storage

    style CEO fill:#f9f,stroke:#333,stroke-width:2px
    style Dashboard fill:#bbf,stroke:#333
    style MCP fill:#fbb,stroke:#333
    style RAG fill:#bfb,stroke:#333
    style KB fill:#ffb,stroke:#333
```

## 컴포넌트 설명

### Web Dashboard (React/Vite)

- **포트**: `:5173` (개발 모드), 프로덕션은 MCP Server가 정적 파일 서빙
- **역할**: CEO가 에이전트를 관리하고, Directive(지시)를 내리고, 진행 상황을 모니터링하는 UI
- **주요 기능**:
  - 에이전트 생성/수정/삭제
  - Directive 제출 및 상태 추적
  - 실시간 진행률 표시 (WebSocket)
  - 사이클 보고서 열람
  - 경험 통계 대시보드

### MCP Server (Rust/Axum)

- **포트**: `:4070`
- **역할**: 전체 시스템의 핵심 백엔드. 런타임 사이클 관리, 에이전트 오케스트레이션, 전결 승인 처리
- **주요 모듈**:
  - `runtime_control.rs` - 비즈니스 로직 (사이클 루프, 단계 전환, 에이전트 실행)
  - `auto_stage_executor.rs` - 자동 단계 실행기 (CLI 호출, 재시도, 실패 감지)
  - `stage_prompting.rs` - 단계별 프롬프트 생성
  - `organization_routing.rs` - 조직 구조 기반 작업 라우팅
  - `reflection_engine.rs` - 경험 학습 반성 엔진
  - `project_analyzer.rs` - 프로젝트 컨텍스트 분석기
- **통신**:
  - REST API: `POST /api/runtime/directives`, `GET /api/runtime/status` 등
  - WebSocket: `ws://:4070/ws/runtime` (이벤트: `runtime:snapshot`, `runtime:agent_stream`, `runtime:log`)

### Agent Runtime

- **역할**: 실제 AI CLI 도구(claude, gemini, codex)를 서브프로세스로 실행
- **지원 CLI**:
  - `claude -p --dangerously-skip-permissions` - Claude (비대화형 모드)
  - `gemini -y -p` - Gemini (자동 승인 + 비대화형)
  - `codex exec -s danger-full-access` - Codex (전체 접근 모드)
- **실행 방식**: WORK 단계에서만 자동 실행. 프롬프트를 조립하여 CLI에 전달하고 stdout/stderr를 캡처

### RAG Engine (Python/uv)

- **역할**: knowledge-base/ 문서를 인덱싱하고 하이브리드 검색(Dense + BM25 RRF) 제공
- **스토리지**: ChromaDB (`data/.chroma/`) + BM25 (`data/bm25_index.pkl`)
- **CLI 진입점**: `rag-engine/cli.py` (`ingest` / `search` / `status`)
- **역할별 Top-K**: chief=5, lead=3, member=2

### Knowledge Base

- **역할**: 모든 에이전트 문서의 단일 SoT (Single Source of Truth)
- **도메인**: `agents/`, `governance/`, `operations/`, `technical/`, `rag-pipeline/`, `history/`
- **인덱싱 설정**: `_rag-config/` (도메인 분류, 청킹 규칙, 인덱스 매니페스트)

### 워크스페이스 스토리지 (.agentCompany/)

- **역할**: 런타임 데이터, 설정, 로그, RAG 데이터 등 모든 작업 파일을 보관
- **주요 파일**: `settings.json`, `agents.json`, `project-context.json`, `AGENTS.md`
- **상세**: [`workspace-structure.md`](./workspace-structure.md) 참조

## 통신 프로토콜

### REST API

모든 API는 `http://127.0.0.1:4070` 기준입니다.

| 메서드 | 경로 | 설명 |
|---|---|---|
| `POST` | `/api/runtime/workdir` | 워크스페이스 초기화 |
| `POST` | `/api/runtime/directives` | Directive 제출 |
| `GET` | `/api/runtime/status` | 런타임 상태 조회 |
| `GET` | `/api/runtime/cycle-report` | 사이클 보고서 조회 |
| `GET` | `/api/runtime/experience-stats` | 경험 통계 조회 |
| `POST` | `/api/runtime/pause` | 런타임 일시 정지 |
| `POST` | `/api/runtime/resume` | 런타임 재개 |

### WebSocket

- **엔드포인트**: `ws://127.0.0.1:4070/ws/runtime`
- **이벤트 종류**:
  - `runtime:snapshot` - 전체 런타임 상태 스냅샷
  - `runtime:agent_stream` - 에이전트 출력 스트리밍
  - `runtime:log` - 로그 메시지 (`stream="progress"` 포함)
