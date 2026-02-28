---
domain: operations
audience: [chief, lead, member]
keywords: [f2,f3,rehearsal,restart,plan]
last-updated: 2026-03-01
---
# F2/F3 Rehearsal Restart Plan

## 목적

- F2(`stage-cli-failure`)와 F3(`approval blocked`) 장애 케이스를 표준 시나리오로 리허설해 복구 신뢰도를 점검한다.

## 표준 케이스

| Case ID | 유형 | 시나리오 | 기대 시스템 동작 |
|---|---|---|---|
| `F2-C1` | stage-cli-failure | WORK 중 CLI 실패 주입 | `stage.execution.blocked` + `readjust` 생성 |
| `F2-C2` | stage-cli-failure 반복 | 동일 workId 연속 실패 | 에스컬레이션 트리거 + 수동 개입 포인트 기록 |
| `F3-C1` | approval blocked | 승인 미충족 전환 시도 | 전환 차단 유지 |
| `F3-C2` | user approval pending | CYCLE_END 사용자 미승인 유지 | 승인 요청 상태 유지, 자동 종료 금지 |

## 입력 세트 템플릿

| Case ID | 입력 조건 | 파라미터 |
|---|---|---|
| `F2-C1` | WORK task 1건 | `blockedType=stage-cli-failure` |
| `F2-C2` | 동일 workId 재시도 2건 | `stage.execution.blocked` 횟수 추적 |
| `F3-C1` | chief 승인 미부여 | `approverLevel=chief` 미충족 |
| `F3-C2` | 사용자 승인 누락 | `requiresUserApproval=true` |

## 판정 기준

| Case ID | PASS | FAIL |
|---|---|---|
| `F2-C1` | blocked + readjust 모두 기록 | blocked만 있고 readjust 누락 |
| `F2-C2` | 에스컬레이션/수동 개입 로그 기록 | 반복 실패인데 트리거 누락 |
| `F3-C1` | 승인 차단 유지 | 승인 없이 단계 전환 |
| `F3-C2` | 사용자 승인 전 CYCLE_END 미진입 | 사용자 승인 없이 CYCLE_END 진입 |

## 실행 체크리스트

1. 대상 workId/승인 상태/로그 경로 확정
2. 케이스별 입력값/이벤트 시각 기록
3. PASS/FAIL 및 개선 포인트 기록
4. 결과를 `verification-log.md`에 반영
