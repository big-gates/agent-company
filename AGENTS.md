# AGENTS.md

이 문서는 로컬 웹 기반 `Virtual AI Agent Company` 프로젝트의 공통 운영 기준이다.

## 1) 프로젝트 목표

- 사용자가 다양한 AI 에이전트(`claude`, `gemini`, `codex` 등)를 생성할 수 있어야 한다.
- 각 에이전트에 `이름`, `페르소나`, `역할`, `목표`를 부여할 수 있어야 한다.
- 에이전트들이 실제 회사처럼 상호 소통하며 공동 목표를 달성해야 한다.
- 사용자(CEO)는 Dashboard에서 지시하고, 지시는 `chief -> lead -> team` 체계로 위임되어야 한다.
- `chief`는 고정 운영하고 `lead/member`는 작업량에 따라 탄력 운영할 수 있어야 한다.

## 2) 디렉토리 규칙 (Mandatory)

- `docs/`:
  - 에이전트 페르소나 및 역할 정의 지침을 저장한다.
  - 예시: `docs/agents/personas/`, `docs/agents/roles/`, 협업/소통 규칙.
- `project-guidelines/`:
  - 프로젝트 전반의 공통 가이드라인을 저장한다.
  - 예시: 아키텍처 원칙, 코딩 규칙, 테스트/배포 규칙, 보안/운영 정책.

## 3) 문서 생성 규칙

- 신규 에이전트 생성 시 아래 문서를 함께 만든다.
  - `docs/agents/personas/<agent-name>.md`
  - `docs/agents/roles/<role-name>.md`
- 프로젝트 레벨 정책이 추가/변경되면 아래에 기록한다.
  - `project-guidelines/<topic>.md`
- 파일명은 `kebab-case`를 사용한다.

## 4) 에이전트 정의 최소 항목

`docs/agents/personas/*.md`에는 최소 아래 항목을 포함한다.

- Agent Type (예: `claude`, `gemini`, `codex`)
- Display Name
- Persona Summary
- Tone / Communication Style
- Strengths / Limitations
- Primary KPIs

`docs/agents/roles/*.md`에는 최소 아래 항목을 포함한다.

- Role Name
- Responsibilities
- Decision Scope
- Input / Output Contract
- Handoff Rules

## 5) 협업 규칙

- 에이전트 간 의사소통은 추적 가능한 기록으로 남긴다.
- 목표 단위 작업은 담당 에이전트와 완료 조건(DoD)을 명시한다.
- 충돌하는 결정이 발생하면 역할 문서와 프로젝트 가이드라인을 우선 기준으로 해소한다.

## 6) 우선순위 규칙

- 페르소나/역할 관련 지침은 `docs/`를 단일 기준(SoT)으로 사용한다.
- 프로젝트 공통 정책은 `project-guidelines/`를 단일 기준(SoT)으로 사용한다.
