---
domain: technical
audience: [chief, lead]
keywords: [mode,experiment,kpi,schema]
last-updated: 2026-03-01
---
# Mode Experiment KPI Schema

## 목적

- `governed`와 `silicon-valley` 모드 성과 차이를 데이터로 검증한다.
- 결과를 재현 가능한 지표와 동일 계산식으로 비교한다.

## 이벤트 수집 원천

- 실행 이벤트: `WORK_DIR/.agentCompany/logs/events.ndjson`
- 의사결정 이벤트: `WORK_DIR/.agentCompany/logs/metrics.ndjson`

`metrics.ndjson`는 최소 아래 이벤트를 사용한다.

### `mode.changed`

```json
{
  "eventType": "mode.changed",
  "timestamp": "2026-02-21T03:20:00Z",
  "workdir": "/path/to/workdir",
  "operatingMode": "silicon-valley"
}
```

### `approval.validated`

```json
{
  "eventType": "approval.validated",
  "timestamp": "2026-02-21T03:21:00Z",
  "workdir": "/path/to/workdir",
  "workId": "landing-auth-r3",
  "operatingMode": "governed",
  "riskLevel": "high",
  "transitionKey": "PLAN->WORK",
  "fromStage": "PLAN",
  "toStage": "WORK",
  "requiredOrgLevels": ["chief"],
  "requiresUserApproval": false,
  "allowed": true,
  "approver": {
    "agentId": "agent-uuid",
    "displayName": "Strategy Chief",
    "orgLevel": "chief",
    "roleName": "strategy-chief"
  },
  "reason": "전결 통과"
}
```

## KPI 정의

### 1) Approval Pass Rate

- 정의: `allowed=true` / 전체 `approval.validated`
- 차원: `operatingMode`, `riskLevel`, `transitionKey`

### 2) High-Risk Chief Coverage

- 정의: `riskLevel=high` 이면서 `approver.orgLevel=chief` 비율
- 목적: 고위험 승인 우회 여부 검증

### 3) User-Approval Required Ratio

- 정의: `requiresUserApproval=true` 비율
- 목적: 모드별 최종 승인 부담 비교

### 4) Cycle Lead Time (권장)

- 정의: 동일 `workId`에서 `PLAN` 최초 시각부터 `COMPOUND` 종료 시각까지
- 원천: `events.ndjson`의 stage 이벤트 + `workId`

### 5) Rework Rate (권장)

- 정의: `REVIEW -> ADDITIONAL_WORK` 전환 비율
- 원천: `approval.validated`의 `transitionKey`

## 저장 스키마 (Warehouse 권장)

- `fact_approval_validations`
  - `timestamp`, `workdir`, `work_id`, `operating_mode`, `risk_level`
  - `transition_key`, `allowed`, `requires_user_approval`
  - `approver_org_level`, `approver_role_name`
- `fact_mode_changes`
  - `timestamp`, `workdir`, `operating_mode`
- `fact_stage_events`
  - `timestamp`, `workdir`, `work_id`, `stage`, `agent`, `level`

## 품질 게이트

- `workId` 누락률 5% 초과 시 보고서 신뢰도 경고를 표시한다.
- `riskLevel=unknown` 비율 10% 초과 시 모드 비교 결론을 보류한다.
- 동일 `workId` 중복 타임스탬프 충돌은 최신 이벤트 1건만 채택한다.

## 최소 샘플 기준

- 모드별 승인 이벤트 50건 이상
- 모드별 high-risk 이벤트 20건 이상
- 관측 기간 6주 이상

## 보관량 권장치

- `metrics.ndjson` 보관량은 기본 20000건을 사용한다.
- 최소 5000건 미만으로 낮추지 않는다.
- 운영 규모별 산정식:
  - `권장 보관량 = 최근 7일 일평균 approval.validated 건수 * 42일 * 1.2`
