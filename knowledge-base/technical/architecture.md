---
domain: technical
audience: [chief, lead, member]
keywords: [architecture]
last-updated: 2026-03-01
---
# Architecture

## 시스템 구성

- component: CEO Dashboard
  - function: directive 제출/추적/최종 승인
  - interface: Web UI (React/Vite)
- component: MCP Server
  - function: 실시간 세션/이벤트 처리
  - interface: HTTP REST + WebSocket
  - tech: Rust/Axum
- component: Orchestrator
  - function: directive → chief-brief → work-order 라우팅, 상태 전이
- component: Capacity Controller
  - function: lead/member 자동 증감 판단/적용
- component: Agent Runtime
  - function: 모델별 CLI 실행 (claude, gemini, codex)
- component: Storage
  - function: 에이전트 정의, 지시/작업 상태, 메시지/감사 로그 저장

- SoT: `knowledge-base/technical/program-composition.md`

## 실행 토폴로지 (Mandatory)

1. CEO는 Dashboard에서 `directive`를 등록한다.
2. Orchestrator는 도메인 기준으로 해당 `chief`에게만 지시를 라우팅한다.
3. `chief`는 지시를 `chief-brief`로 분해해 `lead`에게 위임한다.
4. `lead`는 `work-order`/팀 작업으로 배분해 `member`에게 할당한다.
5. 실행 결과는 `member -> lead -> chief -> CEO`로 상향 보고한다.
6. Capacity Controller는 backlog/SLA/risk 기준으로 `lead/member`를 탄력 조정한다.

세부 운영 기준은 `knowledge-base/operations/ceo-command-orchestration.md`를 단일 기준(SoT)으로 사용한다.
스케일링 세부 기준은 `knowledge-base/governance/approval-rules/role-capacity-scaling.md`를 단일 기준(SoT)으로 사용한다.

## 원칙

- 사용자(CEO)는 전략 지시와 최종 승인만 수행하고 팀 단위 직접 명령을 하지 않는다.
- `chief|lead|member` 조직 계층을 건너뛰는 우회 실행을 금지한다.
- `chief`는 고정 계층으로 유지하고 자동 스케일 대상에서 제외한다.
- 업무 상태 전이는 명시적 상태 머신으로 관리한다.
- 감사 추적을 위해 모든 의사소통 이벤트를 저장한다.
- MCP 서버 구현은 `knowledge-base/technical/mcp-server-rust-architecture.md`를 준수한다.
- 프로그램 구성 변경 시 `knowledge-base/technical/program-composition.md`를 반드시 함께 갱신한다.

## 이중 운영 모드 반영

- `operatingMode(governed|silicon-valley)`는 workdir 단위로 저장/조회한다.
- 승인 규칙은 `transitionKey + operatingMode + riskLevel` 조합으로 계산한다.
- 고위험(`security`, `data`, `billing`)은 모드와 무관하게 `chief` 이상 승인으로 강제한다.
- 이벤트 로그에는 `operatingMode`, `riskLevel`, `approvalRuleVersion`을 기록한다.

세부 운영 기준은 `knowledge-base/governance/approval-rules/operating-modes.md`와 `knowledge-base/technical/silicon-valley-workstyle.md`를 따른다.

## 워킹 디렉터리 간 협업 확장 원칙

현재 시스템은 workdir 단위 격리를 기본으로 한다. 향후 프로젝트 규모 확장 시에는 "격리를 유지한 협업"을 목표로 아래 원칙을 따른다.

1. 기본 격리 우선
   - 각 workdir의 런타임 상태/전결/이벤트는 독립 경계를 유지한다.
   - 교차 협업은 명시적 요청(핸드오프)으로만 시작한다.
2. 계약 기반 연동
   - 교차 협업 요청에는 `sourceWorkdir`, `targetWorkdir`, `handoffWorkId`를 포함한다.
   - 요청/승인/반려/완료 상태를 공통 상태 머신으로 기록한다.
3. 정책 호환성 검증
   - `operatingMode`, `riskLevel`, 승인 레벨 규칙이 충돌하면 자동 진행하지 않는다.
   - 충돌 시 상위 승인(`chief` 또는 사용자 승인)으로 강등한다.
4. 감사 추적 일관성
   - 단일 workdir 로그와 교차 협업 로그를 request-id로 연결 가능해야 한다.
   - 교차 협업 이벤트는 재현 가능한 증빙 경로를 남긴다.

세부 기준은 `knowledge-base/technical/cross-workdir-collaboration.md`를 단일 기준(SoT)으로 사용한다.
