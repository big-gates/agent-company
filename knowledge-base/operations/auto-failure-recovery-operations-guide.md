# Auto Failure Recovery Operations Guide (WS-2)

## Source
- workId: `work-fc82e7ed-1-20260224-231745287`
- source: `.agentCompany/work/work-fc82e7ed-1-20260224-231745287/work/a070da46-086c-4259-9274-f7671d48efdd/auto-failure-recovery-operations-guide.md`

## Owner
- Owner: `implementation-engineer`
- Delegated by: `delivery-lead`
- Reviewer: `delivery-lead`

## 목적

- 자동 실행 실패를 감지했을 때, 시스템 자동 복구와 운영자 수동 개입의 경계를 명확히 한다.
- `governed` 모드 승인 체계를 깨지 않고 `WORK` 단계 중단 시간을 최소화한다.

## 적용 범위

- 대상: 자동 실행 중 발생하는 `runtime stop`, `stage CLI failure`, `approval gate blocked`
- 비대상: 신규 기능 배포/스키마 마이그레이션/권한 체계 변경

## 장애 유형 분류

| 분류 | 감지 신호 | 자동 조치 | 수동 조치 |
|---|---|---|---|
| F1 런타임 중단 요청 | 취소 이유에 `RUNTIME_STOP_*` 포함 | task 상태를 `pending`으로 복구 | 원인 확인 후 재개 시점 승인 |
| F2 단계 실행 실패 | `stage.execution.blocked` + `blockedType=stage-cli-failure` | `WORK` 단계에서 `readjust` task 자동 생성 | 실패 원인 교정 후 재실행 지시 |
| F3 승인 게이트 차단 | `approval.blocked` 이벤트 | 자동 진행 중단(정책 준수) | chief/사용자 승인 후 단계 전환 재시도 |

## 자동 복구 정책

1. F1: 런타임 중단 신호 감지 시 즉시 `pending` 복구
- 목적: 일시중단 요청과 실제 오류를 구분해 불필요한 blocked 누적 방지

2. F2: `WORK` 실패 시 재조정 태스크 자동 생성
- 기존 blocked work 직접 보정 금지
- 신규 `readjust` workId 생성 후 PLAN부터 재진입
- `directive_auto_approve=true`일 때 자동 승인 이벤트 부착

3. F3: 승인 정책 차단은 우회하지 않음
- governed 규칙 위반 가능성이 있어 자동 우회 금지
- lead/chief/user 승인 흐름으로만 해소

## 수동 개입 및 에스컬레이션

| 조건 | SLA | 담당 | 에스컬레이션 |
|---|---|---|---|
| 동일 workId에서 F2 2회 이상 반복 | 30분 내 | `delivery-lead` | `strategy-chief`에 원인/완화안 보고 |
| 승인 게이트 차단 1시간 초과 | 60분 내 | `delivery-lead` | CEO 승인 요청 패킷 제출 |
| readjust task 연쇄 생성 3회 이상 | 즉시 | `delivery-lead` | 정책/범위 재설계로 `REVIEW -> ADDITIONAL_WORK` 요청 |

## 운영 체크리스트 (Runbook)

1. 감지
- `metrics.ndjson`에서 `stage.execution.interrupted`, `stage.execution.blocked`, `task.readjustment.created` 확인

2. 분류
- F1/F2/F3 중 어떤 유형인지 분류하고 원인 문자열을 1줄 요약

3. 복구
- 자동 조치 결과(`pending 복구`, `readjust 생성`, `approval blocked`)를 검증

4. 보고
- `lead-member-execution.md`와 `verification-log.md`에 원인/조치/잔여 리스크 기록

## 근거 코드 경로

- `mcp-server/src/application/usecases/runtime_control.rs`
  - `runtime stop` 감지 시 `pending` 복구 로직
  - `stage-cli-failure` 감지 시 `readjust` task 생성 로직
  - `task.readjustment.created` metrics 이벤트 기록

## 롤백 원칙

- 자동 복구 실패 시 기존 task를 직접 수정하지 않는다.
- 새 `readjust` task에서 수정/검증을 수행하고, 기존 task는 원인 증빙용으로 보존한다.
