---
domain: technical
audience: [chief, lead, member]
keywords: [data,model]
last-updated: 2026-03-01
---
# Data Model

## 핵심 엔티티

- `agent`: 타입, 이름, 페르소나 요약, `orgLevel`, `roleName`, 목표, 생성시각
- `persona`: 성향, 톤, 강점/제약, KPI
- `role`: 책임, 결정 권한, 핸드오프 규칙
- `directive`: CEO 지시문, 우선순위, 상태, 라우팅 대상 chief
- `chiefBrief`: `directive`를 도메인 chief가 실행 가능한 범위로 분해한 문서/상태
- `workOrder`: chief brief를 lead(또는 조건부 chief)가 팀 작업으로 배분한 단위
- `capacityPolicy`: 역할별 최소/최대 인원, 평가 주기, cooldown
- `scalingDecision`: 스케일업/스케일다운/활성화 결정 이력
- `goal`: 목표 정의, 상태, 담당자, DoD
- `message`: 에이전트 간 통신 로그(`directiveId`, `workId`, `channel`)
- `runtime`: workdir별 런타임 상태/이벤트/작업 큐 스냅샷

## 책임 경계 모델

- CEO(사용자)는 에이전트 엔티티가 아니라 `principal`로 저장한다.
- `principal.type` 허용값: `ceo-user|agent|system`
- `agent.orgLevel`은 기존처럼 `chief|lead|member`만 사용한다.
- `directive`는 반드시 `issuedBy.type=ceo-user`를 가진다.

## 식별자 규칙

- `agent.id`는 UUID v4를 기본으로 사용한다.
- `directive.id`, `chiefBrief.id`, `workOrder.id`는 UUID v4를 기본으로 사용한다.
- `goal.id`, `workId`는 사람이 읽을 수 있는 `kebab-case`를 권장한다.
- 런타임 이벤트 식별자는 `req-<uuid>` 형식을 사용한다.

## 관계 규칙 (Mandatory)

- 모든 `workOrder`는 정확히 1개의 `chiefBrief`에 속해야 한다.
- 모든 `chiefBrief`는 정확히 1개의 `directive`에 속해야 한다.
- 신규 `goal/workId`는 `directiveId`가 없으면 `in-progress`로 전환할 수 없다.
- `directive` 라우팅 대상은 `orgLevel=chief` 에이전트만 허용한다.
- `lead/member`는 `directive`의 직접 수신자가 될 수 없다.

## Runtime 작업공간 스키마

런타임 산출물은 `<workdir>/.agentCompany` 하위에 저장한다.

- `AGENTS.md`: 실행 시점 운영 지침 복사본(런타임 SoT)
- `docs/`: 초기화 시점 원본 `knowledge-base/` 미러 복사본(`AGENTS.md` 제외, 역할/페르소나 등 참고 문서)
- `config.json`: 런타임 설정/생성 메타데이터
- `tasks/queue.json`: 작업 큐(JSON 배열, 초기값 `[]`)
- `tasks/directives.json`: CEO 지시 상태 스냅샷
- `tasks/chief-briefs.json`: chief 분해/승인 스냅샷
- `tasks/work-orders.json`: lead 배분/할당 스냅샷
- `state/capacity-policy.json`: 역할 탄력 운영 정책
- `logs/scaling.ndjson`: 스케일 결정/적용 이벤트 로그
- `logs/events.ndjson`: 이벤트 로그(append-only)
- `state/runtime.json`: 런타임 상태
- `state/live.json`: 최근 이벤트/활성 작업 상태

## 저장 규칙

- 상태 변경 이벤트는 타임스탬프와 함께 저장한다.
- `events.ndjson`은 수정/재정렬보다 append를 우선한다.
- 삭제는 하드 삭제보다 아카이브를 우선한다.
- `orgLevel`과 `roleName`은 의미가 다르므로 동일 필드로 합치지 않는다.
- 감사 이벤트에는 최소 `directiveId`, `workId`, `actorType`, `actorId`, `operatingMode`, `riskLevel`를 기록한다.
- 스케일 이벤트에는 `chiefGroupId`, `roleType`, `action`, `reason`, `approvedBy`를 포함한다.
