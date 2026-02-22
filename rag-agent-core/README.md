# RAG Agent Core — 에이전트 RAG 컨텍스트 모델

이 디렉토리는 Virtual AI Agent Company의 에이전트가 **정적 파일 로드 방식에서 RAG 동적 검색 방식으로 전환**하는 새로운 컨텍스트 모델을 정의한다.

---

## 배경: 왜 RAG 컨텍스트 모델인가?

### 기존 방식의 문제

| 문제 | 설명 |
|------|------|
| **맥락 단절** | 문서 전체를 청크 없이 로드 → 관련 없는 정보가 LLM 컨텍스트를 오염 |
| **비용 비효율** | 57개 파일, 158KB를 매 작업마다 전부 로드 |
| **확장성 한계** | 지식 베이스 증가 시 컨텍스트 윈도우 초과 불가피 |
| **관련성 부재** | 역할/단계에 무관한 모든 문서가 동일하게 로드됨 |

### Advanced RAG 전환 후

```
기존: 에이전트 → 전체 docs/ + project-guidelines/ 로드 (158KB)
신규: 에이전트 → 역할+단계별 쿼리 → RAG 검색 → 관련 청크만 로드 (5~15KB)
```

---

## 디렉토리 구조

```
rag-agent-core/
├── README.md                          ← 이 문서 (컨텍스트 모델 개요)
├── context-model/
│   ├── overview.md                    ← 정적 로드 → RAG 동적 검색 전환 상세
│   ├── query-patterns.md              ← 역할×단계별 36가지 표준 쿼리 패턴
│   └── context-assembly.md            ← RAG 결과로 LLM 컨텍스트 조립 방법
├── retrieval-specs/
│   ├── by-role/
│   │   ├── chief-retrieval.md         ← Chief 에이전트 검색 사양
│   │   ├── lead-retrieval.md          ← Lead 에이전트 검색 사양
│   │   └── member-retrieval.md        ← Member 에이전트 검색 사양
│   ├── by-stage/
│   │   ├── plan-stage.md              ← PLAN 단계 검색 사양
│   │   ├── work-stage.md              ← WORK 단계 검색 사양
│   │   ├── review-stage.md            ← REVIEW 단계 검색 사양
│   │   └── compound-stage.md          ← COMPOUND 단계 검색 사양
│   └── hybrid-search-config.md        ← 하이브리드 검색 가중치 설정
└── knowledge-base-ops/
    ├── ingestion-pipeline.md           ← KB 문서 수집/인덱싱 절차
    ├── update-procedures.md            ← KB 업데이트 및 유지보수 절차
    └── quality-metrics.md              ← RAG 품질 측정 지표 및 목표값
```

---

## 핵심 원칙

1. **역할 기반 검색** — Chief/Lead/Member 역할에 따라 검색 도메인과 Top-K 값이 다르다.
2. **단계 기반 쿼리** — PLAN/WORK/REVIEW/COMPOUND 단계마다 표준 쿼리 패턴을 사용한다.
3. **요약으로 찾고, 원본으로 읽는다** — 검색은 summary 인덱스, LLM 컨텍스트는 원본 청크.
4. **최소 컨텍스트** — 역할과 단계에 필요한 최소한의 청크만 로드한다.
5. **신뢰 점수 기반 필터** — relevance_score < 0.3인 청크는 컨텍스트에서 제외한다.

---

## 관련 문서

- [`knowledge-base/`](../knowledge-base/README.md) — 중앙 지식 베이스 구조
- [`knowledge-base/_rag-config/`](../knowledge-base/_rag-config/) — RAG 인덱싱 설정
- [`project-guidelines/advanced-rag-architecture.md`](../project-guidelines/advanced-rag-architecture.md) — RAG 파이프라인 기술 설계
