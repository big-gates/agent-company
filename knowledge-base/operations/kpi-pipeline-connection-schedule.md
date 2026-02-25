# KPI Pipeline Connection Schedule (WS-1)

## Source
- workId: `work-fc82e7ed-1-20260224-231745287`
- source: `.agentCompany/work/work-fc82e7ed-1-20260224-231745287/work/a070da46-086c-4259-9274-f7671d48efdd/kpi-pipeline-connection-schedule.md`

## Owner
- Owner: `data-analyst`
- Delegated by: `delivery-lead`
- Reviewer: `delivery-lead`

## 목표

- 현재 "KPI 기준 정의 상태"에서 "측정 파이프라인 연결 일정 확정 상태"로 전환한다.
- `2026-02-28` WORK 리뷰 시점까지 실행 가능한 마일스톤/의존성/승인 게이트를 확정한다.

## 확정 KPI 세트

| KPI | 정의 | 수집 원천 | 계산 주기 |
|---|---|---|---|
| `approval_pass_rate` | `approval.validated` 이벤트 중 `allowed=true` 비율 | `.agentCompany/logs/metrics.ndjson` | 일간 |
| `cycle_lead_time` | 동일 `workId`의 `PLAN` 시작부터 `COMPOUND` 종료까지 소요 시간 | `.agentCompany/logs/events.ndjson` | 일간 |
| `auto_recovery_success_rate` | `stage.execution.blocked` 이후 `readjust` 태스크가 REVIEW 이상으로 회복된 비율 | `.agentCompany/logs/metrics.ndjson`, `.agentCompany/tasks/tasks.json` | 주간 |

## 연결 마일스톤 (확정)

| Date | Milestone | Owner | Dependency | Exit Criteria |
|---|---|---|---|---|
| `2026-02-25` | KPI 스키마 동결 | `data-analyst` | PLAN 산출물 승인 | KPI 정의/필드/집계주기 표 확정 |
| `2026-02-26` | 이벤트-지표 매핑 확정 | `data-analyst` | `events.ndjson`, `metrics.ndjson` 필드 가용성 확인 | 이벤트 타입별 파싱 규칙 확정 |
| `2026-02-27` | 집계 파이프라인 연결 설계 확정 | `implementation-engineer` | 로그 경로/보관량 정책 | 수집->정제->집계 단계와 실패 처리 규칙 확정 |
| `2026-02-27` | 대시보드 반영 계약 확정 | `data-analyst` | 완료 상태 판정 함수(`isCompletedTaskStatus`, `isCycleCompleted`) | KPI/완료 상태 동시 노출 계약 문서화 |
| `2026-02-28` | Lead 리뷰 + Chief 승인 요청 패키지 제출 | `delivery-lead` | WS-1~WS-3 산출물 통합 | WORK 완료 판단 가능한 증빙 세트 제출 |

## 의존성 맵

| 영역 | 의존 대상 | 실패 시 영향 | 대응 |
|---|---|---|---|
| 데이터 수집 | `.agentCompany/logs/metrics.ndjson` | KPI 집계 공백 | 로그 보관량/필드 누락 점검 체크리스트 적용 |
| 상태 판정 | `web/src/features/runtime-control/model/runtime-stage.ts` | 완료 상태 오판 | `isCompletedTaskStatus` 기준을 문서와 동기화 |
| 대시보드 반영 | `web/src/app/routes/dashboard.tsx` | CEO 화면 지연/오표시 | `isCycleCompleted` 기준 검증 후 payload 반영 |

## 승인 게이트

1. `WORK -> REVIEW`: `delivery-lead` 승인
2. WS-3 교차 검토: `strategy-chief` 필수
3. `REVIEW -> COMPOUND`: `strategy-chief` 승인

## 리스크와 완화

| Risk | Impact | Mitigation | Owner |
|---|---|---|---|
| KPI 이벤트 누락 | 지표 왜곡 | 집계 전 필수 이벤트 존재 검증(`approval.validated`, `stage.execution.blocked`) | `data-analyst` |
| 로그 지연 기록 | 리드타임 오차 | 타임스탬프 기준 UTC 정규화, 지연 이벤트 보정 룰 적용 | `implementation-engineer` |
| 완료 상태와 KPI 불일치 | Dashboard 신뢰도 저하 | 완료 판정 함수 기준을 산출물/대시보드 payload에 동일 반영 | `delivery-lead` |
