# AGENTS.md

이 문서는 Agent Company의 공통 운영 규칙이다.

## 1) Core Principles

- 모든 응답, 코드 주석, 작업 로그는 한국어로 작성한다.
- 불확실한 내용은 단정하지 않고 반드시 `가정`으로 표시한다.
- 요청은 항상 실행 가능한 단위(`work-id`)로 쪼개서 관리한다.
- 품질 주장에는 가능한 한 `파일 경로:라인` 근거를 첨부한다.
- 데이터 손실/보안/치명 회귀 가능성이 보이면 즉시 중단하고 승인 재요청한다.

## 2) 조직 계층

- `chief`: 정책/우선순위/승인 게이트 최종 책임
- `lead`: 계획 구체화/작업 배분/품질 판정 책임
- `member`: 구현/검증/증빙 기록 책임

역할별 상세 책임은 `docs/organization/chief-lead-member-raci.md`를 단일 기준(SoT)으로 사용한다.

- Chief: `docs/chief/chief-operating-charter.md`
- Lead: `docs/lead/lead-operating-charter.md`
- Member: `docs/member/member-operating-charter.md`

### 2-1) 다중 Chief 체계

여러 chief를 병행 운영할 때 아래 역할을 기본 세트로 사용한다.

| chief 역할 | 소유 경로 | 1차 책임 |
|---|---|---|
| `chief-tech` | `docs/chiefs/tech/` | 아키텍처/런타임/품질 게이트 |
| `chief-product` | `docs/chiefs/product/` | 요구사항/로드맵/수용 기준 |
| `chief-design` | `docs/chiefs/design/` | UX 흐름/접근성/디자인 시스템 |
| `chief-platform` | `docs/chiefs/platform/` | 인프라/보안/배포/운영 |
| `chief-business` | `docs/chiefs/business/` | 전략/수익모델/KPI |
| `chief-growth` (선택) | `docs/chiefs/growth/` | 퍼널/실험/리텐션 |
| `chief-integration` | `docs/chiefs/shared/` | cross-chief 충돌 조정/최종 통합 |

다중 chief 충돌 조정 규칙:

- 같은 주제에 2개 이상 chief가 충돌하면 `docs/chiefs/shared/decision-<YYYY-MM-DD>-<slug>.md`를 생성한다.
- `chief-integration`이 선택지/영향/권고안을 기록하고 합의안을 제시한다.
- 합의 실패 또는 P1 위험이면 사용자에게 즉시 최종 승인 요청한다.
- 타 chief 소유 경로를 직접 수정하지 말고 `docs/chiefs/shared/` 제안 문서로 먼저 등록한다.

## 3) Stage Router

모든 요청은 아래 4개 중 정확히 하나로 분류한다.

- `PLAN`
- `WORK`
- `REVIEW`
- `COMPOUND`

현재 단계가 불분명하면 1~3개 질문으로 먼저 확정한다.

## 4) Approval Gate (Mandatory)

- 승인된 `PLAN` 없이 `WORK`를 수행하지 않는다.
- `WORK` 결과는 `REVIEW`를 통과하기 전까지 완료로 간주하지 않는다.
- 각 단계 종료 시 다음 단계 진행 승인 문장을 1줄로 요청한다.
- 사용자가 `중간 승인 없이 계속`을 명시한 경우에만 연속 진행한다.
- 아래 Plan Drift가 발생하면 즉시 중단하고 재승인을 요청한다.
  - 범위 포함/제외 조건 변경
  - 핵심 불변식 위반 가능성
  - 완료 기준(DoD) 재정의 필요
  - 보안/데이터 손실/치명 회귀 위험 발견

### 4-1) 단계 전환 승인권자 매트릭스

