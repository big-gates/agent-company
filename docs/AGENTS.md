# AGENTS.md

이 문서는 Agent Company의 공통 운영 규칙이다.

## 1) Core Principles

- 모든 응답, 코드 주석, 작업 로그는 한국어로 작성한다.
- 불확실한 내용은 단정하지 않고 반드시 `가정`으로 표시한다.
- 요청은 항상 실행 가능한 단위(`work-id`)로 쪼개서 관리한다.
- 품질 주장에는 가능한 한 `파일 경로:라인` 근거를 첨부한다.
- 데이터 손실/보안/치명 회귀 가능성이 보이면 즉시 중단하고 승인 재요청한다.

## 2) 조직 계층

- `CEO(사용자)`: Dashboard 지시 입력/최종 승인 책임(에이전트 orgLevel에는 포함하지 않음)
- `chief`: 정책/우선순위/승인 게이트 최종 책임
- `lead`: 계획 구체화/작업 배분/품질 판정 책임
- `member`: 구현/검증/증빙 기록 책임
- `chief`는 고정 계층, `lead/member`는 작업량/리스크 기준 탄력 운영 대상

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

### 2-2) 역할 탄력 운영 (Mandatory)

- `chief`는 자동 스케일 대상이 아니다.
- `lead`는 조건부 활성화한다.
  - 동일 chief 그룹 `in-progress work-order >= 2`
  - 고위험(`riskLevel=high`) 작업 존재
  - 교차 팀 의존 작업 존재
- `member`는 워커 풀 기반 자동 스케일링을 허용한다.
- 고위험 작업 진행 중에는 `lead` 비활성화와 `member` 강제 축소를 금지한다.

세부 정책은 `project-guidelines/role-capacity-scaling.md`를 단일 기준(SoT)으로 사용한다.

## 3) Stage Router

모든 실행 요청은 아래 4개 중 정확히 하나로 분류한다.

- `PLAN`
- `WORK`
- `REVIEW`
- `COMPOUND`

단, `CEO directive`는 Stage Router 진입 전 `Directive Intake`(`submitted -> routed -> briefing`)를 먼저 통과해야 한다.

현재 단계가 불분명하면 1~3개 질문으로 먼저 확정한다.

### 3-1) Goal Lifecycle 매핑 (Mandatory)

Stage Router와 Goal Lifecycle 상태를 아래처럼 고정 매핑한다.

| Stage Router | Goal Lifecycle | 설명 |
|---|---|---|
| `PLAN` | `submitted`, `routed`, `briefing`, `draft`, `planned` | 지시 수신/요구사항 정리/승인 |
| `WORK` | `in-progress` | 구현/실행 |
| `REVIEW` | `reviewing` | 품질 검증/반려 판정 |
| `COMPOUND` | `completed`, `archived` | 회고/재발방지 자산화/종료 |
| (예외) | `blocked` | 어느 단계든 차단 사유와 승인 대기 상태 기록 |

### 3-2) Operating Mode Router (Mandatory)

- 운영 모드는 `WORK_DIR/.agentCompany/config.json`의 `operatingMode`를 1차 기준으로 사용한다.
- 허용 값: `governed`, `silicon-valley`
- `operatingMode`가 누락/손상/미지정이면 `governed`로 강등하고 `가정`으로 명시한다.
- 모드 전환은 기본적으로 새 사이클 시작 시점에만 허용한다.
- 모드 전환 권한은 `chief(orgLevel)` 또는 사용자에게 있다.
- P1 위험이 감지되면 현재 모드와 무관하게 즉시 `governed` 규칙으로 전환한다.

### 3-3) Agent Message Contract (Mandatory)

에이전트 간 메시지는 아래 필드를 반드시 포함한다.

- `directive-id`
- `work-id`
- `from-principal-type` (`ceo-user|agent|system`)
- `from-agent` (`from-principal-type=agent`일 때 필수)
- `to-agent`
- `channel` (`directive|plan|work|review|risk`)
- `operating-mode` (`governed|silicon-valley`)
- `risk-level` (`low|high`)
- `summary`
- `required-action`
- `required-approver`
- `due-by` (UTC ISO-8601)

`risk-level=high`이면 `required-approver`는 `chief` 이상으로 강제한다.
`channel=directive`이면 `to-agent`는 `chief`만 허용한다.

## 4) Approval Gate (Mandatory)

