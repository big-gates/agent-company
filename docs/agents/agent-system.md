# 에이전트 시스템

## 에이전트 생명주기

```mermaid
stateDiagram-v2
    [*] --> Created: POST /api/runtime/agents
    Created --> Configured: 페르소나/역할 설정
    Configured --> Active: 런타임 시작
    Active --> Executing: WORK 단계 CLI 실행
    Executing --> Active: CLI 완료
    Active --> Draining: 스케일다운 결정
    Draining --> Removed: drain 완료
    Removed --> [*]
```

## 에이전트 타입

| 타입 | CLI | 기본 인자 | 비고 |
|---|---|---|---|
| `claude` | `claude` | `-p --dangerously-skip-permissions` | 비대화형 + 권한 스킵 |
| `gemini` | `gemini` | `-y -p` | 자동 승인 + 비대화형 (`-p`는 마지막) |
| `codex` | `codex exec` | `-s danger-full-access` | 전체 디스크 접근 |

### 모델 자동 선택 (Claude)

| orgLevel | 기본 모델 | 용도 |
|---|---|---|
| `chief` | opus | 전략 수립, 높은 추론 품질 |
| `lead` | sonnet | 계획 세분화, 리뷰 |
| `member` | haiku | 구현 실행, 빠른 처리 |

`modelOverride` 필드로 기본 선택을 재정의할 수 있습니다.

## 페르소나 정의

`knowledge-base/agents/personas/*.md`에 저장됩니다.

### 필수 항목 (AGENTS.md §4)

| 필드 | 설명 | 예시 |
|---|---|---|
| Agent Type | AI 프로바이더 타입 | `claude`, `gemini`, `codex` |
| Display Name | 표시 이름 | `Strategy Chief` |
| Persona Summary | 페르소나 요약 | `전략 수립 및 범위 확정 전문` |
| Tone / Communication Style | 소통 스타일 | `formal`, `concise`, `analytical` |
| Strengths / Limitations | 강점/한계 | `strategic-planning` / `implementation-detail` |
| Primary KPIs | 핵심 성과 지표 | `plan-quality-score, approval-latency` |

### 기존 페르소나

| 파일 | 이름 | 타입 |
|---|---|---|
| `claude-strategist.md` | Claude Strategist | claude |
| `codex-builder.md` | Codex Builder | codex |
| `gemini-analyst.md` | Gemini Analyst | gemini |
| `rag-data-engineer.md` | RAG Data Engineer | claude |

## 역할 정의

`knowledge-base/agents/roles/*.md`에 저장됩니다.

### 필수 항목 (AGENTS.md §4)

| 필드 | 설명 |
|---|---|
| Role Name | 역할 이름 (kebab-case) |
| Responsibilities | 핵심 책임 |
| Decision Scope | 의사결정 범위 |
| Input / Output Contract | 입출력 계약 |
| Handoff Rules | 인수인계 규칙 |

### 기존 역할

| 파일 | 역할 | orgLevel |
|---|---|---|
| `strategy-chief.md` | 전략 수립/범위 확정 | chief |
| `delivery-lead.md` | 실행 계획/리뷰 | lead |
| `implementation-engineer.md` | 구현/테스트 | member |
| `data-analyst.md` | 데이터 분석 | member |
| `rag-engineer.md` | RAG 파이프라인 관리 | member |

## 에이전트 생성 API

```json
{
  "workdir": "/path/to/workdir",
  "type": "claude",
  "displayName": "Strategy Chief",
  "personaSummary": "전략 수립 전문",
  "orgLevel": "chief",
  "roleName": "strategy-chief",
  "primaryGoal": "범위/DoD 확정",
  "reportsTo": null,
  "tone": "formal",
  "strengths": "strategic-planning",
  "limitations": "implementation-detail",
  "primaryKpis": "plan-quality-score"
}
```

### 조직 계층 규칙

- `chief`: 최상위, 고정 운영 (자동 스케일 제외)
- `lead`: chief 아래에만 배치 가능, 탄력 운영
- `member`: lead 아래에만 배치 가능, 자동 스케일 대상