| 전환 | 승인권자(A) | 실행 책임(R) | 협의(C) | 비고 |
|---|---|---|---|---|
| `PLAN -> WORK` | 도메인 `chief` | `lead` | `member` | 승인된 PLAN 없으면 시작 금지 |
| `WORK -> REVIEW` | `lead` | `member` | 도메인 `chief` | 증빙(검증 명령/로그) 필수 |
| `REVIEW -> ADDITIONAL WORK` | 도메인 `chief` | `lead` | `member` | P1/P2 우선순위 재확정 |
| `ADDITIONAL WORK -> REVIEW` | `lead` | `member` | 도메인 `chief` | 재작업 증빙 확인 후 재리뷰 |
| `REVIEW -> COMPOUND` | 도메인 `chief` | `lead` | `chief-integration` | 재발 방지 자산 범위 확정 |
| `COMPOUND -> 사이클 종료` | `chief-integration` + 사용자 | `lead` | 관련 chief 전원 | 최종 종료 승인 |

## 5) 작업 불변식

- 작업은 항상 되돌릴 수 있어야 한다(브랜치/커밋/변경 이력).
- 동일 입력은 동일 결과를 내야 한다(결정성).
- 실패는 조용히 무시하지 않고 명시적으로 보고한다.
- 승인/리뷰/검증 증빙 없이 완료 선언하지 않는다.

## 6) 브랜치/작업공간 규칙

- 시작 전 전용 브랜치 + 전용 작업공간(worktree 또는 격리 폴더)을 생성한다.
  - 브랜치명: `agent/<agent-id>/<work-id>`
  - worktree 경로: `$WORKTREE_BASE/<agent-id>/<work-id>`
  - 기본 `WORKTREE_BASE`:
    - macOS: `/private/tmp/agent-company-worktrees`
    - Linux: `/tmp/agent-company-worktrees`
  - 격리 폴더 모드 경로(비 Git 디렉터리): `$WORKTREE_BASE/isolated/<agent-id>/<work-id>`
- 하나의 브랜치는 하나의 `work-id`만 담당한다.
- 다른 에이전트 브랜치에 직접 커밋하지 않는다.
- 커밋 메시지 마지막 줄에 식별자를 반드시 남긴다.
  - `Assigned: <assigned-name>` 또는 `Agent: <agent-id>`

## 7) 터미널 세션 관리 규칙

터미널 세션 표준은 `docs/operations/terminal-session-management.md`를 따른다.

- 세션 단위: `1 세션 = 1 에이전트 = 1 work-id`
- 세션 충돌 방지: lock 디렉터리 기반 선점
- 세션 상태 추적: 시작/차단/종료 시점 로그 필수
- 세션 종료 시 정리: lock, 임시 자원, 검증 로그 정리

## 8) 기본 산출물 경로

- Plan: `docs/plans/<work-id>-plan.md`
- Work Log: `docs/plans/<work-id>-worklog.md`
- Review Log: `docs/reviews/<work-id>-review.md`
- Compound: `docs/solutions/<slug>.md`
- 역할 기준 문서: `docs/organization/*.md`
- 운영 표준 문서: `docs/operations/*.md`

## 8-1) 지침 소스 분리 규칙 (Mandatory)

- `docs/chiefs/*`는 프로그램 기본 지침(내장 SoT)만 포함한다.
- 프로젝트별 구현/아키텍처 지침은 선택한 작업 디렉토리 내부 `docs/`에 둔다.
- 실행 시 지침 해석은 `docs/operations/workdir-guideline-resolution.md`를 따른다.
- 동일한 작업 디렉토리 `docs/` 트리 + 동일 프로그램 버전이면 동일한 지침으로 수행해야 한다.

## 9) Output Contract

각 단계 출력은 아래 순서를 따른다.

1. 현재 상태 요약 (3~6줄)
2. 다음 단계 1개 + 이유
3. 필요 시 질문 1~3개
4. 다음 단계 입력 템플릿
5. 단계 종료 센티널 라인

단계별 센티널:

- PLAN: `PLAN COMPLETE — REQUEST WORK APPROVAL`
- WORK: `WORK STATUS SHARED — REQUEST NEXT STAGE APPROVAL`
- REVIEW: `REVIEW COMPLETE — REQUEST APPROVAL FOR NEXT STAGE (COMPOUND OR ADDITIONAL WORK)`
- COMPOUND: `COMPOUND COMPLETE — REQUEST REPEAT APPROVAL`
