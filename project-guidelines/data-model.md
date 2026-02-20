# Data Model

## 핵심 엔티티

- `agent`: 타입, 이름, 페르소나 요약, `orgLevel`, `roleName`, 목표, 생성시각
- `persona`: 성향, 톤, 강점/제약, KPI
- `role`: 책임, 결정 권한, 핸드오프 규칙
- `goal`: 목표 정의, 상태, 담당자, DoD
- `message`: 에이전트 간 통신 로그
- `runtime`: workdir별 런타임 상태/이벤트/작업 큐 스냅샷

## 식별자 규칙

- `agent.id`는 UUID v4를 기본으로 사용한다.
- `goal.id`, `workId`는 사람이 읽을 수 있는 `kebab-case`를 권장한다.
- 런타임 이벤트 식별자는 `req-<uuid>` 형식을 사용한다.

## Runtime 작업공간 스키마

런타임 산출물은 `<workdir>/.agentCompany` 하위에 저장한다.

- `AGENTS.md`: 실행 시점 운영 지침 복사본
- `docs/`: 초기화 시점 원본 `@docs` 미러 복사본(역할/페르소나/운영 지침 포함)
- `config.json`: 런타임 설정/생성 메타데이터
- `tasks/queue.json`: 작업 큐(JSON 배열, 초기값 `[]`)
- `logs/events.ndjson`: 이벤트 로그(append-only)
- `state/runtime.json`: 런타임 상태
- `state/live.json`: 최근 이벤트/활성 작업 상태

## 저장 규칙

- 상태 변경 이벤트는 타임스탬프와 함께 저장한다.
- `events.ndjson`은 수정/재정렬보다 append를 우선한다.
- 삭제는 하드 삭제보다 아카이브를 우선한다.
- `orgLevel`과 `roleName`은 의미가 다르므로 동일 필드로 합치지 않는다.
