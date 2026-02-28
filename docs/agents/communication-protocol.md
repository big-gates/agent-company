# 에이전트 커뮤니케이션 프로토콜

## 메시지 형식

에이전트 간 메시지는 `POST /api/runtime/messages` API를 통해 전송됩니다.

### 필수 필드

| 필드 | 타입 | 설명 |
|---|---|---|
| `workdir` | string | 워크스페이스 경로 |
| `directiveId` | string | 관련 Directive ID |
| `workId` | string | 작업 단위 ID |
| `fromPrincipalType` | string | `agent` 또는 `ceo-user` |
| `fromAgent` | string | 발신 에이전트 (agent 타입일 때 필수) |
| `toAgent` | string | 수신 에이전트 |
| `channel` | string | 메시지 채널 |
| `operatingMode` | string | 현재 운영 모드 |
| `riskLevel` | string | `low` / `high` / `unknown` |
| `summary` | string | 메시지 요약 |
| `requiredAction` | string | 필요한 조치 |
| `requiredApprover` | string | 필요한 승인자 |
| `dueBy` | string | 기한 (RFC3339 UTC) |

## 채널

| 채널 | 용도 | 주요 발신자 |
|---|---|---|
| `directive` | CEO 지시 전달 | CEO → Chief |
| `plan` | 실행 계획 공유 | Chief → Lead |
| `work` | 구현 상태 보고 | Member → Lead |
| `review` | 리뷰 결과 전달 | Lead → Chief |
| `risk` | 위험 에스컬레이션 | Any → Chief |

## 라우팅 규칙

- `fromPrincipalType=ceo-user`이면 `toAgent`는 `chief` 계층만 허용
- `fromAgent`와 `toAgent`는 동일 workdir에 등록된 에이전트여야 함
- `fromAgent`와 `toAgent`는 서로 달라야 함
- `riskLevel=high`이면 `requiredApprover`는 `chief` 계층 포함 필수

## SLA 규칙

| riskLevel | 승인자 요구 | 처리 우선순위 |
|---|---|---|
| `high` | chief 이상 | 즉시 처리 |
| `low` | lead 이상 | 일반 처리 |
| `unknown` | 상황에 따라 판단 | 일반 처리 |

## 핸드오프 계약

역할 전환 시 반드시 전달해야 하는 6가지 항목:

1. **work-id와 범위/비범위** — 작업 식별자와 포함/제외 범위
2. **완료 기준 (DoD)** — 정량적 완료 조건
3. **실행한 검증 명령과 결과** — 재현 가능한 검증 증빙
4. **남은 리스크 (P1/P2/P3)** — 미해결 위험 분류
5. **관련 파일 경로** — 변경된 파일 목록
6. **다음 승인 필요 항목** — 후속 단계 승인 요건

## 교차 Workdir 협업 (Draft)

서로 다른 워크스페이스 간 협업을 위한 핸드오프 API입니다.

### 흐름

1. `POST /api/runtime/handoffs` — 협업 요청 생성
2. `POST /api/runtime/handoffs/{id}/approve` — 대상 워크스페이스에서 승인
3. 작업 실행
4. `POST /api/runtime/handoffs/{id}/complete` — 완료 보고

### 추적 이벤트

- `handoff.requested` → `handoff.approved` → `handoff.started` → `handoff.completed`
- 또는 `handoff.rejected` / `handoff.blocked`

### 정책 호환성

- `operatingMode`, `riskLevel`, 승인 레벨 규칙 충돌 시 자동 진행 금지
- 충돌 시 `chief` 또는 사용자 승인으로 강등
