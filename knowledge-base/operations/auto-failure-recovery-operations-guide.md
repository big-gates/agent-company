---
domain: operations
audience: [chief, lead, member]
keywords: [auto,failure,recovery,operations,guide]
last-updated: 2026-03-01
---
# Auto Failure Recovery Operations Guide

## 목적

- 자동 실행 실패를 감지했을 때, 시스템 자동 복구와 운영자 수동 개입의 경계를 표준화한다.
- `governed` 모드 승인 체계를 유지하면서 `WORK` 단계 중단 시간을 최소화한다.

## 적용 범위

- 대상: 자동 실행 중 발생하는 `runtime stop`, `stage-cli-failure`, `approval gate blocked`
- 비대상: 신규 기능 배포, 스키마 마이그레이션, 권한 체계 변경

## 장애 유형 분류

| 분류 | 감지 신호 | 자동 조치 | 수동 조치 |
|---|---|---|---|
| F1 런타임 중단 요청 | 취소 이유에 `RUNTIME_STOP_*` 포함 | task 상태를 `pending`으로 복구 | 원인 확인 후 재개 승인 |
| F2 단계 실행 실패 | `stage.execution.blocked` + `blockedType=stage-cli-failure` | `readjust` task 자동 생성 | 실패 원인 교정 후 재실행 지시 |
| F3 승인 게이트 차단 | `approval.blocked` 이벤트 | 자동 진행 중단 | chief/사용자 승인 후 단계 전환 재시도 |

## 자동 복구 정책

1. F1: 런타임 중단 신호 감지 시 즉시 `pending` 복구
2. F2: `WORK` 실패 시 신규 `readjust` workId 생성 후 PLAN부터 재진입
3. F3: 승인 정책 차단은 우회하지 않음(자동 승인 강제 금지)

## 수동 개입 및 에스컬레이션 기준

| 조건 | SLA | 1차 담당 | 에스컬레이션 |
|---|---|---|---|
| 동일 workId에서 F2 2회 이상 반복 | 30분 내 | `delivery-lead` | `strategy-chief`에 원인/완화안 보고 |
| 승인 게이트 차단 1시간 초과 | 60분 내 | `delivery-lead` | CEO 승인 요청 패킷 제출 |
| `readjust` 3회 이상 연쇄 생성 | 즉시 | `delivery-lead` | 범위 재설계 후 `REVIEW -> ADDITIONAL_WORK` 요청 |

## 운영 Runbook

1. 감지: `metrics.ndjson`에서 `stage.execution.interrupted`, `stage.execution.blocked`, `task.readjustment.created` 확인
2. 분류: F1/F2/F3 유형 판정과 원인 1줄 요약
3. 복구: 자동 조치 결과(`pending`, `readjust`, `approval blocked`) 검증
4. 보고: 실행 근거를 `verification-log.md`에 기록

## 증빙 필수 항목

- 케이스별 입력 조건
- 발생 이벤트 라인
- 조치 결과
- 잔여 리스크와 다음 액션

## 금지 사항

- 기존 blocked task 직접 보정
- 승인 게이트 우회
- 근거 로그 없는 수동 상태 변경