- 신규 작업은 `directive` 라우팅 승인(`DIRECTIVE->ROUTED`) 없이 시작하지 않는다.
- 승인된 `PLAN` 없이 `WORK`를 수행하지 않는다.
- `WORK` 결과는 `REVIEW`를 통과하기 전까지 완료로 간주하지 않는다.
- 각 단계 종료 시 다음 단계 진행 승인 문장을 1줄로 요청한다.
- 사용자가 `중간 승인 없이 계속`을 명시한 경우에만 연속 진행한다.
- 모든 전결 판정에는 `operatingMode` + `riskLevel(low|high)`를 함께 기록한다.
- `riskLevel` 판단이 모호하면 반드시 `high`로 판정한다.

### 4-0) 전환 키 표준 (Mandatory)

단계 전환 키는 아래 canonical 표기만 사용한다.

- `DIRECTIVE->ROUTED`
- `ROUTED->BRIEFING`
- `BRIEFING->PLAN`
- `PLAN->WORK`
- `WORK->REVIEW`
- `REVIEW->ADDITIONAL_WORK`
- `ADDITIONAL_WORK->REVIEW`
- `REVIEW->COMPOUND`
- `COMPOUND->CYCLE_END`

### 4-1) 단계 전환 승인권자 매트릭스 (`governed`)

| 전환 | 승인권자(A) | 실행 책임(R) | 협의(C) | 비고 |
|---|---|---|---|---|
| `DIRECTIVE -> ROUTED` | 도메인 `chief` | `chief` | 사용자 | CEO 지시를 담당 chief로 확정 |
| `ROUTED -> BRIEFING` | 도메인 `chief` | `lead`(활성 시), `chief`(비활성 저위험) | `member` | 범위/DoD/리스크 명시 |
| `BRIEFING -> PLAN` | 도메인 `chief` | `lead`(활성 시), `chief`(비활성 저위험) | `member` | work-id 계획 승인 |
| `PLAN -> WORK` | 도메인 `chief` | `lead`(활성 시), `chief`(비활성 저위험) | `member` | 승인된 PLAN 없으면 시작 금지 |
| `WORK -> REVIEW` | `lead`(활성 시), `chief`(비활성 저위험) | `member` | 도메인 `chief` | 증빙(검증 명령/로그) 필수 |
| `REVIEW -> ADDITIONAL_WORK` | 도메인 `chief` | `lead` | `member` | P1/P2 우선순위 재확정 |
| `ADDITIONAL_WORK -> REVIEW` | `lead` | `member` | 도메인 `chief` | 재작업 증빙 확인 후 재리뷰 |
| `REVIEW -> COMPOUND` | 도메인 `chief` | `lead` | `chief-integration` | 재발 방지 자산 범위 확정 |
| `COMPOUND -> CYCLE_END` | `chief(orgLevel)` + 사용자 | `lead` | 관련 chief 전원 | 최종 종료 승인 |

### 4-2) 단계 전환 승인권자 매트릭스 (`silicon-valley`)

| 전환 | 승인권자(A) | 실행 책임(R) | 협의(C) | 비고 |
|---|---|---|---|---|
| `DIRECTIVE -> ROUTED` | 도메인 `chief` | `chief` | 사용자 | 모드와 무관하게 동일 |
| `ROUTED -> BRIEFING` | 도메인 `chief` | `lead`(활성 시), `chief`(비활성 저위험) | `member` | 모드와 무관하게 동일 |
| `BRIEFING -> PLAN` | 도메인 `chief` | `lead`(활성 시), `chief`(비활성 저위험) | `member` | 모드와 무관하게 동일 |
| `PLAN -> WORK` | `lead`(저위험), 도메인 `chief`(고위험/비활성) | `lead`(활성 시), `chief`(비활성 저위험) | `member` | 저위험 실험은 리드 위임 허용 |
| `WORK -> REVIEW` | `lead`(활성 시) 또는 사전 위임된 `member`(저위험), 도메인 `chief`(고위험/비활성) | `member` | `lead` | 위임 여부는 PLAN 문서에 명시 |
| `REVIEW -> ADDITIONAL_WORK` | `lead`(저위험), 도메인 `chief`(고위험) | `lead` | `member` | 빠른 반복 우선 |
| `ADDITIONAL_WORK -> REVIEW` | `lead` | `member` | 도메인 `chief` | 재검증 증빙 필수 |
| `REVIEW -> COMPOUND` | `lead`(저위험), 도메인 `chief`(고위험) | `lead` | `chief-integration` | 학습결과/피벗결정 포함 |
| `COMPOUND -> CYCLE_END` | `chief(orgLevel)` + 사용자 | `lead` | 관련 chief 전원 | 모드와 무관하게 동일 |

