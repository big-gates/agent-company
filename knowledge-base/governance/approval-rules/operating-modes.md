---
domain: governance
audience: [chief, lead]
keywords: [operating,modes]
last-updated: 2026-03-01
---
# Operating Modes

## 목적

- 동일 제품에서 `현재 방식(거버넌스 중심)`과 `실리콘밸리식(속도 중심)`을 함께 운영한다.
- 조직 레벨 권한(`orgLevel`)과 실행 역할(`roleName`)을 유지한 채, 모드별 의사결정 밀도를 조정한다.

## 모드 정의

### `governed` (현재 방식)

- 목표: 품질/재현성/감사 추적 최적화
- 적합 상황: 고위험 변경, 다수 이해관계자 승인 필요, 릴리즈 안정성 우선
- 운영 특징:
  - 전결 단계 엄격 적용
  - 문서/DoD/검증 로그 필수
  - 승인 누락 시 상태 전이 차단

### `silicon-valley` (속도 방식)

- 목표: 빠른 실험과 학습 속도 최적화
- 적합 상황: 문제-해법 탐색, 시장 가설 검증, 빠른 프로토타이핑
- 운영 특징:
  - 저위험 변경의 자율 실행 범위 확대
  - 작은 배치, 짧은 사이클, 빠른 롤백 우선
  - KPI를 산출물보다 학습량 중심으로 측정

## 공통 불변 규칙 (Mandatory)

- `orgLevel`과 `roleName`은 항상 분리한다.
- CEO 지시는 모드와 무관하게 `chief` 계층으로 먼저 라우팅한다.
- 보안/개인정보/데이터 손실 위험은 모드와 무관하게 `chief` 승인으로 강제한다.
- 런타임 로그에는 `requestId`, `operatingMode`, `approvalRuleVersion`을 남긴다.
- 사이클 종료(`CYCLE_END`)는 사용자 승인 없이 확정하지 않는다.

## 모드별 전결 기준 (권장)

| 전환 | governed | silicon-valley |
|---|---|---|
| `PLAN -> WORK` | `chief` | `lead` (저위험), 고위험은 `chief` |
| `WORK -> REVIEW` | `lead` | `lead` 또는 사전 위임된 `member` |
| `REVIEW -> ADDITIONAL_WORK` | `chief` | `lead` |
| `ADDITIONAL_WORK -> REVIEW` | `lead` | `lead` |
| `REVIEW -> COMPOUND` | `chief` | `lead` |
| `COMPOUND -> CYCLE_END` | `chief` + 사용자 | `chief` + 사용자 |

## 모드별 역할 스케일 정책 (권장)

| 항목 | governed | silicon-valley |
|---|---|---|
| `chief` | 고정(자동 스케일 금지) | 고정(자동 스케일 금지) |
| `lead` 활성화 | 보수적(복잡도/고위험 중심) | 공격적(처리량/SLA 중심) |
| `member` 증원 | 단계적 + 긴 cooldown | 빠른 증원 + 짧은 cooldown |
| `member` 축소 | drain 필수 + 긴 유휴 조건 | drain 필수 + 짧은 유휴 조건 |

## 모드 선택 가이드

- `governed`를 기본값으로 사용한다.
- 아래 조건 중 2개 이상이면 `silicon-valley` 전환을 고려한다.
  - 요구사항 불확실성이 높다.
  - 1~2주 내 검증 가능한 가설이 명확하다.
  - 실패 비용이 낮고 롤백 계획이 준비됐다.

## 전환 정책

- 모드 전환은 새 사이클 시작 시점에만 적용한다.
- 전환 권한: `chief` 또는 사용자
- 전환 시 필수 기록:
  - 전환 이유
  - 기대 KPI
  - 종료 조건(언제 원복하는지)

## KPI 권장 세트

### governed

- 승인 리드타임
- 결함 재오픈율
- DoD 충족률

### silicon-valley

- 아이디어→실험 착수 리드타임
- 주간 실험 수
- 실험 종료 후 의사결정 완료율(계속/중단/피벗)

## 연계 문서

- `knowledge-base/governance/approval-rules/approval-delegation.md`
- `knowledge-base/technical/roadmap.md`
- `knowledge-base/technical/silicon-valley-workstyle.md`
- `knowledge-base/governance/approval-rules/role-capacity-scaling.md`
