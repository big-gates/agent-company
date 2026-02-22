# RAG 하이브리드 검색 파이프라인 지침

> **참조:** `advanced-rag-architecture.md`의 2~3단계 세부 구현 지침
> **최종 수정:** 2026-02-23

---

## 핵심 설계 원칙

> **"요약으로 찾고, 원본으로 읽는다 (Search by Summary, Read by Original)"**

검색 단계에서는 가볍고 빠른 **요약문/소제목** 기반으로 후보를 선별하고,
LLM에게 최종 컨텍스트를 전달할 때는 반드시 **원본 단락 전체**를 제공한다.
이는 검색 속도와 답변 품질을 동시에 최적화하는 핵심 구조다.

---

## 파이프라인 전체 흐름

```
사용자 질문
    │
    ▼
┌─────────────────────┐
│  질문 전처리        │  ← 의도 분류, HyDE, 쿼리 확장
└──────────┬──────────┘
           │
    ┌──────┴──────┐
    │             │
    ▼             ▼
┌─────────┐  ┌─────────┐
│ Dense   │  │ Sparse  │   ← 병렬 실행
│ Search  │  │ Search  │
│ (벡터)  │  │ (BM25)  │
└────┬────┘  └────┬────┘
     │             │
     └──────┬──────┘
            │
            ▼
┌─────────────────────┐
│  결과 융합 (RRF)    │  ← Reciprocal Rank Fusion
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│  Reranking          │  ← Cross-Encoder 재점수화
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│  원본 단락 로드     │  ← chunk_id → original_text
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│  LLM 답변 생성      │
└─────────────────────┘
```

---

## 1. 질문 전처리

### 1-1. 의도 분류

```python
QUERY_TYPES = {
    "factual": "단일 사실 조회 (누가/언제/얼마나)",
    "analytical": "분석/비교 요청 (왜/어떻게/비교하면)",
    "summarization": "요약 요청 (전반적으로/전체적으로)",
    "procedural": "절차 조회 (어떻게 하는가)"
}

# 의도에 따라 검색 파라미터 조정
QUERY_CONFIG = {
    "factual":       {"top_k": 3,  "rerank_top_n": 3,  "dense_weight": 0.4, "sparse_weight": 0.6},
    "analytical":    {"top_k": 8,  "rerank_top_n": 5,  "dense_weight": 0.6, "sparse_weight": 0.4},
    "summarization": {"top_k": 10, "rerank_top_n": 7,  "dense_weight": 0.7, "sparse_weight": 0.3},
    "procedural":    {"top_k": 5,  "rerank_top_n": 4,  "dense_weight": 0.5, "sparse_weight": 0.5},
}
```

### 1-2. HyDE (Hypothetical Document Embeddings)

```
문제: 짧은 질문("Q3 마케팅 예산?")과 긴 문서 단락 사이의 임베딩 공간 불일치

해결: 질문을 그대로 검색하지 않고, LLM이 가상의 답변을 생성한 후 그 답변으로 검색

흐름:
  질문: "2024년 Q3 마케팅 예산 집행 현황은?"
    │
    ▼ (LLM 호출 - 가상 답변 생성)
  가상 답변: "2024년 Q3 마케팅 예산 집행률은 약 85%였으며,
             디지털 채널에 60% 집중, SNS 광고비 전년 대비 20% 증가..."
    │
    ▼ (임베딩)
  가상 답변 벡터 → Dense 검색에 사용

이점: 실제 문서와 유사한 형태의 텍스트로 검색 → 의미 유사도 대폭 향상
비용: LLM 1회 추가 호출 (단, 소형 모델 가능)
```

### 1-3. 쿼리 확장 (Multi-Query)