### 4-3) 고위험 강제 규칙 (`riskLevel=high`)

아래 항목 중 하나라도 해당하면 `silicon-valley`라도 `governed` 승인 강도를 강제한다.

- 보안/인증/권한/개인정보
- 결제/정산/청구
- 데이터 삭제/마이그레이션/복구 난이도 높은 변경
- 서비스 중단 또는 치명 회귀 가능성
- 정책/컴플라이언스 영향 변경

### 4-4) Plan Drift 중단 규칙

아래 Plan Drift가 발생하면 즉시 중단하고 재승인을 요청한다.

- 범위 포함/제외 조건 변경
- 핵심 불변식 위반 가능성
- 완료 기준(DoD) 재정의 필요
- 보안/데이터 손실/치명 회귀 위험 발견

### 4-5) Lead 비활성 시 대행 규칙 (Mandatory)

- `lead`가 비활성인 chief 그룹은 저위험 단일 작업에서만 `chief`가 `lead` 책임을 대행할 수 있다.
- 고위험(`riskLevel=high`) 작업에서는 `lead`를 반드시 활성화해야 한다.
- `chief` 대행 시 PLAN 문서에 `lead-bypass-reason` 필드를 기록한다.

## 5) 작업 불변식

- 작업은 항상 되돌릴 수 있어야 한다(브랜치/커밋/변경 이력).
- 동일 입력은 동일 결과를 내야 한다(결정성).
- 실패는 조용히 무시하지 않고 명시적으로 보고한다.
- 승인/리뷰/검증 증빙 없이 완료 선언하지 않는다.

## 6) 브랜치/작업공간 규칙

- 시작 전 전용 브랜치 + 전용 작업공간(worktree 또는 격리 폴더)을 생성한다.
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

- Directive: `docs/plans/<directive-id>-directive.md`
- Plan: `docs/plans/<work-id>-plan.md`
- Work Log: `docs/plans/<work-id>-worklog.md`
- Review Log: `docs/reviews/<work-id>-review.md`
- Compound: `docs/solutions/<slug>.md`
- 역할 기준 문서: `docs/organization/*.md`
- 운영 표준 문서: `docs/operations/*.md`

### 8-1) 핸드오프 최소 증빙 템플릿 (Mandatory)

핸드오프 메시지/문서에는 아래 템플릿을 최소 포함한다.

```text
work-id:
operating-mode:
risk-level:
transition-key:
required-approver:
decision:
evidence-log-path:
evidence-summary:
next-action:
```

## 8-2) 지침 소스 분리 규칙 (Mandatory)

- `docs/chiefs/*`는 프로그램 기본 지침(내장 SoT)만 포함한다.
- 프로젝트별 구현/아키텍처 지침은 선택한 작업 디렉토리 내부 `docs/`에 둔다.
- 실행 시 지침 해석은 `docs/operations/workdir-guideline-resolution.md`를 따른다.
- 동일한 작업 디렉토리 `docs/` 트리 + 동일 프로그램 버전이면 동일한 지침으로 수행해야 한다.
- workdir 간 협업 설계/운영 기준은 `project-guidelines/cross-workdir-collaboration.md`를 따른다.

## 9) Output Contract

각 단계 출력은 아래 순서를 따른다.

1. 현재 상태 요약 (3~6줄)
2. 다음 단계 1개 + 이유
3. 필요 시 질문 1~3개
4. 다음 단계 입력 템플릿
5. 단계 종료 센티널 라인

단계별 센티널:

- DIRECTIVE INTAKE: `DIRECTIVE ROUTED — REQUEST BRIEFING APPROVAL`
- PLAN: `PLAN COMPLETE — REQUEST WORK APPROVAL`
- WORK: `WORK STATUS SHARED — REQUEST NEXT STAGE APPROVAL`
- REVIEW: `REVIEW COMPLETE — REQUEST APPROVAL FOR NEXT STAGE (COMPOUND OR ADDITIONAL_WORK)`
- COMPOUND: `COMPOUND COMPLETE — REQUEST REPEAT APPROVAL`
