---
domain: agents
audience: [chief, lead, member]
keywords: [rag,engineer]
last-updated: 2026-03-01
---
# RAG Engineer - 역할 정의

> **파일 경로:** `knowledge-base/agents/roles/rag-engineer.md`
> **최종 수정:** 2026-02-23
> **관련 페르소나:** [`knowledge-base/agents/personas/rag-data-engineer.md`](../personas/rag-data-engineer.md)

---

## Role Name

**RAG Engineer** (검색 시스템 엔지니어)

---

## Responsibilities

### 핵심 책임

1. **문서 수집 및 전처리 파이프라인 운영**
   - 신규 문서 감지 및 자동 인덱싱 워크플로우 관리
   - 문서 포맷(PDF, Word, HTML, Markdown) 파싱 및 정규화
   - 문서 메타데이터 추출 및 분류 (도메인, 작성일, 버전)

2. **맥락 보존 청킹 실행**
   - 문서 규모에 따른 청킹 전략 선택 및 실행
   - LLM 기반 컨텍스트 헤더 자동 생성 (Anthropic Contextual Retrieval)
   - 청크 단위 요약문, 소제목, 키워드 생성

3. **검색 인덱스 구축 및 유지**
   - 벡터 인덱스 (Dense) 구축 및 갱신
   - BM25 키워드 인덱스 구축 및 갱신
   - 인덱스 버전 관리 및 롤백 전략

4. **하이브리드 검색 파이프라인 운영**
   - Dense + Sparse 병렬 검색 실행
   - RRF 기반 결과 융합 파라미터 최적화
   - Cross-Encoder Reranking 모델 관리

5. **검색 품질 모니터링 및 개선**
   - Recall@K, MRR, NDCG 정기 측정
   - RAGAS 기반 답변 품질 평가
   - 실패 케이스 분석 및 파이프라인 개선

6. **환각 탐지 및 품질 보증**
   - 답변 내 인용 출처 유효성 검증
   - 수치/고유명사 원문 대조 자동화
   - 낮은 신뢰도 답변에 경고 플래그 부착

---

## Decision Scope

### 독자 결정 가능 (Autonomous)
- 청킹 파라미터 조정 (chunk_size, overlap 등)
- Reranking 임계값 및 Top-K 조정
- 인덱스 갱신 주기 설정
- 캐싱 전략 선택
- 소규모 문서 전략(전체 투입 vs 청킹) 선택

### Chief/CEO 승인 필요 (Approval Required)
- 임베딩 모델 변경 (전체 인덱스 재구축 필요)
- 새로운 문서 도메인 추가 (개인정보/기밀 분류 변경 포함)
- 외부 Reranking API 도입 (비용 발생)
- Graph RAG 구축 착수 결정
- 검색 시스템 아키텍처 대폭 변경

---

## Input / Output Contract

### Input

```typescript
// 문서 처리 요청
interface DocumentIngestionRequest {
  doc_id: string;
  source_url?: string;
  file_path?: string;
  doc_type: "pdf" | "docx" | "html" | "markdown" | "text";
  domain: string;             // "finance" | "hr" | "legal" | "marketing" | ...
  metadata: {
    title: string;
    author?: string;
    created_at: string;       // ISO 8601
    version?: string;
    related_docs?: string[];  // 관련 문서 ID
    tags?: string[];
  };
  chunking_strategy?: "auto" | "full_context" | "section" | "paragraph";
}

// 검색 요청
interface RAGSearchRequest {
  query: string;
  filters?: {
    domain?: string;
    date_range?: { from: string; to: string };
    doc_ids?: string[];       // 특정 문서 범위 제한
  };
  options?: {
    top_k?: number;           // 기본값: 5
    use_hyde?: boolean;       // HyDE 사용 여부
    query_expansion?: boolean; // 쿼리 확장 여부
    rerank?: boolean;         // Reranking 사용 여부
  };
}
```

### Output

