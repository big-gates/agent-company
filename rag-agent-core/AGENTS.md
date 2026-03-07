# AGENTS.md -- rag-agent-core

이 문서는 `rag-agent-core` 모듈의 에이전트 운영 기준을 정의한다.

> 프로젝트 루트의 [AGENTS.md](../AGENTS.md) §7이 상위 SoT이며, 이 문서는 세부 구현 명세를 제공한다.

---

## 1) 목적

| 항목 | 값 |
|---|---|
| 형식 | 순수 문서/설정 모듈 (Markdown + YAML) |
| 쿼리 패턴 | 3 역할 × 4 단계 × 3 유형 = 36가지 표준 패턴 |
| 검색 엔진 연동 | `rag-engine/` 하이브리드 검색 (Dense + BM25 RRF) |
| 지식 베이스 | `knowledge-base/` (6개 도메인, RAG 인덱싱) |

- RAG 컨텍스트 모델을 정의하고, 에이전트별 검색 전략을 관리한다.
- 에이전트가 지식 베이스에서 필요한 청크만 동적으로 검색하는 방법을 표준화한다.
- 역할 x 단계 x 질문 유형의 조합으로 표준 쿼리 패턴을 제공한다.

---

## 2) 에이전트 문서 라우팅

> 에이전트가 이 모듈의 파일을 수정하거나 참조할 때, 아래 테이블에 따라 관련 아키텍처 문서를 함께 확인해야 한다.

| 대상 경로 | 참조 문서 | 설명 |
|---|---|---|
| `context-model/**` | [`docs/architecture/README.md`](./docs/architecture/README.md) | 컨텍스트 모델 구조, 쿼리 패턴 매트릭스, 조립 원칙 |
| `retrieval-specs/**` | [`docs/architecture/README.md`](./docs/architecture/README.md) | 역할별/단계별 검색 설정, 하이브리드 검색 가중치 |
| `knowledge-base-ops/**` | [`docs/architecture/README.md`](./docs/architecture/README.md) | 인제스천 파이프라인, 갱신 절차, 품질 메트릭 |

---

## 3) 프로젝트 전반 원칙

### 3-1. 컨텍스트 조립 원칙

| 원칙 | 설명 |
|---|---|
| 역할 기반 검색 | 역할별로 검색 도메인과 Top-K를 차등 적용한다 |
| 단계 기반 쿼리 | 실행 단계마다 표준 쿼리 패턴을 사용하여 관련성 높은 결과를 확보한다 |
| 최소 컨텍스트 | 역할+단계 조합에 필요한 최소 청크만 로드하여 LLM 입력 효율을 높인다 |
| 요약으로 찾고, 원본으로 읽는다 | 검색은 요약 인덱스로 수행하고, LLM 입력은 원본 청크를 사용한다 |

### 3-2. 역할별 검색 설정

역할 수준에 따라 검색 범위를 차등 적용한다. 높은 의사결정 수준의 역할에는 넓은 컨텍스트를, 실행 수준 역할에는 집중적인 컨텍스트를 제공한다.

| 역할 수준 | Top-K | 검색 도메인 범위 | 컨텍스트 한도 |
|---|---|---|---|
| 전략/의사결정 (예: Chief) | 높음 (참고: 5) | 넓음 (거버넌스, 운영, 기술, 에이전트) | 큼 (참고: 15KB) |
| 중간 관리 (예: Lead) | 중간 (참고: 3) | 보통 (기술, 에이전트, 운영) | 중간 (참고: 10KB) |
| 실행 (예: Member) | 낮음 (참고: 2) | 좁음 (기술, 에이전트) | 작음 (참고: 5KB) |

### 3-3. 단계별 쿼리 유형

각 실행 단계에서 필요한 정보 유형이 다르다. 단계별로 우선 검색 도메인을 설정하여 컨텍스트 정밀도를 높인다.

| 단계 유형 | 주요 질문 | 목적 |
|---|---|---|
| 계획 수립 단계 | 의사결정 범위, 조직 구조, 과거 사례 | 거버넌스/맥락 확보 |
| 실행 단계 | 기술 명세, API 계약, 구현 패턴 | 기술 세부사항 확보 |
| 검토 단계 | 완료 기준, 검증 절차, 품질 메트릭 | 기준/절차 확보 |
| 통합 단계 | 통합 규칙, 배포 절차, 커밋 가이드 | 운영 절차 확보 |

---

## 4) 에이전트 판단 규칙

### 4-1. 새 쿼리 패턴 추가 시점

