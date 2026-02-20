# Agent Communication Protocol

에이전트 간 메시지를 표준화해 추적 가능성을 확보한다.

## 채널 유형

- `plan`: 계획 제안/승인 요청
- `work`: 구현 진행/차단 공유
- `review`: 품질 점검/수정 요청
- `risk`: 보안/데이터/회귀 위험 에스컬레이션

## 메시지 포맷

아래 6개 필드는 필수다.

- `work-id`
- `from-agent`
- `to-agent`
- `channel`
- `summary`
- `required-action`

## 예시

```text
work-id: landing-auth-r3
from-agent: claude-strategist
to-agent: codex-builder
channel: plan
summary: 로그인 실패 처리 정책 확정, 구현 요청
required-action: docs/plans/landing-auth-r3-plan.md 기준으로 WORK 시작
```

## 에스컬레이션 규칙

- `risk` 채널은 즉시 공유하고, 승인권자 확인 전 구현을 중단한다.
- `required-action`이 없는 메시지는 완료 보고로 간주하지 않는다.
