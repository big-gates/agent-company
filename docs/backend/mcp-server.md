# MCP Server 아키텍처

## 헥사고날 아키텍처

```mermaid
graph TB
    subgraph Inbound["Inbound Adapters"]
        HTTP["HTTP Router<br/>Axum handlers"]
        WS["WebSocket<br/>ws/runtime"]
    end

    subgraph App["Application (UseCases)"]
        RC["runtime_control<br/>사이클 루프, 단계 전환"]
        ASE["auto_stage_executor<br/>CLI 실행, 재시도"]
        SP["stage_prompting<br/>프롬프트 생성"]
        OR["organization_routing<br/>작업 라우팅"]
        RE["reflection_engine<br/>경험 반성"]
        PA["project_analyzer<br/>프로젝트 분석"]
        RAG["rag_context<br/>RAG 검색"]
        ES["experience_store<br/>에피소드 저장"]
        RPT["reporting<br/>보고서 생성"]
    end

    subgraph Outbound["Outbound Adapters"]
        PERSIST["Persistence<br/>파일 기반 저장"]
        CLI["CLI Execution<br/>claude/gemini/codex"]
    end

    HTTP --> RC
    WS --> RC
    RC --> ASE
    RC --> SP
    RC --> OR
    RC --> RE
    RC --> PA
    RC --> RAG
    RC --> ES
    RC --> RPT
    ASE --> CLI
    RC --> PERSIST
    ES --> PERSIST
    RPT --> PERSIST

    style Inbound fill:#bbf,stroke:#333
    style App fill:#fbb,stroke:#333
    style Outbound fill:#bfb,stroke:#333
```

## 주요 모듈

### runtime_control.rs (~15,100줄)

핵심 비즈니스 로직. 런타임 사이클 루프, 단계 전환, 에이전트 오케스트레이션을 담당합니다.

- `RuntimeExecutionState` — 런타임 상태 관리 (paused_workdirs, 스냅샷)
- `run_runtime_loop()` — 메인 루프 (1.5초 간격)
- `resolve_stage_executors()` → `build_work_execution_plan()` — 멀티 에이전트 실행 계획
- `resolve_cli_args()` — CLI 인자 조립 (provider별 분기)
- `build_claude_system_prompt()` — Claude용 시스템 프롬프트 생성
- `translate_korean_keywords()` — 한글→영어 키워드 변환

### auto_stage_executor.rs

자동 단계 실행기. WORK 단계에서 CLI를 서브프로세스로 호출하고 결과를 캡처합니다.

- `read_plan_stage_context()` — PLAN 산출물 로드 (execution-plan.md, chief-brief.md)
- `detect_failure_kind()` — 실패 분류 (ArtifactOnly, PlanArtifactMissing 등)
- `run_verification_commands()` — 검증 명령 실행
- `save_work_snapshot()` / `load_last_work_snapshot()` — 30초 스냅샷
- `detect_progress_percent()` — 진행률 파싱

### stage_prompting.rs

단계별 프롬프트를 조립합니다.

- `build_stage_instructions()` — PLAN/WORK/REVIEW/COMPOUND 단계별 지시문
- `build_auto_stage_command()` — 22개 파라미터로 전체 프롬프트 생성
- PLAN: git ls-files 탐색 강제, Workstream 테이블 포맷, 추론 단계 0

### organization_routing.rs

조직 구조 기반 작업 라우팅 및 전문성 점수 계산.

- `compute_expertise_bonus_by_agent_id()` — 도메인별 전문성 보너스 (0-10)
- `WorkRoutingPolicy` — 라우팅 정책 (experience_bonus_by_agent_id 포함)

### reflection_engine.rs

경험 학습 반성 엔진. 사이클 완료/실패 후 인사이트를 추출합니다.

- `run_reflection_pass()` — Claude Extended Thinking으로 반성
- `consolidate_insights()` — 5 에피소드마다 인사이트 통합

### project_analyzer.rs

프로젝트 구조를 분석하여 검증 명령을 추론합니다.

- `trigger_project_context_analysis()` — 비동기 분석 (init 시 + 5분 주기)
- Rust (Cargo.toml), Node (package.json), Python (pyproject.toml) 감지
- `ProjectContext::infer_verification_commands()` — 프로젝트별 검증 명령

## 핵심 파일 경로

| 파일 | 역할 |
|---|---|
| `src/application/usecases/runtime_control.rs` | 비즈니스 로직 |
| `src/application/usecases/runtime_control/auto_stage_executor.rs` | 자동 실행기 |
| `src/application/usecases/runtime_control/stage_prompting.rs` | 프롬프트 생성 |
| `src/application/usecases/runtime_control/organization_routing.rs` | 작업 라우팅 |
| `src/application/usecases/runtime_control/reflection_engine.rs` | 반성 엔진 |
| `src/application/usecases/runtime_control/project_analyzer.rs` | 프로젝트 분석 |
| `src/application/usecases/runtime_control/rag_context.rs` | RAG 컨텍스트 |
| `src/application/usecases/runtime_control/experience_store.rs` | 경험 저장소 |
| `src/application/usecases/runtime_control/reporting.rs` | 보고서 생성 |
| `src/application/ports/outbound.rs` | 포트 정의 (RuntimeExecutionSettings 등) |
| `src/application/dto/runtime.rs` | HTTP 요청/응답 DTO |
| `src/adapters/inbound/http/mod.rs` | HTTP 라우트 핸들러 |
| `src/adapters/outbound/persistence/mod.rs` | 파일 기반 영속성 |
| `src/infrastructure/config/mod.rs` | AppConfig (환경변수) |
