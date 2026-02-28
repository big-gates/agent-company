---
domain: agents
audience: [chief, lead, member]
keywords: [goal,lifecycle]
last-updated: 2026-03-01
---
# Goal Lifecycle

공동 목표를 생성하고 종료하는 상태 전이 규칙이다.

## 상태

- `submitted`: CEO 지시가 등록됨
- `routed`: 지시가 담당 chief에게 라우팅됨
- `briefing`: chief가 실행 범위를 분해 중
- `draft`: 목표 초안
- `planned`: 계획 승인 완료
- `in-progress`: 실행 중
- `reviewing`: 리뷰 중
- `completed`: 완료
- `blocked`: 차단
- `archived`: 보관

## 전이 규칙

1. `submitted -> routed`: `chief` 라우팅 대상 확정 필요
2. `routed -> briefing`: 도메인 `chief`가 지시 접수 필요
3. `briefing -> draft`: `scope/non-scope/DoD` 포함 계획 초안 필요
4. `draft -> planned`: 전략 책임자 승인 필요
5. `planned -> in-progress`: 담당 구현 에이전트 할당 필요
6. `in-progress -> reviewing`: 검증 로그 첨부 필요
7. `reviewing -> completed`: 리뷰 승인 필요
8. 모든 상태에서 `blocked`로 전환 가능하며 원인 기록 필수

## Stage Router 매핑 (Mandatory)

Goal Lifecycle 상태는 아래 Stage Router로 해석한다.

| Goal Lifecycle | Stage Router |
|---|---|
| `submitted`, `routed`, `briefing`, `draft`, `planned` | `PLAN` |
| `in-progress` | `WORK` |
| `reviewing` | `REVIEW` |
| `completed`, `archived` | `COMPOUND` |
| `blocked` | 현재 단계 유지 + `BLOCKED` 플래그 |

`submitted/routed/briefing`은 `PLAN` 단계 내부의 `Directive Intake` 하위 상태로 취급한다.

## 모드/리스크 기록 규칙

- 목표 문서에는 `operatingMode`와 `riskLevel`을 반드시 기록한다.
- `operatingMode=silicon-valley`라도 `riskLevel=high`면 `chief` 승인 규칙을 따른다.
- 목표 문서에는 상위 `directiveId`를 반드시 기록한다.

## 목표 문서 최소 항목

- 목표 ID
- 성공 지표(KPI)
- 상위 지시 ID(`directiveId`)
- 담당 에이전트
- 완료 기준(DoD)
- 리스크/차단 조건
- 운영 모드(`operatingMode`)
- 리스크 레벨(`riskLevel`)
