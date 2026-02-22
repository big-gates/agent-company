# RAG 품질 측정 지표 및 목표값

> **최종 수정:** 2026-02-23
> **참조:** `rag-pipeline/rag-search-pipeline.md` 섹션 6

---

## 품질 지표 체계

RAG 시스템 품질은 **검색 품질**, **답변 품질**, **시스템 성능** 3개 레이어로 측정한다.

---

## 1. 검색 품질 지표

| 지표 | 설명 | 목표값 | 측정 방법 |
|------|------|--------|---------|
| **Recall@K** | 실제 관련 청크 중 Top-K에 포함된 비율 | ≥ 0.85 at K=10 | 골든셋 평가 |
| **MRR** | Mean Reciprocal Rank (첫 관련 청크 순위) | ≥ 0.75 | 골든셋 평가 |
| **NDCG@K** | 순위 고려 관련성 점수 | ≥ 0.80 at K=10 | 골든셋 평가 |
| **Precision@K** | Top-K 중 실제 관련 청크 비율 | ≥ 0.70 at K=5 | 골든셋 평가 |

```python
# 검색 품질 자동 평가
def evaluate_retrieval(test_queries: list, k: int = 10) -> dict:
    results = {}
    for query in test_queries:
        retrieved = rag_search(query.text, top_k=k)
        results[query.id] = {
            "recall": recall_at_k(retrieved, query.relevant_chunks, k),
            "mrr": mean_reciprocal_rank(retrieved, query.relevant_chunks),
            "ndcg": ndcg_at_k(retrieved, query.relevant_chunks, k),
            "precision": precision_at_k(retrieved, query.relevant_chunks, 5)
        }
    return aggregate_metrics(results)
```

---

## 2. 답변 품질 지표 (RAGAS 기준)

| 지표 | 설명 | 목표값 |
|------|------|--------|
| **Faithfulness** | 답변이 컨텍스트에 근거하는 비율 | ≥ 0.90 |
| **Answer Relevancy** | 답변이 질문에 적합한 비율 | ≥ 0.85 |
| **Hallucination Rate** | 컨텍스트에 없는 정보 포함 비율 | ≤ 0.05 |
| **Context Recall** | 답변에 필요한 컨텍스트 커버리지 | ≥ 0.80 |

---

## 3. 시스템 성능 지표

| 지표 | 목표값 |
|------|--------|
| 검색 레이턴시 P95 | ≤ 500ms |
| Reranking 레이턴시 P95 | ≤ 800ms |
| 전체 파이프라인 P95 | ≤ 3,000ms |
| 캐시 히트율 | ≥ 0.40 |
| 인덱스 커버리지 | = 1.0 (모든 KB 문서 인덱싱) |

---

## 4. KB 인제스천 품질 검증

### 청킹 품질 체크

```python
INGESTION_QUALITY_CHECKS = {
    "chunk_size_distribution": {
        "min": 100,      # 최소 청크 크기
        "max": 1024,     # 최대 청크 크기
        "target_mean": 512,
        "alert_if_stdev_gt": 200
    },
    "context_header_coverage": {
        "target": 1.0,   # 모든 청크에 컨텍스트 헤더
        "min_acceptable": 0.98
    },
    "summary_quality": {
        "max_length": 200,
        "min_keyword_count": 2,
        "number_preservation_rate": ">= 0.95"
    },
    "embedding_dimension_check": {
        "expected": 3072,  # text-embedding-3-large
        "zero_vector_threshold": 0.001  # 이 비율 초과 시 경고
    }
}
```

### 도메인 커버리지 체크

```python
def check_domain_coverage() -> dict:
    """
    index-manifest.yaml의 예상 문서 수 vs 실제 인덱싱된 문서 수 비교
    """
    manifest = load_manifest()
    coverage = {}
    for domain, expected_count in manifest.stats.by_domain.items():
        actual = db.count_indexed_docs(domain=domain)
        coverage[domain] = {
            "expected": expected_count,
            "actual": actual,
            "coverage_rate": actual / expected_count,
            "status": "OK" if actual >= expected_count else "MISSING"
        }
    return coverage
```

---

## 5. 역할별 검색 품질 골든셋

각 역할×단계 조합에 대한 테스트 쿼리셋을 유지한다:

```yaml
golden_set:
  chief_plan:
    queries:
      - text: "Chief의 의사결정 범위와 CEO 에스컬레이션 기준은?"
        relevant_chunks: ["governance-chief-charter", "governance-approval-delegation"]
      - text: "Lead 에이전트 배정 기준"
        relevant_chunks: ["governance-role-capacity", "role-delivery-lead"]

  member_work:
    queries:
      - text: "Rust MCP 서버 아키텍처 규칙"
        relevant_chunks: ["tech-mcp-server", "tech-architecture"]
      - text: "API 엔드포인트 설계 규칙"
        relevant_chunks: ["tech-api-contract"]
```

---

## 6. 알림 기준

```yaml
alerts:
  critical:
    - metric: "hallucination_rate"
      threshold: "> 0.10"
      action: "즉시 파이프라인 중단, 팀 알림"

  warning:
    - metric: "recall_at_10"
      threshold: "< 0.80"
      action: "재인덱싱 및 가중치 재조정 검토"

    - metric: "total_pipeline_p95"
      threshold: "> 5000ms"
      action: "Reranking 타임아웃 설정 검토"

    - metric: "cache_hit_rate"
      threshold: "< 0.30"
      action: "캐시 TTL 설정 검토"
```

---

## 관련 문서

- [`ingestion-pipeline.md`](./ingestion-pipeline.md)
- [`update-procedures.md`](./update-procedures.md)
- [`../../knowledge-base/rag-pipeline/rag-search-pipeline.md`](../../knowledge-base/rag-pipeline/rag-search-pipeline.md)
