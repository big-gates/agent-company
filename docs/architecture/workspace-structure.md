# .agentCompany/ 워크스페이스 구조

## 디렉토리 레이아웃

```mermaid
graph TD
    WD["{workdir}"]
    AC[".agentCompany/"]
    KB["knowledge-base/<br/>RAG 지식 베이스"]
    RAC["rag-agent-core/<br/>RAG 컨텍스트 모델"]
    RED["rag-engine-data/<br/>ChromaDB + BM25 인덱스"]
    LOGS["logs/<br/>런타임 로그 + 메트릭"]
    EXP["experience/<br/>경험 에피소드"]
    AGENTS_MD["AGENTS.md<br/>운영 기준 사본"]
    PC["project-context.json<br/>프로젝트 분석 결과"]
    CFG["config.json<br/>워크스페이스 설정"]

    WD --> AC
    AC --> KB
    AC --> RAC
    AC --> RED
    AC --> LOGS
    AC --> EXP
    AC --> AGENTS_MD
    AC --> PC
    AC --> CFG

    style KB fill:#ffb,stroke:#333
    style RED fill:#bfb,stroke:#333
    style LOGS fill:#ddd,stroke:#333
```

## 경로별 설명

| 경로 | 역할 | 환경변수 |
|---|---|---|
| `knowledge-base/` | RAG 인덱싱 대상 문서 (에이전트 SoT) | `RAG_ENGINE_KB_ROOT` |
| `rag-agent-core/` | 에이전트 RAG 컨텍스트 모델 정의 | - |
| `rag-engine-data/` | ChromaDB + BM25 인덱스 저장소 | `RAG_ENGINE_DATA_DIR` |
| `logs/` | 런타임 이벤트 로그, `metrics.ndjson` | - |
| `experience/` | 경험 학습 에피소드 (JSON) | - |
| `AGENTS.md` | 프로젝트 운영 기준 사본 (소스 레포에서 복사) | - |
| `project-context.json` | 프로젝트 구조 분석 결과 (Cargo.toml, package.json 등) | - |
| `config.json` | 운영 모드 (governed/silicon-valley) 등 설정 | - |

## CRITICAL: 경로 변경 금지 규칙

> **AGENTS.md §2-1 — 절대 위반 금지**

배포 바이너리에 내장된 파일은 소스 레포와 **동일한 경로 구조**로 추출되어야 합니다.

### 필수 추출 경로

| 소스 (바이너리 내장) | 추출 대상 | 비고 |
|---|---|---|
| `knowledge-base/` | `{workdir}/.agentCompany/knowledge-base/` | RAG KB Root |
| `rag-agent-core/` | `{workdir}/.agentCompany/rag-agent-core/` | RAG 컨텍스트 모델 |

### 절대 금지 사항

- `knowledge-base/` 내용을 `docs/` 등 다른 이름으로 추출하는 것
- 경로 변경 시 반드시 함께 수정해야 하는 파일:
  1. `persistence/mod.rs` — `extract_embedded_*` 추출 경로
  2. `runtime_control.rs` — `join("knowledge-base")` 모든 참조
  3. `RAG_ENGINE_KB_ROOT` 환경변수 전달 경로
  4. `AGENTS.md` §7-5 섹션 링크

### RAG 환경변수 (변경 불가)

```
RAG_ENGINE_DATA_DIR = {workdir}/.agentCompany/rag-engine-data
RAG_ENGINE_KB_ROOT  = {workdir}/.agentCompany/knowledge-base
```

## 글로벌 설정 파일

| 경로 | 역할 |
|---|---|
| `~/.agentCompany/settings.json` | workdir 목록, 실행 설정, CLI 인자 |
| `~/.agentCompany/agents.json` | 에이전트 정의 (workdir별) |
