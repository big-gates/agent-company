# 데이터 흐름

## Directive 실행 시퀀스

```mermaid
sequenceDiagram
    actor CEO as CEO (사용자)
    participant Dash as Dashboard
    participant MCP as MCP Server
    participant Chief as Chief Agent
    participant Lead as Lead Agent
    participant Member as Member Agent
    participant CLI as AI CLI
    participant RAG as RAG Engine

    CEO->>Dash: Directive 제출
    Dash->>MCP: POST /api/runtime/directives
    MCP->>MCP: WorkTask 생성 (chief별)

    Note over MCP: PLAN 단계
    MCP->>RAG: 컨텍스트 검색 (role=chief)
    RAG-->>MCP: 관련 청크 (Top-5)
    MCP->>MCP: 프롬프트 조립 (RAG + 경험 + git history)
    MCP->>CLI: claude/gemini/codex 실행
    CLI-->>MCP: execution-plan.md 생성
    MCP->>MCP: Plan Quality Gate (score ≥ 50)

    Note over MCP: 승인 체크
    MCP->>MCP: should_approve_transition(PLAN→WORK)

    Note over MCP: WORK 단계
    MCP->>Chief: WORK 프롬프트 전달
    Chief->>CLI: CLI 실행 (lead 먼저)
    CLI-->>MCP: stdout/stderr 스트리밍
    MCP->>Dash: runtime:agent_stream (WebSocket)
    Dash->>CEO: 실시간 진행률 표시

    opt 멀티 에이전트
        MCP->>Member: 병렬 WORK 실행 (worktree)
        Member->>CLI: CLI 실행
    end

    Note over MCP: REVIEW 단계
    MCP->>MCP: git diff 분석
    MCP->>MCP: review-report.md 생성

    Note over MCP: COMPOUND 단계
    MCP->>MCP: 산출물 통합
    MCP->>MCP: 커밋 생성

    Note over MCP: CYCLE_END
    MCP->>Dash: runtime:snapshot (완료)
    Dash->>CEO: 보고서 표시
    CEO->>Dash: 최종 승인
```

## WebSocket 이벤트 흐름

```mermaid
sequenceDiagram
    participant Dash as Dashboard
    participant WS as WebSocket Server

    Dash->>WS: runtime:subscribe { workdir }
    WS-->>Dash: runtime:connected
    WS-->>Dash: runtime:subscribed
    WS-->>Dash: runtime:snapshot (전체 상태)

    loop 사이클 진행 중
        WS-->>Dash: runtime:log (단계 전환, 상태)
        WS-->>Dash: runtime:agent_stream (stdout/stderr)
        WS-->>Dash: runtime:directive (상태 변경)
        WS-->>Dash: runtime:scaling (증감 이벤트)
    end
```

## 데이터 저장 위치

| 데이터 | 경로 | 형식 |
|---|---|---|
| 에이전트 정의 | `~/.agentCompany/agents.json` | JSON |
| 설정 | `~/.agentCompany/settings.json` | JSON |
| 런타임 로그 | `{workdir}/.agentCompany/logs/` | NDJSON |
| 메트릭 | `{workdir}/.agentCompany/logs/metrics.ndjson` | NDJSON |
| 경험 에피소드 | `{workdir}/.agentCompany/experience/` | JSON |
| 사이클 보고서 | `{workdir}/.agentCompany/knowledge-base/history/summaries/` | Markdown |
| 프로젝트 컨텍스트 | `{workdir}/.agentCompany/project-context.json` | JSON |
| RAG 인덱스 | `{workdir}/.agentCompany/rag-engine-data/` | ChromaDB + Pickle |
