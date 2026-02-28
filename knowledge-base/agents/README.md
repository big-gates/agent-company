---
domain: agents
audience: [chief, lead, member]
keywords: [README]
last-updated: 2026-03-01
---
# Agents Docs Guide

에이전트 회사 운영에 필요한 실행 지침을 모은다.

## 구성

- `knowledge-base/agents/registry.md`: 활성/보류 에이전트 목록
- `knowledge-base/agents/personas/`: 개별 에이전트 페르소나
- `knowledge-base/agents/roles/`: 역할 책임과 권한
- `knowledge-base/agents/communication-protocol.md`: 에이전트 간 메시지 규약
- `knowledge-base/agents/goal-lifecycle.md`: 목표 생성부터 종료까지의 상태 전이 규칙
- CEO 지시 오케스트레이션 기준: `knowledge-base/operations/ceo-command-orchestration.md`
- 역할 탄력 스케일링 기준: `knowledge-base/governance/approval-rules/role-capacity-scaling.md`

## 작성 원칙

- 파일명은 `kebab-case`를 사용한다.
- 변경 시 `work-id`와 변경 이유를 함께 기록한다.
- 문서 변경이 프로젝트 정책에 영향을 주면 `knowledge-base/technical/`를 같이 업데이트한다.
- `org-level(chief|lead|member)`과 `role-name`은 분리해 기록한다.
- 전결/실행 문맥이 필요한 문서에는 `operatingMode(governed|silicon-valley)`와 `riskLevel(low|high)`를 함께 기록한다.
