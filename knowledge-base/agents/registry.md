---
domain: agents
audience: [chief, lead, member]
keywords: [registry]
last-updated: 2026-03-01
---
# Agent Registry

회사 내 에이전트를 단일 표로 관리한다.

## 필드 정의

- `agent-id`: 시스템 식별자(`kebab-case`)
- `agent-type`: 모델 계열(`claude`, `gemini`, `codex` 등)
- `display-name`: 화면 표시 이름
- `persona-doc`: 페르소나 문서 경로
- `role-doc`: 역할 문서 경로
- `status`: `active|paused|archived`

참고:

- 사용자(CEO)는 에이전트가 아니며 본 레지스트리에 등록하지 않는다.

## Registry Table

| agent-id | agent-type | display-name | persona-doc | role-doc | status |
|---|---|---|---|---|---|
| claude-strategist | claude | Claude Strategist | knowledge-base/agents/personas/claude-strategist.md | knowledge-base/agents/roles/strategy-chief.md | active |
| gemini-analyst | gemini | Gemini Analyst | knowledge-base/agents/personas/gemini-analyst.md | knowledge-base/agents/roles/data-analyst.md | active |
| codex-builder | codex | Codex Builder | knowledge-base/agents/personas/codex-builder.md | knowledge-base/agents/roles/implementation-engineer.md | active |

## 변경 규칙

- 신규 에이전트 추가 시 registry와 페르소나/역할 문서를 같은 변경 세트에 포함한다.
- `status=archived`로 전환 시 이유와 일자를 커밋 메시지에 남긴다.
