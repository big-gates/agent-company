# Agent Communication Protocol

에이전트 간 메시지를 표준화해 추적 가능성을 확보한다.

## 채널 유형

- `plan`: 계획 제안/승인 요청
- `work`: 구현 진행/차단 공유
- `review`: 품질 점검/수정 요청
- `risk`: 보안/데이터/회귀 위험 에스컬레이션

## 메시지 포맷

아래 10개 필드는 필수다.

- `work-id`
- `from-agent`
- `to-agent`
- `channel`
- `operating-mode` (`governed|silicon-valley`)
- `risk-level` (`low|high`)
- `summary`
- `required-action`
- `required-approver`
- `due-by` (UTC ISO-8601)

## 예시

```text
work-id: landing-auth-r3
from-agent: claude-strategist
to-agent: codex-builder
channel: plan
operating-mode: silicon-valley
risk-level: low
summary: 로그인 실패 처리 정책 확정, 구현 요청
required-action: docs/plans/landing-auth-r3-plan.md 기준으로 WORK 시작
required-approver: lead
due-by: 2026-02-21T09:00:00Z
```

## 에스컬레이션 규칙

- `risk` 채널은 즉시 공유하고, 승인권자 확인 전 구현을 중단한다.
- `required-action`이 없는 메시지는 완료 보고로 간주하지 않는다.
- `risk-level=high`이면 `required-approver`를 `chief` 이상으로 강제한다.

## 응답 SLA (권장)

- `risk`: 즉시(지연 없이) 응답
- `plan`/`review`: 영업일 기준 4시간 내 1차 응답
- `work`: 진행 상태를 최소 1일 1회 공유