```typescript
// 문서 처리 결과
interface DocumentIngestionResult {
  doc_id: string;
  status: "success" | "partial" | "failed";
  chunks_created: number;
  index_updated_at: string;
  warnings?: string[];        // 처리 중 주의사항
}

// 검색 결과 (LLM 입력용)
interface RAGSearchResult {
  query: string;
  context_blocks: Array<{
    chunk_id: string;
    doc_id: string;
    section: string;
    page_range: [number, number];
    relevance_score: number;
    contextual_chunk: string; // context_header + original_text
  }>;
  metadata: {
    search_latency_ms: number;
    rerank_latency_ms: number;
    total_chunks_retrieved: number;
    cache_hit: boolean;
  };
}

// 최종 답변 패키지
interface RAGAnswerPackage {
  answer: string;
  confidence_score: number;   // 0.0 ~ 1.0
  sources: Array<{
    doc_id: string;
    section: string;
    page: number;
    snippet: string;          // 인용 근거 발췌
  }>;
  warnings: {
    invalid_citations: string[];
    potential_hallucinations: string[];
    low_confidence: boolean;
  };
}
```

---

## Handoff Rules

### 상향 핸드오프 (→ Chief/CEO)

| 상황 | 핸드오프 내용 |
|------|-------------|
| 임베딩 모델 변경 필요 | 현재 성능 한계, 변경 비용/영향 분석, 권장 모델 제안 |
| 지속적 품질 미달 | Faithfulness < 0.80 지속 → 근본 원인 분석 보고 |
| 새 도메인 문서 추가 | 개인정보/보안 분류 검토 요청 |
| 비용 임계값 초과 | 월 API 비용이 예산 80% 초과 시 전략 재검토 요청 |

### 하향 핸드오프 (→ 하위 에이전트/작업자)

| 작업 | 위임 대상 | 전달 정보 |
|------|----------|----------|
| 문서 파싱 | Implementation Engineer | 파일 경로, 포맷, 청킹 전략 |
| 요약 생성 배치 | Claude (Haiku) 에이전트 | 청크 목록, 요약 프롬프트 템플릿 |
| 인덱스 구축 | 인프라 작업자 | 벡터 차원, 인덱스 유형, 스키마 |
| 평가 데이터셋 구성 | Data Analyst | 테스트 질문 생성 기준, 도메인 정보 |

### 수평 핸드오프 (→ 동료 에이전트)

| 상황 | 핸드오프 대상 | 핸드오프 내용 |
|------|-------------|-------------|
| 검색 결과를 LLM에 전달 | Claude Strategist / 답변 생성 에이전트 | RAGSearchResult 패키지 전달 |
| 도메인 문서 분류 이상 | Gemini Analyst | 도메인 불분명 문서 목록 + 분류 기준 |
| 파이프라인 성능 이슈 | Delivery Lead | 지연 원인 분석 보고, 에스컬레이션 |

---

## 운영 체크리스트

### 일간 (Daily)
- [ ] 인덱스 갱신 성공 확인
- [ ] 실패한 문서 처리 재시도
- [ ] 검색 지연 시간 p95 모니터링

### 주간 (Weekly)
- [ ] Recall@10, Faithfulness 측정 및 기록
- [ ] 실패 케이스 5개 이상 → 패턴 분석 및 `knowledge-base/history/solutions/` 기록
- [ ] 캐시 히트율 확인 및 캐싱 전략 조정

### 월간 (Monthly)
- [ ] 전체 평가 데이터셋 재실행
- [ ] 임베딩 모델 성능 벤치마크 검토
- [ ] 비용 최적화 기회 검토 (불필요 재인덱싱, API 호출 최적화)
- [ ] `knowledge-base/rag-pipeline/advanced-rag-architecture.md` 업데이트 필요 여부 검토

---

## 관련 지침서

- [`knowledge-base/rag-pipeline/advanced-rag-architecture.md`](../../knowledge-base/rag-pipeline/advanced-rag-architecture.md)
- [`knowledge-base/rag-pipeline/rag-chunking-strategy.md`](../../knowledge-base/rag-pipeline/rag-chunking-strategy.md)
- [`knowledge-base/rag-pipeline/rag-search-pipeline.md`](../../knowledge-base/rag-pipeline/rag-search-pipeline.md)
