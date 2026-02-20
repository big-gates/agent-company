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

## 시스템 적용 규칙

- API `POST /api/runtime/approval/validate`는 위 매트릭스 기반으로 승인 가능 여부를 반환한다.
- API `GET /api/runtime/org-chart`는 현재 에이전트 조직도와 전결 규칙을 함께 반환한다.
- UI는 전결 검증 실패 시 단계 전환 실행을 차단해야 한다.

## 변경 관리

- 전결 매트릭스 변경 시 `project-guidelines/api-contract.md`를 함께 갱신한다.
- 조직 레벨 정의 변경 시 `project-guidelines/data-model.md`를 함께 갱신한다.
