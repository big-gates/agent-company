# API Contract

## 기본 규약

- 모든 API는 버전 경로를 사용한다. 예: `/api/v1/...`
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
