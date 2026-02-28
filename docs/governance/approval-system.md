# 전결 매트릭스 (Approval System)

## Governed 모드 승인 흐름

```mermaid
flowchart TD
    PLAN[PLAN] -->|chief 승인| WORK[WORK]
    WORK -->|lead 또는 chief 승인| REVIEW[REVIEW]
    REVIEW -->|chief 승인| COMPOUND[COMPOUND]
    REVIEW -->|chief 승인| ADDWORK[ADDITIONAL_WORK]
    ADDWORK -->|lead 또는 chief 승인| REVIEW
    COMPOUND -->|chief + 사용자 승인| CYCLEEND[CYCLE_END]

    style PLAN fill:#bbf
    style WORK fill:#bfb
    style REVIEW fill:#ffb
    style COMPOUND fill:#fbb
    style CYCLEEND fill:#f9f
    style ADDWORK fill:#ddd
```

### Governed 전결 매트릭스

| 전환 | 필요 orgLevel | 비고 |
|---|---|---|
| `PLAN → WORK` | `chief` | chief가 WORK 착수를 승인 |
| `WORK → REVIEW` | `lead` 또는 `chief` | lead 승인; lead 부재 시 chief 대행 |
| `REVIEW → ADDITIONAL_WORK` | `chief` | 추가 작업 복귀는 chief 승인 필수 |
| `ADDITIONAL_WORK → REVIEW` | `lead` 또는 `chief` | lead 승인; lead 부재 시 chief 대행 |
| `REVIEW → COMPOUND` | `chief` | 최종 통합은 chief 승인 필수 |
| `COMPOUND → CYCLE_END` | `chief` (+ 사용자 승인) | 사이클 종료는 chief + CEO 확인 필수 |

## Silicon-Valley 모드 승인 흐름

```mermaid
flowchart TD
    PLAN[PLAN] -->|lead/chief 승인| WORK[WORK]
    WORK -->|lead/member 승인| REVIEW[REVIEW]
    REVIEW -->|lead/chief 승인| COMPOUND[COMPOUND]
    REVIEW -->|lead 승인| ADDWORK[ADDITIONAL_WORK]
    ADDWORK -->|lead/member 승인| REVIEW
    COMPOUND -->|chief + 사용자 승인| CYCLEEND[CYCLE_END]

    style PLAN fill:#bbf
    style WORK fill:#bfb
    style REVIEW fill:#ffb
    style COMPOUND fill:#fbb
    style CYCLEEND fill:#f9f
    style ADDWORK fill:#ddd
```

### Silicon-Valley 전결 매트릭스

| 전환 | 필요 orgLevel | 비고 |
|---|---|---|
| `PLAN → WORK` | `lead` 또는 `chief` | 저위험은 lead 자율, 고위험은 chief |
| `WORK → REVIEW` | `lead` 또는 `member` | lead 또는 위임된 member |
| `REVIEW → ADDITIONAL_WORK` | `lead` | lead가 추가 작업 복귀 결정 |
| `ADDITIONAL_WORK → REVIEW` | `lead` 또는 `member` | lead 또는 위임된 member |
| `REVIEW → COMPOUND` | `lead` 또는 `chief` | 고위험은 chief, 저위험은 lead 자율 |
| `COMPOUND → CYCLE_END` | `chief` (+ 사용자 승인) | 사이클 종료는 chief + CEO 확인 필수 |

## 위험 수준별 규칙

| 위험 수준 | 설명 | 모드 불문 규칙 |
|---|---|---|
| `low` | 일반 변경 | 모드에 따른 기본 규칙 적용 |
| `high` | 보안, 데이터, 빌링 관련 | 모드와 무관하게 **chief 이상** 승인 강제 |
| `unknown` | 미분류 | 보수적으로 처리 |

## 자동 승인 모드

`directive_auto_approve: true` 설정 시:

- Directive 생성과 동시에 모든 전결 승인 이벤트를 사전 생성
- 수동 승인 없이 사이클이 자동으로 진행
- 개발/테스트 환경에서 주로 사용

## 승인 검증 API

```
POST /api/runtime/approval/validate
```

요청 시 `transitionKey + operatingMode + riskLevel` 조합으로 승인 가능 여부를 계산합니다.

## CEO 최종 승인 API

```
POST /api/runtime/approval/user
```

- `COMPOUND → CYCLE_END` 전환에만 사용
- 헤더: `x-agent-company-user-id`, `x-agent-company-user-role=ceo`
- `AGENT_COMPANY_USER_APPROVAL_TOKEN` 설정 시 토큰 검증 추가

## 이벤트 로깅

모든 승인 이벤트는 다음 정보를 포함하여 기록됩니다:
- `operatingMode` — 적용된 운영 모드
- `riskLevel` — 평가된 위험 수준
- `approvalRuleVersion` — 적용된 규칙 버전
- `policyHash` — 정책 해시 (감사 추적용)
