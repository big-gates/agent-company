# 하이브리드 검색 설정

> **최종 수정:** 2026-02-23
> **참조:** `rag-pipeline/rag-search-pipeline.md`

---

## 하이브리드 검색 원리

Dense(의미 기반) + Sparse(키워드 기반) 검색을 병렬 수행 후 RRF로 융합한다.

```
Dense Search  (쿼리 벡터 ↔ summary_embedding)
     +
Sparse Search (키워드 ↔ BM25 인덱스)
     ↓
RRF 융합 (Reciprocal Rank Fusion)
     ↓
Cross-Encoder Reranking
     ↓
Top-K 청크 선별
```

---

## 전역 기본값

```yaml
hybrid_search_defaults:
  rrf_k: 60                    # RRF 상수 (낮은 순위 영향 완화)
  dense_weight: 0.5
  sparse_weight: 0.5
  rerank_model: "cohere-rerank-v3"
  relevance_threshold: 0.3     # 이 점수 미만 청크 제거
  max_same_doc_ratio: 0.6      # 동일 문서 청크 비율 상한
  max_same_section_count: 2    # 동일 섹션 청크 수 상한
  mmr_lambda: 0.7              # 관련성 vs 다양성 균형
```

---

## 쿼리 유형별 Dense/Sparse 가중치

| 쿼리 유형 | Dense | Sparse | 근거 |
|----------|-------|--------|------|
| **사실 조회** (factual) | 0.4 | 0.6 | 정확한 명칭/수치 검색 중요 |
| **분석 요청** (analytical) | 0.6 | 0.4 | 개념/의미 유사도 중요 |
| **요약 요청** (summarization) | 0.7 | 0.3 | 전체적 의미 파악 |
| **절차 조회** (procedural) | 0.5 | 0.5 | 균형 (키워드+의미 모두 중요) |
| **패턴 탐색** (pattern) | 0.7 | 0.3 | 의미적 유사성이 핵심 |

---

## 도메인별 검색 가중치 오버라이드

```yaml
domain_weight_overrides:
  governance:
    # 헌장/규칙 문서: 정확한 키워드 검색이 중요
    dense_weight: 0.4
    sparse_weight: 0.6
    boost_fields:
      - {field: "keywords", boost: 2.5}
      - {field: "subtitle", boost: 3.0}

  technical:
    # 기술 문서: 코드 패턴은 키워드, 개념은 Dense
    dense_weight: 0.5
    sparse_weight: 0.5
    boost_fields:
      - {field: "code_snippets", boost: 2.0}  # 코드 블록 부스트

  history:
    # 히스토리: 의미적 유사성으로 패턴 매칭
    dense_weight: 0.7
    sparse_weight: 0.3
    date_recency_boost: true
    recency_boost_factor: 1.2   # 최신 문서 20% 점수 부스트

  rag_pipeline:
    # RAG 설계 문서: 기술 용어 정확도 + 의미 균형
    dense_weight: 0.5
    sparse_weight: 0.5
```

---

## Top-K 가이드라인

| 상황 | Top-K | 이유 |
|------|-------|------|
| 세션 초기화 (페르소나/역할) | 1~2 | 정확한 문서 하나만 필요 |
| 단계 전환 (지침 확인) | 3~4 | 핵심 지침 몇 개 |
| 기술 레퍼런스 (구현 중) | 4~6 | 다양한 기술 맥락 |
| 패턴 탐색 (히스토리) | 5~8 | 다양한 과거 사례 |
| 요약/분석 (전체 파악) | 7~10 | 넓은 커버리지 |

---

## Reranking 설정

```yaml
reranking_config:
  model: "cohere-rerank-v3"
  fallback_model: "bge-reranker-large"   # API 타임아웃 시 로컬 모델 폴백
  timeout_ms: 800
  rerank_target: "summary"               # 속도 우선 (summary 기준 재랭킹)
  # 정확도 우선 시: "contextual_chunk"

  fallback_on_timeout:
    enabled: true
    use_rrf_scores: true    # 타임아웃 시 RRF 점수 그대로 사용
```

---

## 관련 문서

- [`../../knowledge-base/_rag-config/chunking-rules.yaml`](../../knowledge-base/_rag-config/chunking-rules.yaml)
- [`../../knowledge-base/rag-pipeline/rag-search-pipeline.md`](../../knowledge-base/rag-pipeline/rag-search-pipeline.md)
