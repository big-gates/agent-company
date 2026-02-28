---
domain: governance
audience: [chief, lead]
keywords: [approval,delegation]
last-updated: 2026-03-01
---
# Approval Delegation

## 목적

- `chief|lead|member` 조직 레벨에 맞춘 전결 규정을 시스템에서 일관되게 적용한다.
- UI와 API가 동일한 전결 규칙을 기준으로 승인 가능 여부를 판정한다.

## 기본 원칙

- `orgLevel`과 `roleName`은 분리한다.
- 전결 권한 판정은 `orgLevel`을 1차 기준으로 사용한다.
- `roleName`은 실행 책임(전문 역할) 표현 용도로만 사용한다.
- 사용자(CEO)는 `directive` 제출/최종 승인 주체이며, `lead|member` 직접 실행 지시는 허용하지 않는다.
- 모든 신규 `work-id`는 `directive`와 연결되지 않으면 실행 시작할 수 없다.

## Directive Intake 전결 (Mandatory)

| 전환 | 승인권자 | 추가 조건 |
|---|---|---|
| `DIRECTIVE -> ROUTED` | `chief` | 라우팅 대상 chief 1명 이상 지정 |
| `ROUTED -> BRIEFING` | `chief` | `scope/non-scope/DoD` 포함된 chief brief 필수 |
| `BRIEFING -> PLAN` | `chief` | work-id/리스크 레벨/담당 lead(또는 lead 비활성 사유) 명시 |

## Capacity Scaling 전결 (Mandatory)

| 액션 | 승인권자 | 추가 조건 |
|---|---|---|
| `LEAD_ACTIVATE` | `chief` | 조건 충족 증빙(queue/risk/dependency) 필요 |
| `LEAD_DEACTIVATE` | `chief` | 고위험 작업 0건 + 30분 유휴 |
| `MEMBER_SCALE_UP` | `chief`(governed), `lead`(silicon-valley 저위험) | cooldown 준수 |
| `MEMBER_SCALE_DOWN` | `chief`(governed), `lead`(silicon-valley 저위험) | drain 완료 + 고위험 작업 없음 |
| `CHIEF_DISABLE` | 사용자 또는 `chief-integration` | 자동화 금지 |

## 전결 매트릭스 (MVP)

| 전환 | 필요 orgLevel | 추가 조건 |
|---|---|---|
| `PLAN -> WORK` | `chief` | `lead` 비활성 시 `chief` 실행 대행 사유 기록 |
| `WORK -> REVIEW` | `lead` 또는 `chief` | `chief`는 `lead` 비활성 + 저위험일 때만 허용 |
| `REVIEW -> ADDITIONAL_WORK` | `chief` | 없음 |
| `ADDITIONAL_WORK -> REVIEW` | `lead` 또는 `chief` | `chief`는 `lead` 비활성 + 저위험일 때만 허용 |
| `REVIEW -> COMPOUND` | `chief` | 없음 |
| `COMPOUND -> CYCLE_END` | `chief` | CEO(사용자) 최종 승인 필요 |

## 이중 운영 모드 확장 원칙

- 현재 런타임 기본 모드는 `governed`이며 위 매트릭스를 그대로 사용한다.
- `silicon-valley` 모드에서는 저위험 전환의 승인권을 `lead`까지 위임할 수 있다.
- 단, 아래 영역은 모드와 무관하게 `chief` 승인으로 고정한다.
  - 보안, 개인정보, 인증/권한
  - 결제/정산
  - 데이터 손실 가능성이 있는 변경
- 모드별 상세 전결 표준은 `knowledge-base/governance/approval-rules/operating-modes.md`를 기준으로 한다.

## 시스템 적용 규칙

- API `POST /api/runtime/directives`는 CEO 지시 등록 전용 진입점이다.
- API는 `DIRECTIVE` 전결 통과 전 `PLAN` 생성을 거부해야 한다.
- API `POST /api/runtime/approval/validate`는 위 매트릭스 기반으로 승인 가능 여부를 반환한다.
- API `GET /api/runtime/org-chart`는 현재 에이전트 조직도와 전결 규칙을 함께 반환한다.
- UI는 전결 검증 실패 시 단계 전환 실행을 차단해야 한다.

## 변경 관리

- 전결 매트릭스 변경 시 `knowledge-base/technical/api-contract.md`를 함께 갱신한다.
- 조직 레벨 정의 변경 시 `knowledge-base/technical/data-model.md`를 함께 갱신한다.
- CEO 지시 라우팅 변경 시 `knowledge-base/operations/ceo-command-orchestration.md`를 함께 갱신한다.
- 역할 탄력 전결 변경 시 `knowledge-base/governance/approval-rules/role-capacity-scaling.md`를 함께 갱신한다.
