# API Contract

## 기본 규약

- 모든 API는 버전 경로를 사용한다. 예: `/api/v1/...`
- 단, 런타임 제어 호환성 엔드포인트는 `/api/runtime/*`를 예외로 허용한다.
- 오류 응답은 표준 구조를 사용한다.

## 오류 응답 예시

```json
{
  "errorCode": "VALIDATION_ERROR",
  "message": "agent-id is required",
  "requestId": "req-1234"
}
```

## 엔드포인트 범주

- Agent 관리: 생성/조회/수정/비활성화
- Persona/Role 관리: 문서 및 메타데이터 동기화
- Goal 관리: 생성/상태 전이/완료 처리
- Message 로그: 채널별 조회/필터링

## Runtime API (Web <-> MCP)

### HTTP

- `GET /api/runtime/health`
- `GET /api/runtime/status?workdir=<absolute-path>`
- `GET /api/runtime/providers`
- `POST /api/runtime/init`
- `POST /api/runtime/start`
- `POST /api/runtime/stop`
- `POST /api/runtime/command`

`init`/`start` 요청 body:

```json
{
  "workdir": "/path/to/workdir"
}
```

`command` 요청 body:

```json
{
  "workdir": "/path/to/workdir",
  "agent": "agent-uuid-or-role-id",
  "provider": "codex",
  "command": "버그 원인 분석해줘"
}
```

### WebSocket

- 경로: `/ws/runtime`
- 클라이언트 구독 메시지:

```json
{
  "type": "runtime:subscribe",
  "requestId": "req-1234",
  "payload": {
    "workdir": "/path/to/workdir"
  }
}
```

- 서버 이벤트 타입:
  - `runtime:connected`
  - `runtime:subscribed`
  - `runtime:snapshot`
  - `runtime:log`
  - `runtime:agent_stream`
  - `runtime:error`

### Envelope 규약

모든 WebSocket 메시지는 아래 envelope를 따른다.

```json
{
  "type": "runtime:snapshot",
  "version": "1.0",
  "requestId": "req-1234",
  "timestamp": "2026-02-20T07:00:00.000Z",
  "payload": {}
}
```