```python
def expand_query(original_query: str, n_variants: int = 3) -> list[str]:
    """
    동일한 질문을 다양한 표현으로 확장하여 검색 다양성 확보
    예: "Q3 마케팅 지출" → ["Q3 광고비", "3분기 마케팅 예산", "마케팅 비용 현황"]
    """
    prompt = f"""
    다음 질문을 의미는 동일하지만 표현이 다른 {n_variants}가지 버전으로 작성하라.
    질문: {original_query}
    출력: JSON 배열 ["변형1", "변형2", "변형3"]
    """
    variants = llm_call(prompt)
    return [original_query] + variants  # 원본 + 변형들
```

---

## 2. 하이브리드 검색

### 2-1. Dense Search (의미 기반)

```python
def dense_search(query_vector, top_n=20, filters=None):
    """
    벡터 유사도 검색 - 의미적으로 관련된 청크 탐색
    대상 인덱스: summary_embedding (요약문 기반 임베딩)
    """
    results = vector_db.search(
        query_vector=query_vector,
        top_k=top_n,
        filter=filters,  # 도메인, 날짜 범위 등 메타데이터 필터
        metric="cosine"
    )
    return [(chunk_id, score) for chunk_id, score in results]

# 권장 임베딩 모델:
# - OpenAI text-embedding-3-large (고품질)
# - Cohere embed-multilingual-v3 (한국어 강점)
# - BGE-m3 (오픈소스, 다국어)
```

### 2-2. Sparse Search (키워드 기반)

```python
def sparse_search(keywords, query_text, top_n=20, filters=None):
    """
    BM25 키워드 검색 - 정확한 명칭/수치/고유명사 탐색
    대상 인덱스: subtitle + keywords + original_text
    """
    results = bm25_engine.search(
        query=query_text,
        boost_fields={"subtitle": 3.0, "keywords": 2.0, "original_text": 1.0},
        top_n=top_n,
        filter=filters
    )
    return [(chunk_id, score) for chunk_id, score in results]

# 권장 엔진: Elasticsearch / OpenSearch / BM25S (경량 Python)
```

### 2-3. 결과 융합 (RRF - Reciprocal Rank Fusion)

```python
def reciprocal_rank_fusion(
    dense_results: list,
    sparse_results: list,
    k: int = 60,
    dense_weight: float = 0.5,
    sparse_weight: float = 0.5
) -> list:
    """
    두 검색 결과를 순위 기반으로 융합
    RRF 공식: score = Σ weight_i / (k + rank_i)

    k=60: 낮은 순위 결과의 영향을 완화하는 상수 (기본값)
    """
    scores = {}

    for rank, (chunk_id, _) in enumerate(dense_results, 1):
        scores[chunk_id] = scores.get(chunk_id, 0) + dense_weight / (k + rank)

    for rank, (chunk_id, _) in enumerate(sparse_results, 1):
        scores[chunk_id] = scores.get(chunk_id, 0) + sparse_weight / (k + rank)

    return sorted(scores.items(), key=lambda x: x[1], reverse=True)

# 가중치 가이드라인:
# 사실 조회 → sparse 비중 높임 (정확한 명칭 중요)
# 개념 분석 → dense 비중 높임 (의미 유사도 중요)
# 기본값: 50:50 (대부분 케이스에 안정적)
```

---

## 3. Reranking / Filtering

### 3-1. Cross-Encoder Reranking

```python
def cross_encoder_rerank(query, candidate_chunks, top_n=5):
    """
    Cross-Encoder: 질문과 청크를 함께 입력 → 관련성 정밀 판단
    Bi-Encoder(벡터 검색)보다 느리지만 훨씬 정확

    대상 텍스트: chunk의 summary (속도 우선) 또는 contextual_chunk (정확도 우선)
    """
    pairs = [(query, chunk.summary) for chunk in candidate_chunks]
    scores = cross_encoder_model.predict(pairs)

    ranked = sorted(
        zip(candidate_chunks, scores),
        key=lambda x: x[1],
        reverse=True
    )
    return [chunk for chunk, score in ranked[:top_n] if score > RELEVANCE_THRESHOLD]

# 권장 모델:
# - Cohere Rerank (API)
# - BGE-reranker-large (오픈소스)
# - ms-marco-MiniLM-L-6-v2 (경량 오픈소스)

RELEVANCE_THRESHOLD = 0.3  # 이 점수 미만은 제거
```

