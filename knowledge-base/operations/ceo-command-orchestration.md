---
domain: operations
audience: [chief, lead, member]
keywords: [ceo,command,orchestration]
last-updated: 2026-03-01
---
# CEO Command Orchestration

## 목적

- 사용자(CEO)가 대시보드에서 목표/지시를 입력하면, 시스템이 이를 `chief -> lead -> member` 실행 체계로 안전하게 라우팅한다.
- CEO는 전략/우선순위 의사결정을 담당하고, 세부 작업 할당은 조직 계층이 담당하도록 책임 경계를 고정한다.

## 액터 모델

- `ceo-user`:
  - 사람 사용자.
  - 대시보드에서 `directive`를 제출/승인/중단한다.
  - `lead`/`member`에게 직접 실행 명령을 내리지 않는다.
- `chief-agent`:
  - `directive`를 도메인별 `chief-brief`로 분해한다.
  - 팀별 우선순위와 승인 게이트를 확정한다.
- `lead-agent` (조건부):
  - `chief-brief`를 `work-order`로 변환한다.
  - 팀 작업 배분과 일정/리스크를 관리한다.
  - 저위험 단일 작업에서는 비활성화될 수 있다.
- `member-agent`:
  - 배정된 작업을 구현/검증하고 증빙을 남긴다.

## 지휘 체계 (Mandatory)

1. CEO는 Dashboard의 Directive Composer에서 `directive`를 생성한다.
2. Orchestrator는 지시문을 관련 `chief`에게만 라우팅한다.
3. 각 `chief`는 범위/DoD/리스크를 포함한 `chief-brief`를 생성한다.
4. `lead`는 `chief-brief`를 `work-order`와 팀 작업으로 배분한다.
5. `member`는 작업 실행 후 `lead`에 보고한다.
6. `lead`는 팀 결과를 집계해 `chief`에 보고한다.
7. `chief`는 CEO 대시보드에 진행상태/승인 필요 항목을 상향 보고한다.

## 우회 금지 규칙 (Mandatory)

- CEO `directive`가 생성되기 전에는 신규 `work-id`를 실행 시작하면 안 된다.
- CEO가 `lead`/`member`를 대상으로 직접 `command`를 호출하면 서버는 거부해야 한다.
- `chief` 승인 없이 `directive -> work-order` 직접 변환을 금지한다.
- 고위험(`riskLevel=high`) 항목은 기존 고위험 승인 규칙(`chief` 이상 + 필요 시 사용자 승인)을 유지한다.

## 조직 탄력 운영 규칙 (Mandatory)

- `chief`는 고정 계층으로 유지한다(자동 스케일링 금지).
- `lead`는 조건부 활성화/비활성화한다.
- `member`는 워커 풀 기반 자동 증감 대상이다.
- 고위험 작업이 존재하면 `lead` 비활성화를 금지한다.

세부 기준은 `knowledge-base/governance/approval-rules/role-capacity-scaling.md`를 따른다.

## 데이터 계약

- `directive` 최소 필드:
  - `directiveId`, `workdir`, `issuedBy(ceo-user)`, `instruction`, `priority`, `operatingMode`, `riskLevel`, `status`
- `chief-brief` 최소 필드:
  - `briefId`, `directiveId`, `chiefAgentId`, `scope`, `nonScope`, `dod`, `requiredApprover`, `status`
- `work-order` 최소 필드:
  - `workOrderId`, `briefId`, `ownerAgentId(lead|chief)`, `assigneeTeam`, `tasks`, `dueBy`, `status`

## 상태 흐름

- `directive`: `submitted -> routed -> briefing -> delegated -> in-progress -> reviewing -> completed | blocked | canceled`
- `chief-brief`: `draft -> approved -> delegated -> closed`
- `work-order`: `queued -> assigned -> in-progress -> reviewing -> done | blocked`

## 감사/관측 필수 항목

- 모든 이벤트에 `directiveId`, `workId`, `requestId`, `actorType`, `actorId`, `operatingMode`, `riskLevel`를 기록한다.
- 최소 이벤트 타입:
  - `directive.submitted`
  - `directive.routed`
  - `chief.brief.created`
  - `chief.brief.approved`
  - `work-order.assigned`
  - `work-order.completed`
  - `directive.closed`

## API 연계 원칙

- CEO 입력은 `POST /api/runtime/directives`를 유일한 공개 진입점으로 사용한다.
- 기존 `POST /api/runtime/command`는 내부 실행 경로(Chief/Lead 오케스트레이션 이후)로 제한한다.
- 실행 정책(Provider별 권한 인자/CLI timeout/auto-approve)은 `GET|POST /api/runtime/settings`로 관리한다.
- `directiveAutoApprove=false`일 때는 Approval Inbox에서 `POST /api/runtime/approval/validate`와 필요 시 `POST /api/runtime/approval/user`를 호출해 전환을 진행한다.
- 대시보드는 `directive` 중심으로 상태를 보여주고, 에이전트 직접 명령 UI는 숨김 또는 관리자 모드로 분리한다.

## 연계 문서

- `knowledge-base/technical/architecture.md`
- `knowledge-base/technical/data-model.md`
- `knowledge-base/technical/api-contract.md`
- `knowledge-base/governance/approval-rules/approval-delegation.md`
- `knowledge-base/technical/frontend-ux.md`
- `knowledge-base/governance/approval-rules/role-capacity-scaling.md`