- 기존 표준 패턴으로 필요한 컨텍스트를 확보할 수 없는 경우
- 새로운 역할이 추가된 경우
- 새로운 실행 단계가 추가된 경우
- 반복적으로 동일한 ad-hoc 쿼리가 발생하는 경우

### 4-2. 검색 스펙 수정 시점

- Top-K 값이 컨텍스트 품질에 영향을 미치는 경우 (과다 또는 부족)
- 새로운 지식 베이스 도메인이 추가된 경우
- 검색 결과의 정밀도(precision)가 목표값 미만으로 떨어진 경우
- 하이브리드 검색 가중치(Dense vs Sparse) 조정이 필요한 경우

### 4-3. 수정 시 필수 확인 사항

1. `context-model/query-patterns.md`의 패턴 매트릭스 정합성 확인
2. `retrieval-specs/hybrid-search-config.md`의 가중치 설정 반영
3. RAG 파이프라인 구현체의 스펙 문서 간 일관성 검증
4. 지식 베이스 인덱싱 설정과의 정합성 확인

---

## 5) 세부 지침 문서 위치

| 문서 | 경로 | 설명 |
|---|---|---|
| 아키텍처 개요 | [`docs/architecture/README.md`](./docs/architecture/README.md) | 전체 구조, 매트릭스, 통합 포인트 |
| 컨텍스트 모델 개요 | [`context-model/overview.md`](./context-model/overview.md) | 컨텍스트 조립 방법론 |
| 쿼리 패턴 | [`context-model/query-patterns.md`](./context-model/query-patterns.md) | 역할 x 단계 x 유형 표준 패턴 |
| 컨텍스트 조립 절차 | [`context-model/context-assembly.md`](./context-model/context-assembly.md) | 단계별 조립 흐름 |
| 하이브리드 검색 설정 | [`retrieval-specs/hybrid-search-config.md`](./retrieval-specs/hybrid-search-config.md) | Dense + Sparse RRF 가중치 |
| 역할별 검색 스펙 | [`retrieval-specs/by-role/`](./retrieval-specs/by-role/) | 역할별 검색 전략 |
| 단계별 검색 스펙 | [`retrieval-specs/by-stage/`](./retrieval-specs/by-stage/) | 단계별 검색 전략 |
| 인제스천 파이프라인 | [`knowledge-base-ops/ingestion-pipeline.md`](./knowledge-base-ops/ingestion-pipeline.md) | KB 인제스천 흐름 |
| 갱신 절차 | [`knowledge-base-ops/update-procedures.md`](./knowledge-base-ops/update-procedures.md) | KB 문서 갱신 규칙 |
| 품질 메트릭 | [`knowledge-base-ops/quality-metrics.md`](./knowledge-base-ops/quality-metrics.md) | 검색 품질 측정 기준 |

---

## 6) 문서 운영 규칙

### 6-1. 파일명 규칙

- 모든 파일명은 `kebab-case`를 사용한다.
- 확장자는 `.md` (Markdown)만 허용한다.
- 이 모듈은 순수 문서/설정 모듈이며, 코드 파일을 포함하지 않는다.

### 6-2. 수정 절차

1. 관련 문서를 수정한다.
2. `docs/architecture/README.md`의 매트릭스/테이블이 수정 내용과 일관되는지 확인한다.
3. 루트 AGENTS.md의 RAG 컨텍스트 모델 섹션과 정합성을 검증한다.
4. 필요 시 인덱스 매니페스트에 엔트리를 추가한다.
5. 인덱싱 CLI를 재실행한다.

### 6-3. SoT 우선순위

- 루트 AGENTS.md의 RAG 컨텍스트 모델 섹션이 최상위 기준이다.
- 이 모듈의 문서는 루트 AGENTS.md의 세부 구현 명세 역할을 한다.
- 충돌 시 루트 AGENTS.md가 우선한다.

---

## 7) 관련 외부 문서

| 문서 | 경로 | 관계 |
|---|---|---|
| 프로젝트 AGENTS.md | [`../AGENTS.md`](../AGENTS.md) | 상위 기준 (SoT) |
| Knowledge Base | [`../knowledge-base/`](../knowledge-base/) | 검색 대상 원본 |
| RAG Engine | [`../rag-engine/`](../rag-engine/) | 검색 파이프라인 구현체 |
| KB RAG 설정 | [`../knowledge-base/_rag-config/`](../knowledge-base/_rag-config/) | 인덱싱 설정 |
