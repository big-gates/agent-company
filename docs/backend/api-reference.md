# HTTP + WebSocket API 레퍼런스

## API 카테고리

```mermaid
mindmap
  root((API))
    Runtime Control
      POST /api/runtime/init
      POST /api/runtime/start
      POST /api/runtime/stop
      GET /api/runtime/status
      GET /api/runtime/health
      POST /api/runtime/pause
      POST /api/runtime/resume
    Agents
      POST /api/runtime/agents
      PATCH /api/runtime/agents/:id
      GET /api/runtime/org-chart
      GET /api/runtime/agent-guidelines
      GET /api/runtime/providers
    Directives
      POST /api/runtime/directives
      GET /api/runtime/directives
      GET /api/runtime/directives/history
    Approval
      POST /api/runtime/approval/validate
      POST /api/runtime/approval/user
    Scaling
      GET /api/runtime/scaling/policy
      POST /api/runtime/scaling/policy
      GET /api/runtime/scaling/status
      POST /api/runtime/scaling/reconcile
    Monitoring
      GET /api/runtime/metrics
      GET /api/runtime/experience-stats
      GET /api/runtime/experience-timeline
      GET /api/runtime/cycle-report
      GET /api/runtime/cycle-completion
    Operating Mode
      GET /api/runtime/mode
      POST /api/runtime/mode
    WebSocket
      ws://ws/runtime
```

## HTTP API

기본 URL: `http://127.0.0.1:4070`

### 오류 응답 형식

```json
{
  "errorCode": "VALIDATION_ERROR",
  "message": "workdir를 지정해 주세요."
}
```

| 코드 | HTTP 상태 |
|---|---|
| `VALIDATION_ERROR` | 400 |
| `FORBIDDEN` | 403 |
| `NOT_FOUND` | 404 |
| `INTERNAL_ERROR` | 500 |

### Runtime Control

| 메서드 | 경로 | 설명 |
|---|---|---|
| `GET` | `/api/runtime/health` | 서버 상태 확인 (`{ ok, now }`) |
| `GET` | `/api/runtime/status?workdir=` | 런타임 상태 스냅샷 조회 |
| `POST` | `/api/runtime/init` | 워크스페이스 초기화 (`{ workdir, reset }`) |
| `POST` | `/api/runtime/start` | 런타임 시작 (기존 워크스페이스 재사용) |
| `POST` | `/api/runtime/stop` | 런타임 중지 |
| `POST` | `/api/runtime/pause` | 런타임 일시정지 |
| `POST` | `/api/runtime/resume` | 런타임 재개 |

### Agents

| 메서드 | 경로 | 설명 |
|---|---|---|
| `POST` | `/api/runtime/agents` | 에이전트 생성 (`{ workdir, type, displayName, orgLevel, roleName, ... }`) |
| `PATCH` | `/api/runtime/agents/{agentId}` | 에이전트 부분 업데이트 |
| `GET` | `/api/runtime/org-chart?workdir=` | 조직도 조회 (nodes, groups, approvalRules) |
| `GET` | `/api/runtime/agent-guidelines?workdir=` | 에이전트 가이드라인 (역할 목록) |
| `GET` | `/api/runtime/providers` | 사용 가능한 AI 프로바이더 목록 |

### Directives

| 메서드 | 경로 | 설명 |
|---|---|---|
| `POST` | `/api/runtime/directives` | Directive 제출 (CEO 전용, `x-agent-company-user-role=ceo`) |
| `GET` | `/api/runtime/directives?workdir=&status=&limit=` | Directive 목록 조회 |
| `GET` | `/api/runtime/directives/history?workdir=` | Directive 이력 조회 |

### Approval

| 메서드 | 경로 | 설명 |
|---|---|---|
| `POST` | `/api/runtime/approval/validate` | 전결 승인 검증 (`{ fromStage, toStage, approverAgentId }`) |
| `POST` | `/api/runtime/approval/user` | CEO 최종 승인 (`COMPOUND→CYCLE_END` 전용) |

### Scaling

| 메서드 | 경로 | 설명 |
|---|---|---|
| `GET` | `/api/runtime/scaling/policy?workdir=` | 스케일링 정책 조회 |
| `POST` | `/api/runtime/scaling/policy` | 스케일링 정책 설정 |
| `GET` | `/api/runtime/scaling/status?workdir=&chiefGroupId=` | 스케일링 현황 |
| `POST` | `/api/runtime/scaling/reconcile` | 스케일링 조정 실행 |

### Monitoring

| 메서드 | 경로 | 설명 |
|---|---|---|
| `GET` | `/api/runtime/metrics?workdir=&limit=` | 메트릭 이벤트 조회 (최대 2000) |
| `GET` | `/api/runtime/experience-stats?workdir=` | 경험 통계 (성공률, 에이전트 랭킹) |
| `GET` | `/api/runtime/experience-timeline?workdir=` | 경험 타임라인 (30일 차트) |
| `GET` | `/api/runtime/cycle-report?workdir=&workId=` | 사이클 보고서 (Markdown) |
| `GET` | `/api/runtime/cycle-completion?workdir=` | 사이클 완료 현황 위젯 |

### Operating Mode

| 메서드 | 경로 | 설명 |
|---|---|---|
| `GET` | `/api/runtime/mode?workdir=` | 현재 운영 모드 조회 |
| `POST` | `/api/runtime/mode` | 운영 모드 변경 (`governed` / `silicon-valley`) |

## WebSocket

### 엔드포인트

`ws://127.0.0.1:4070/ws/runtime`

### 구독

```json
{
  "type": "runtime:subscribe",
  "requestId": "req-1234",
  "payload": { "workdir": "/path/to/workdir" }
}
```

### 서버 이벤트

| 이벤트 타입 | 설명 |
|---|---|
| `runtime:connected` | WebSocket 연결 완료 |
| `runtime:subscribed` | 워크스페이스 구독 완료 |
| `runtime:snapshot` | 전체 런타임 상태 스냅샷 |
| `runtime:log` | 로그 메시지 (단계 전환, 진행률 `PROGRESS:{pct}:{desc}`) |
| `runtime:agent_stream` | 에이전트 CLI 출력 스트리밍 (`stream: stdout/stderr/system`) |
| `runtime:directive` | Directive 상태 변경 |
| `runtime:scaling` | 스케일링 이벤트 (증감) |
| `runtime:error` | 오류 발생 |

### Envelope 형식

```json
{
  "type": "runtime:snapshot",
  "version": "1.0",
  "requestId": "req-5678",
  "timestamp": "2026-02-20T07:00:00.000Z",
  "payload": { }
}
```
