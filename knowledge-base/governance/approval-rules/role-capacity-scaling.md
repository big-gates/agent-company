---
domain: governance
audience: [chief, lead]
keywords: [role,capacity,scaling]
last-updated: 2026-03-01
---
# Role Capacity Scaling

## 목적

- CEO 지시량 변화에 따라 조직 실행 용량을 자동으로 조정한다.
- `chief` 의사결정 일관성을 유지하면서 `lead/member` 실행 계층을 탄력적으로 운영한다.

## 기본 원칙 (Mandatory)

- `chief`는 자동 스케일 대상이 아니다(고정).
- `lead`는 조건부 활성화/비활성화 대상이다.
- `member`는 워커 풀 기반 자동 스케일업/스케일다운 대상이다.
- `riskLevel=high` 작업이 하나라도 존재하면 `lead`를 필수 활성화한다.

## 역할 활성화 정책

### Chief

- 각 도메인 최소 1명 상시 활성화.
- 장애/부재 시 자동 대체는 허용하지 않고 `chief-integration` 또는 사용자 승인으로 교체한다.

### Lead (조건부)

아래 중 하나라도 충족하면 `lead`를 활성화한다.

- 동일 chief 그룹 `in-progress work-order >= 2`
- 교차 팀 의존(`cross-team dependency`)이 존재
- `riskLevel=high` 작업 존재
- 24시간 내 마감 작업이 2건 이상

아래를 모두 충족하면 `lead` 비활성화를 허용한다.

- `in-progress work-order <= 1`
- 고위험 작업 없음
- 최근 30분 신규 할당 없음

### Member (자동)

- 기본: chief 그룹당 최소 1명 유지.
- 목표 인원 계산:
  - `desiredMembers = clamp(minMembers, maxMembers, ceil(weightedBacklog / targetThroughputPerMember))`
- `weightedBacklog` 계산 기본값:
  - `low=1`, `high=3`
  - 예: `weightedBacklog = lowCount * 1 + highCount * 3`

## 스케일업 규칙

- 아래 중 하나를 충족하면 스케일업 평가를 수행한다.
  - `queueDepth >= 3` 상태가 10분 이상 지속
  - SLA 위반 위험(`oldestTaskWaitingMinutes > 30`)
  - blocked 비율이 20% 초과
- 평가 주기 기본값: 60초
- 스케일업은 최대 1주기당 1인 증원(급격한 진동 방지)

## 스케일다운 규칙

- 아래를 모두 충족하면 스케일다운 후보로 표기한다.
  - `queueDepth = 0`
  - `in-progress work-order = 0`
  - 후보 에이전트 최근 20분 유휴
- 스케일다운은 `drain -> stop` 2단계로 진행한다.
  - `drain`: 신규 작업 할당 금지, 진행 작업만 종료
  - `stop`: drain 완료 후 비활성 전환
- `riskLevel=high` 작업 진행 중에는 member 강제 축소를 금지한다.

## 승인/권한 규칙

- `member scale-up/down`:
  - `governed`: `lead` 제안 + `chief` 승인
  - `silicon-valley`: 저위험은 `lead` 단독, 고위험은 `chief` 승인
- `lead activate/deactivate`:
  - 항상 `chief` 승인 필요
- `chief` 교체/비활성:
  - 자동화 금지, 사용자 또는 `chief-integration` 승인 필수

## 데이터/이벤트 계약

- `capacityPolicy` 최소 필드:
  - `workdir`, `minMembers`, `maxMembers`, `targetThroughputPerMember`, `evaluationIntervalSec`, `cooldownSec`
- `scalingDecision` 최소 필드:
  - `decisionId`, `chiefGroupId`, `roleType`, `action(up|down|activate|deactivate)`, `reason`, `requestedBy`, `approvedBy`, `appliedAt`
- 필수 이벤트 타입:
  - `scaling.evaluated`
  - `scaling.up`
  - `scaling.down`
  - `lead.activated`
  - `lead.deactivated`
  - `member.drained`

## 모드별 튜닝 기본값

| 항목 | governed | silicon-valley |
|---|---|---|
| 평가 주기 | 60초 | 30초 |
| 스케일업 조건 queueDepth | 3 | 2 |
| 스케일다운 유휴 시간 | 20분 | 10분 |
| cooldown | 10분 | 5분 |

## KPI

- queue 대기 시간 p95
- directive 당 첫 착수 리드타임
- 스케일 이벤트 후 SLA 회복 시간
- 불필요 스케일링 비율(thrashing rate)

## 연계 문서

- `knowledge-base/technical/architecture.md`
- `knowledge-base/technical/data-model.md`
- `knowledge-base/technical/api-contract.md`
- `knowledge-base/governance/approval-rules/approval-delegation.md`
- `knowledge-base/governance/organization/chief-lead-member-raci.md`