### 3-2. 다양성 보장 (MMR - Max Marginal Relevance)

```python
def mmr_filter(query_vector, candidate_chunks, top_n=5, lambda_=0.7):
    """
    동일 문서/섹션에서 청크가 과도하게 집중되는 현상 방지
    lambda_: 관련성(1.0) vs 다양성(0.0) 균형 조정
    """
    selected = []
    remaining = list(candidate_chunks)

    while len(selected) < top_n and remaining:
        if not selected:
            # 첫 번째: 가장 관련성 높은 청크 선택
            best = max(remaining, key=lambda c: c.relevance_score)
        else:
            # 이후: 관련성은 높지만 이미 선택된 것과 중복 최소화
            best = max(remaining, key=lambda c:
                lambda_ * c.relevance_score -
                (1 - lambda_) * max(similarity(c, s) for s in selected)
            )
        selected.append(best)
        remaining.remove(best)

    return selected
```

### 3-3. 필터링 체크리스트

```python
FILTERING_RULES = {
    "min_relevance_score": 0.3,      # 최소 관련성 점수
    "max_same_doc_ratio": 0.6,       # 동일 문서 청크 비율 상한 (60%)
    "max_same_section_count": 2,     # 동일 섹션 청크 수 상한
    "date_recency_boost": True,      # 최신 문서 가중치 부여 여부
    "deprecated_chunk_exclude": True # deprecated 청크 제외
}
```

---

## 4. 원본 단락 로드 (Read by Original)

### 4-1. 원본 로드 원칙

```
핵심 규칙:
  ① 검색 인덱스: summary + summary_embedding (가볍고 빠름)
  ② LLM 입력:   contextual_chunk = context_header + original_text (완전한 맥락)

절대 금지:
  - 요약문을 LLM에게 직접 전달하는 것
  - 컨텍스트 헤더 없이 원본 청크만 전달하는 것
```

### 4-2. 컨텍스트 조립

```python
def build_llm_context(selected_chunk_ids, query):
    """
    선별된 청크 ID → 원본 단락 로드 → LLM 프롬프트 조립
    """
    chunks = db.fetch_chunks(selected_chunk_ids)

    # 관련성 점수 기준으로 정렬 (가장 관련성 높은 것 앞/뒤 배치 - Lost in Middle 방어)
    chunks = sandwich_ordering(chunks)  # 고관련성을 앞/뒤, 저관련성을 중간

    context_blocks = []
    for i, chunk in enumerate(chunks, 1):
        block = f"""
[참고 문서 {i}]
출처: {chunk.doc_id} / {chunk.section_path} / 페이지 {chunk.page_start}~{chunk.page_end}
작성일: {chunk.doc_date}

{chunk.contextual_chunk}
"""
        context_blocks.append(block)

    return "\n---\n".join(context_blocks)


def sandwich_ordering(chunks):
    """
    Lost-in-Middle 방어: 고관련성 청크를 앞뒤에, 저관련성을 중간에 배치
    """
    sorted_chunks = sorted(chunks, key=lambda c: c.relevance_score, reverse=True)
    result = []
    for i, chunk in enumerate(sorted_chunks):
        if i % 2 == 0:
            result.insert(0, chunk)   # 앞에 삽입
        else:
            result.append(chunk)      # 뒤에 추가
    return result
```

---

## 5. 최종 답변 생성 프롬프트

### 5-1. 시스템 프롬프트

