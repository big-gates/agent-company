---
domain: agents
audience: [chief, lead, member]
keywords: [communication,protocol]
last-updated: 2026-03-01
---
# Agent Communication Protocol

CEO 지시를 포함한 조직 메시지를 표준화해 추적 가능성을 확보한다.

## 채널 유형

- `directive`: CEO 지시/Chief 라우팅
- `plan`: 계획 제안/승인 요청
- `work`: 구현 진행/차단 공유
- `review`: 품질 점검/수정 요청
- `risk`: 보안/데이터/회귀 위험 에스컬레이션

## 메시지 포맷

아래 12개 필드는 기본 계약이며, `from-agent`는 조건부 필수다.

- `directive-id`
- `work-id`
- `from-principal-type` (`ceo-user|agent|system`)
- `from-agent` (`from-principal-type=agent`일 때 필수)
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
directive-id: directive-2026-02-22-001
work-id: landing-auth-r3
from-principal-type: ceo-user
from-agent: -
to-agent: chief-tech
channel: directive
operating-mode: governed
risk-level: low
summary: 이번 주 로그인 실패율 30% 개선
required-action: 도메인 chief 계획 분해 후 lead 할당
required-approver: chief-tech
due-by: 2026-02-22T09:00:00Z
```

## 에스컬레이션 규칙

- `risk` 채널은 즉시 공유하고, 승인권자 확인 전 구현을 중단한다.
- `required-action`이 없는 메시지는 완료 보고로 간주하지 않는다.
- `risk-level=high`이면 `required-approver`를 `chief` 이상으로 강제한다.
- `channel=directive`일 때 `to-agent`는 `orgLevel=chief`만 허용한다.
- CEO(`from-principal-type=ceo-user`)가 `lead/member`를 `to-agent`로 지정하면 거부한다.

## 응답 SLA (권장)

- `risk`: 즉시(지연 없이) 응답
- `directive`: 영업일 기준 2시간 내 1차 라우팅 응답
- `plan`/`review`: 영업일 기준 4시간 내 1차 응답
- `work`: 진행 상태를 최소 1일 1회 공유
