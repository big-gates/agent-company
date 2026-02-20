# API Contract

## 기본 규약

- API는 JSON(`application/json`)을 사용하고 필드 네이밍은 `camelCase`를 기본으로 한다.
- 신규 일반 API는 `/api/v1/...`를 기본 경로로 사용한다.
- 런타임 제어 API는 호환성 이유로 `/api/runtime/*`를 예외 경로로 유지한다.

## HTTP 오류 응답 규약

- 현재 Runtime HTTP 오류 응답 포맷은 아래 2개 필드를 사용한다.
- `requestId`는 WebSocket 오류(`runtime:error`)에서 제공한다.

```json
{
  "errorCode": "VALIDATION_ERROR",
  "message": "workdir를 지정해 주세요."
}
```

오류 코드:

- `VALIDATION_ERROR` (400)
- `NOT_FOUND` (404)
- `INTERNAL_ERROR` (500)

## Runtime API (Web <-> MCP)

### HTTP

`GET /api/runtime/health`

```json
{
  "ok": true,
  "now": "2026-02-20T07:00:00.000Z"
}
```

`GET /api/runtime/status?workdir=<absolute-path>`

- `workdir`는 선택값이다.
- `workdir`가 없으면 서버는 현재 실행 중 런타임의 workdir을 사용한다.
- 현재 실행 중 런타임이 없고 `workdir`도 없으면 `VALIDATION_ERROR`를 반환한다.

`POST /api/runtime/init`

요청:

```json
{
  "workdir": "/path/to/workdir",
  "reset": false
}
```

- `reset=true`이면 기존 `/path/to/workdir/.agentCompany`를 삭제 후 재초기화한다.
- 초기화 시 `tasks/queue.json`은 샘플 데이터 없이 빈 배열(`[]`)로 생성한다.
- 초기화 시 원본 `@docs` 트리를 `/path/to/workdir/.agentCompany/docs`로 미러 복사한다.

`POST /api/runtime/start`

요청:

```json
{
  "workdir": "/path/to/workdir"
}
```

`POST /api/runtime/stop`

요청:

```json
{
  "workdir": "/path/to/workdir"
}
```

- `workdir`는 선택값이다.
- 실행 중 런타임이 없는 상태에서 `workdir` 없이 호출하면 빈 스냅샷을 반환한다.

`GET /api/runtime/providers`

응답:

```json
{
  "providers": [
    {
      "provider": "codex",
      "binary": "codex",
      "installed": true,
      "creatable": true
    }
  ]
}
```

`GET /api/runtime/agent-guidelines?workdir=<absolute-path>`

응답:

```json
{
  "workdir": "/path/to/workdir",
  "docsRoot": "/path/to/workdir/.agentCompany/docs",
  "orgLevels": ["chief", "lead", "member"],
  "roles": [
    {
      "roleName": "strategy-chief",
      "orgLevel": "chief",
      "sourcePath": "/path/to/workdir/.agentCompany/docs/agents/roles/strategy-chief.md"
    }
  ]
}
```

`POST /api/runtime/agents`

요청:

```json
{
  "workdir": "/path/to/workdir",
  "type": "codex",
  "displayName": "Codex Builder",
  "personaSummary": "구현 중심",
  "orgLevel": "member",
  "roleName": "implementation-engineer",
  "primaryGoal": "기능 구현"
}
```

규칙:

- `orgLevel`은 `chief|lead|member` 중 하나여야 한다.
- `roleName`은 빈 문자열일 수 없다.

`PATCH /api/runtime/agents/{agentId}`

요청 필드는 부분 업데이트를 허용한다.
- `orgLevel`, `roleName`은 독립 필드로 업데이트한다.

`GET /api/runtime/org-chart?workdir=<absolute-path>`

응답:

```json
{
  "workdir": "/path/to/workdir",
  "generatedAt": "2026-02-21T01:20:00.000Z",
  "orgLevels": ["chief", "lead", "member"],
  "nodes": [
    {
      "agentId": "agent-uuid",
      "displayName": "Strategy Chief",
      "agentType": "claude",
      "orgLevel": "chief",
      "roleName": "strategy-chief",
      "primaryGoal": "범위/DoD 확정",
      "reportsTo": null,
      "approvableTransitions": ["PLAN->WORK", "REVIEW->COMPOUND"]
    }
  ],
  "approvalRules": [
    {
      "fromStage": "PLAN",
      "toStage": "WORK",
      "transitionKey": "PLAN->WORK",
      "requiredOrgLevels": ["chief"],
      "requiresUserApproval": false
    }
  ]
}
```

`POST /api/runtime/approval/validate`

요청:

```json
{
  "workdir": "/path/to/workdir",
  "fromStage": "WORK",
  "toStage": "REVIEW",
  "approverAgentId": "agent-uuid"
}
```

응답:

```json
{
  "ok": true,
  "allowed": true,
  "transitionKey": "WORK->REVIEW",
  "requiredOrgLevels": ["lead"],
  "requiresUserApproval": false,
  "approver": {
    "agentId": "agent-uuid",
    "displayName": "Delivery Lead",
    "orgLevel": "lead",
    "roleName": "delivery-lead"
  },
  "reason": "전결 통과"
}
```

`POST /api/runtime/command`

요청:

```json
{
  "workdir": "/path/to/workdir",
  "agent": "agent-uuid-or-role-id",
  "provider": "codex",
  "language": "Korean",
  "command": "버그 원인 분석해줘"
}
```

규칙:

- `provider`는 선택값이며 누락 시 `agent` 값을 대체 사용한다.
- 최종 provider는 `claude|gemini|codex` 중 하나로 해석 가능해야 한다.
- `language`는 선택값이며 최대 64자다.
- `command`가 `args:`로 시작하면 CLI 인자 모드로 실행한다.
- `language` 지시문은 프롬프트 모드에서만 자동 부착되고 `args:` 모드에서는 부착되지 않는다.

응답:

```json
{
  "ok": true,
  "requestId": "req-1234"
}
```

### RuntimeSnapshot 응답 스키마

```json
{
  "workdir": "/path/to/workdir",
  "initialized": true,
  "isRunning": false,
  "runtimeState": {},
  "liveState": {},
  "events": [],
  "stdout": [],
  "stderr": []
}
```

## WebSocket

- 경로: `/ws/runtime`

클라이언트 구독 메시지:

```json
{
  "type": "runtime:subscribe",
  "requestId": "req-1234",
  "payload": {
    "workdir": "/path/to/workdir"
  }
}
```

호환성 규칙:

- `payload.workdir` 대신 top-level `workdir`도 허용한다.
- 동일 `requestId` 재전송은 중복 처리하지 않는다.

서버 이벤트 타입:

- `runtime:connected`
- `runtime:subscribed`
- `runtime:snapshot`
- `runtime:log`
- `runtime:agent_stream`
- `runtime:error`

`runtime:agent_stream` payload:

```json
{
  "workdir": "/path/to/workdir",
  "agent": "agent-uuid-or-role-id",
  "stream": "stdout",
  "content": "line",
  "requestId": "req-1234",
  "timestamp": "2026-02-20T07:00:00.000Z"
}
```

- `stream` 값은 `stdout|stderr|system`을 사용한다.
- 명령 시작/종료/타임아웃 같은 시스템 메시지는 `system` 스트림으로 전달한다.

## Envelope 규약

모든 WebSocket 메시지는 아래 envelope를 따른다.

```json
{
  "type": "runtime:snapshot",
  "version": "1.0",
  "requestId": "req-5678",
  "timestamp": "2026-02-20T07:00:00.000Z",
  "payload": {}
}
```

추적 규칙:

- envelope `requestId`는 서버 이벤트 단위 식별자다.
- 명령 실행 상관관계는 `runtime:agent_stream.payload.requestId`를 기준으로 추적한다.

## 변경 관리

- Runtime HTTP/WS 스키마 변경 시 본 문서를 먼저 갱신한다.
- 인증/실행 정책이 변경되면 `project-guidelines/agent-communication-auth.md`를 함께 갱신한다.
