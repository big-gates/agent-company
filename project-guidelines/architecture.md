# Architecture

## 시스템 구성

- Web UI: 에이전트 생성/설정/대화 모니터링
- MCP Server: Rust 기반 실시간 세션/이벤트 처리, Web과 WebSocket 통신
- Orchestrator: 목표 분해, 에이전트 라우팅, 상태 전이 관리
- Agent Runtime: 모델별 어댑터(`claude`, `gemini`, `codex`)
- Storage: 에이전트 정의, 메시지 로그, 목표 상태 저장

## 원칙

- 어댑터 계층으로 모델 제공자 교체 비용 최소화
- 업무 상태 전이는 명시적 상태 머신으로 관리
- 감사 추적을 위해 모든 의사소통 이벤트 저장
- MCP 서버 구현은 `project-guidelines/mcp-server-rust-architecture.md`를 준수

## 아키텍처 재점검 (이중 운영 모드)

현재 아키텍처는 `orgLevel/roleName` 분리, 전결 검증, 조직도 조회까지 갖춘 상태다.
다만 전결 매트릭스가 단일 정책으로 고정되어 있어, `현재 방식(거버넌스 중심)`과 `실리콘밸리식(속도 중심)`을 동시에 운영하기에는 정책 해상도가 부족하다.

### 확인된 강점

- 조직 레벨(`chief|lead|member`) 기반 책임 경계가 명확하다.
- 역할(`roleName`)이 독립되어 실행 전문성을 별도로 표현할 수 있다.
- UI/API에서 전결 규칙을 공통 기준으로 다룰 수 있는 기반이 이미 있다.

### 보완 필요 지점

- workdir 단위 운영 모드(`governed`, `silicon-valley`) 저장/조회 규약 부재
- 승인 규칙이 리스크 수준과 운영 모드에 따라 분기되지 않음
- 모드별 KPI/실험 규칙이 런타임 메타데이터에 포함되지 않음
- UI에서 현재 운영 모드와 예외 승인 정책을 직관적으로 확인하기 어려움

### 권장 확장 구조

1. `Mode Policy Layer`
   - `workdir/.agentCompany/config.json`에 `operatingMode`를 저장한다.
   - Orchestrator는 모든 상태 전이 요청 시 `operatingMode`를 우선 조회한다.
2. `Approval Policy Engine`
   - 전환 키(`PLAN->WORK`) + `operatingMode` + `riskLevel`로 승인 규칙을 계산한다.
   - 고위험(`security`, `data`, `billing`)은 모드와 무관하게 `chief` 이상 승인으로 강제한다.
3. `Execution Loop Policy`
   - `governed`: 계획 정확도/재현성 우선
   - `silicon-valley`: 실험 속도/학습 루프 우선
4. `Observability`
   - 이벤트 로그에 `operatingMode`, `riskLevel`, `approvalRuleVersion`을 기록한다.
   - 모드별 KPI를 동일 대시보드에서 비교 가능하게 유지한다.

세부 운영 기준은 `project-guidelines/operating-modes.md`와 `project-guidelines/silicon-valley-workstyle.md`를 따른다.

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

세부 기준은 `project-guidelines/cross-workdir-collaboration.md`를 단일 기준(SoT)으로 사용한다.
