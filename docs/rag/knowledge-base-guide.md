# Knowledge Base 기여 가이드

## 개요

`knowledge-base/`는 AI 에이전트의 단일 SoT(Single Source of Truth)입니다. 이 디렉토리의 문서는 RAG 파이프라인에 의해 인덱싱되어 에이전트 프롬프트에 동적으로 주입됩니다.

> **주의**: `knowledge-base/`는 에이전트 전용입니다. 사람이 읽을 문서는 [`docs/`](../README.md)에 작성하세요.

## 도메인 분류

| 도메인 | 경로 | 내용 |
|---|---|---|
| `agents` | `knowledge-base/agents/` | 페르소나, 역할, 소통 프로토콜, 목표 생명주기 |
| `governance` | `knowledge-base/governance/` | 조직 구조, 헌장, 승인 규칙, Chiefs |
| `operations` | `knowledge-base/operations/` | 세션 관리, CEO 지휘 절차, 장애 복구 |
| `technical` | `knowledge-base/technical/` | 아키텍처, API, 보안, 배포, 실험 |
| `rag-pipeline` | `knowledge-base/rag-pipeline/` | RAG 설계 (아키텍처, 청킹, 검색) |
| `history` | `knowledge-base/history/` | 계획/솔루션/리뷰 아카이브 |

## 문서 작성 규칙

### 1. 파일명

- **kebab-case** 사용 (예: `strategy-chief.md`, `api-contract.md`)
- 확장자: `.md` (Markdown)

### 2. YAML 프론트매터

모든 KB 문서에 YAML 프론트매터를 추가하세요:

```yaml
---
domain: technical
audience: [chief, lead, member]
keywords: [architecture, hexagonal, clean-architecture]
last-updated: 2026-03-01
---
```

| 필드 | 설명 |
|---|---|
| `domain` | 도메인 분류 (`agents`, `governance`, `operations`, `technical`, `rag-pipeline`) |
| `audience` | 대상 역할 (`chief`, `lead`, `member` 중 해당하는 것) |
| `keywords` | 검색 키워드 (3~5개) |
| `last-updated` | 마지막 수정일 (YYYY-MM-DD) |

### 3. 구조화된 콘텐츠

에이전트가 효율적으로 파싱할 수 있도록 구조화된 형식을 사용하세요:

```markdown
# 좋은 예 (구조화)
- component: CEO Dashboard
- function: directive 제출/추적/최종 승인
- interface: Web UI (React/Vite)

# 피해야 할 예 (서사적)
CEO Dashboard는 사용자(CEO)가 지시(directive)를 제출하고 추적하며
최종 승인하는 UI입니다.
```

### 4. Mermaid 다이어그램 금지

KB 문서에는 Mermaid 다이어그램을 포함하지 마세요. 시각 요소는 RAG 토큰을 낭비합니다. 다이어그램이 필요하면 `docs/`에 작성하세요.

## 에이전트/역할 문서 필수 항목

### 페르소나 (`agents/personas/*.md`)

- Agent Type, Display Name, Persona Summary
- Tone / Communication Style
- Strengths / Limitations
- Primary KPIs

### 역할 (`agents/roles/*.md`)

- Role Name, Responsibilities
- Decision Scope
- Input / Output Contract
- Handoff Rules

## 문서 추가/수정 후 작업

### 1. 인덱스 매니페스트 업데이트

`knowledge-base/_rag-config/index-manifest.yaml`에 엔트리를 추가합니다.

### 2. 재인덱싱

```bash
# 전체 재인덱싱
uv run --project rag-engine rag-engine/cli.py ingest

# 도메인별 증분 인덱싱
uv run --project rag-engine rag-engine/cli.py ingest --domain <domain>

# 인덱스 상태 확인
uv run --project rag-engine rag-engine/cli.py status
```

### 3. 검색 품질 확인

```bash
uv run --project rag-engine rag-engine/cli.py search "검색어" \
  --role chief --stage PLAN --top-k 5
```

## RAG 인덱싱 설정

`knowledge-base/_rag-config/` 디렉토리:

| 파일 | 역할 |
|---|---|
| `domain-taxonomy.yaml` | 도메인 분류 체계 |
| `chunking-rules.yaml` | 청킹 규칙 (크기, 오버랩) |
| `index-manifest.yaml` | 인덱싱 대상 파일 매니페스트 |
