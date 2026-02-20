# Approval Delegation

## 목적

- `chief|lead|member` 조직 레벨에 맞춘 전결 규정을 시스템에서 일관되게 적용한다.
- UI와 API가 동일한 전결 규칙을 기준으로 승인 가능 여부를 판정한다.

## 기본 원칙

- `orgLevel`과 `roleName`은 분리한다.
- 전결 권한 판정은 `orgLevel`을 1차 기준으로 사용한다.
- `roleName`은 실행 책임(전문 역할) 표현 용도로만 사용한다.

## 전결 매트릭스 (MVP)

| 전환 | 필요 orgLevel | 추가 조건 |
|---|---|---|
| `PLAN -> WORK` | `chief` | 없음 |
| `WORK -> REVIEW` | `lead` | 없음 |
| `REVIEW -> ADDITIONAL_WORK` | `chief` | 없음 |
| `ADDITIONAL_WORK -> REVIEW` | `lead` | 없음 |
| `REVIEW -> COMPOUND` | `chief` | 없음 |
| `COMPOUND -> CYCLE_END` | `chief` | 사용자 최종 승인 필요 |

## 이중 운영 모드 확장 원칙

- 현재 런타임 기본 모드는 `governed`이며 위 매트릭스를 그대로 사용한다.
- `silicon-valley` 모드에서는 저위험 전환의 승인권을 `lead`까지 위임할 수 있다.
- 단, 아래 영역은 모드와 무관하게 `chief` 승인으로 고정한다.
  - 보안, 개인정보, 인증/권한
  - 결제/정산
  - 데이터 손실 가능성이 있는 변경
- 모드별 상세 전결 표준은 `project-guidelines/operating-modes.md`를 기준으로 한다.

## 시스템 적용 규칙

- API `POST /api/runtime/approval/validate`는 위 매트릭스 기반으로 승인 가능 여부를 반환한다.
- API `GET /api/runtime/org-chart`는 현재 에이전트 조직도와 전결 규칙을 함께 반환한다.
- UI는 전결 검증 실패 시 단계 전환 실행을 차단해야 한다.

## 변경 관리

- 전결 매트릭스 변경 시 `project-guidelines/api-contract.md`를 함께 갱신한다.
- 조직 레벨 정의 변경 시 `project-guidelines/data-model.md`를 함께 갱신한다.
