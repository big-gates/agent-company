# Data Model

## 핵심 엔티티

- `agent`: 타입, 이름, 상태
- `persona`: 성향, 톤, 강점/제약, KPI
- `role`: 책임, 결정 권한, 핸드오프 규칙
- `goal`: 목표 정의, 상태, 담당자, DoD
- `message`: 에이전트 간 통신 로그

## 최소 규칙

- `agent-id`, `goal-id`는 `kebab-case`
- 상태 변경 이벤트는 타임스탬프와 함께 저장
- 삭제는 하드 삭제보다 아카이브를 우선