```
당신은 기업 내부 문서를 기반으로 정확하고 신뢰할 수 있는 답변을 제공하는 AI 어시스턴트입니다.

핵심 규칙:
1. 제공된 문서 내용만을 근거로 답변하라.
2. 모든 주요 사실에 대해 [출처: 문서명, 섹션, 페이지] 형식으로 인용하라.
3. 문서에 없는 내용은 절대 추측하거나 추론하지 말라.
4. 확인할 수 없는 내용은 "문서에서 확인되지 않습니다"라고 명시하라.
5. 수치, 날짜, 고유명사는 문서와 정확히 일치하도록 인용하라.
```

### 5-2. 답변 품질 검증

```python
def post_process_answer(answer, context_chunks):
    """답변 후처리 및 품질 검증"""

    # 1. 출처 검증: 인용된 출처가 실제 컨텍스트에 있는가?
    cited_sources = extract_citations(answer)
    valid_sources = {chunk.doc_id for chunk in context_chunks}
    invalid_citations = cited_sources - valid_sources

    # 2. 수치 검증: 답변의 수치가 원문에 등장하는가?
    answer_numbers = extract_numbers(answer)
    source_numbers = extract_numbers_from_chunks(context_chunks)
    hallucinated_numbers = answer_numbers - source_numbers

    # 3. 신뢰도 점수 계산
    confidence = calculate_confidence(
        rerank_scores=[c.relevance_score for c in context_chunks],
        citation_validity=len(invalid_citations) == 0,
        number_validity=len(hallucinated_numbers) == 0
    )

    return {
        "answer": answer,
        "confidence_score": confidence,
        "warnings": {
            "invalid_citations": list(invalid_citations),
            "potential_hallucinations": list(hallucinated_numbers)
        },
        "sources": [
            {"doc_id": c.doc_id, "section": c.section_path, "page": c.page_start}
            for c in context_chunks
        ]
    }
```

---

## 6. 성능 평가 지표

```yaml
# 검색 품질 지표
retrieval_metrics:
  recall_at_k:
    description: "실제 관련 청크 중 검색된 비율"
    target: ">= 0.85 at K=10"
  mrr:
    description: "Mean Reciprocal Rank - 첫 관련 청크 순위"
    target: ">= 0.75"
  ndcg_at_k:
    description: "순위 고려 관련성 점수"
    target: ">= 0.80 at K=10"

# 답변 품질 지표
answer_metrics:
  faithfulness:
    description: "답변이 컨텍스트에 근거하는 비율 (RAGAS)"
    target: ">= 0.90"
  answer_relevancy:
    description: "답변이 질문에 적합한 비율"
    target: ">= 0.85"
  hallucination_rate:
    description: "컨텍스트에 없는 정보 포함 비율"
    target: "<= 0.05"

# 시스템 성능 지표
system_metrics:
  search_latency_p95: "<= 500ms"
  rerank_latency_p95: "<= 800ms"
  total_pipeline_p95: "<= 3000ms"
  cache_hit_rate: ">= 0.40"
```

---

## 7. 장애 대응 (Fallback)

```python
FALLBACK_STRATEGY = {
    "no_results": {
        "action": "쿼리 완화 후 재시도 (필터 제거, top_k 증가)",
        "message": "관련 문서를 찾지 못했습니다. 더 넓은 범위로 재검색합니다."
    },
    "low_confidence": {
        "threshold": 0.5,
        "action": "낮은 신뢰도 경고와 함께 답변 제공",
        "message": "확인된 정보가 부족하여 답변의 정확도가 낮을 수 있습니다."
    },
    "conflicting_sources": {
        "action": "충돌하는 정보를 모두 제시하고 출처 명시",
        "message": "문서 간 상충되는 내용이 발견되었습니다."
    },
    "rerank_timeout": {
        "action": "Reranking 생략, 융합 점수 기준 Top-K 사용",
        "message": "재순위화 단계 타임아웃. 기본 검색 결과를 사용합니다."
    }
}
```
