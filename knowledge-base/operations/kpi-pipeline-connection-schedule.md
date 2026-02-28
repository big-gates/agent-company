---
domain: operations
audience: [chief, lead, member]
keywords: [kpi,pipeline,connection,schedule]
last-updated: 2026-03-01
---
# KPI Pipeline Connection Schedule

## 목적

- KPI 정의, 이벤트 매핑, 집계 파이프라인, 대시보드 반영의 연결 절차를 표준화한다.
- WORK/REVIEW 승인 판단에 필요한 지표 품질 기준을 고정한다.

## 표준 KPI 세트

| KPI | 정의 | 수집 원천 | 계산 주기 |
|---|---|---|---|
| `approval_pass_rate` | `approval.validated` 이벤트 중 `allowed=true` 비율 | `metrics.ndjson` | 일간 |
| `cycle_lead_time` | 동일 `workId`의 PLAN 시작부터 COMPOUND 종료까지 소요 시간 | `events.ndjson` | 일간 |
| `auto_recovery_success_rate` | `stage.execution.blocked` 이후 `readjust` task가 REVIEW 이상으로 회복된 비율 | `metrics.ndjson`, `tasks.json` | 주간 |

## 연결 단계 템플릿

| 단계 | 목표 | Owner | Exit Criteria |
|---|---|---|---|
| S1 KPI 스키마 동결 | 필수 필드와 계산식 확정 | `data-analyst` | KPI 정의표 승인 |
| S2 이벤트-지표 매핑 | 이벤트 타입/필드 매핑 확정 | `data-analyst` | 매핑 규칙 문서화 |
| S3 집계 파이프라인 설계 | 수집-정제-집계 흐름 정의 | `implementation-engineer` | 실패 처리 규칙 포함 |
| S4 대시보드 계약 확정 | KPI + 완료 상태 동시 노출 기준 확정 | `delivery-lead` | UI/백엔드 계약 동기화 |
| S5 리뷰 패키지 제출 | WORK 완료 판단 증빙 제출 | `delivery-lead` | REVIEW 승인 가능 상태 |

## 의존성 맵

| 영역 | 의존 대상 | 실패 시 영향 | 대응 |
|---|---|---|---|
| 데이터 수집 | `metrics.ndjson` | KPI 집계 공백 | 필드 누락 점검 체크리스트 실행 |
| 완료 상태 판정 | `isCompletedTaskStatus`, `isCycleCompleted` | 완료 상태 오판 | 코드/문서 기준 동기화 |
| 대시보드 반영 | Dashboard payload contract | 표시 지연/오표시 | 계약 검증 테스트 수행 |

## 승인 게이트

1. `WORK -> REVIEW`: `delivery-lead` 승인
2. 고위험 항목: `strategy-chief` 교차 검토
3. `REVIEW -> COMPOUND`: `strategy-chief` 승인

## 리스크 관리

| Risk | 영향 | 완화 |
|---|---|---|
| KPI 이벤트 누락 | 지표 왜곡 | 필수 이벤트 존재 검증 |
| 로그 지연 기록 | 리드타임 오차 | UTC 정규화/지연 보정 룰 적용 |
| KPI-완료 상태 불일치 | Dashboard 신뢰도 저하 | 판정 기준 단일화 |
