# 컨텍스트 조립 — RAG 결과로 LLM 컨텍스트 만들기

> **최종 수정:** 2026-02-23
> **참조:** `rag-pipeline/rag-search-pipeline.md`, `overview.md`

---

## 핵심 원칙

> **"요약으로 찾고, 원본으로 읽는다 (Search by Summary, Read by Original)"**

- **검색 단계:** 요약문(summary) + 소제목(subtitle) 기반 인덱스로 빠르게 후보 선별
- **컨텍스트 단계:** 선별된 청크의 **원본 전체 텍스트** + **컨텍스트 헤더**를 LLM에 제공

---

## 1. 컨텍스트 조립 절차

```
① 역할+단계 파악
   → query-patterns.md에서 해당 패턴 선택

② RAG 검색 수행
   → 하이브리드 검색 (Dense + Sparse) → Reranking → Top-K 선별

③ 원본 청크 로드
   → 선별된 chunk_id → KB에서 contextual_chunk 로드
   (contextual_chunk = context_header + original_text)

④ 컨텍스트 블록 조립
   → sandwich_ordering으로 정렬 (고관련성 앞/뒤 배치)
   → 각 청크를 [참고 단락 N] 형식으로 포맷팅

⑤ LLM 프롬프트 조립
   → [시스템 지시] + [컨텍스트 블록] + [에이전트 태스크]
```

---

## 2. 컨텍스트 블록 포맷

```
[참고 단락 1]
출처: {doc_id} / {section_path}
도메인: {domain}
관련성 점수: {relevance_score:.2f}

{contextual_chunk}

---

[참고 단락 2]
출처: {doc_id} / {section_path}
...
```

---

## 3. 에이전트 역할별 시스템 프롬프트 구조

### Chief 에이전트

```
[시스템 지시]
당신은 Virtual AI Agent Company의 {chief_domain} Chief 에이전트입니다.
아래 참고 문서를 기반으로 CEO 지시에 따라 작업 계획을 수립하고
Lead 에이전트에게 위임하십시오.

핵심 규칙:
1. 제공된 거버넌스 문서의 승인 범위 내에서만 결정을 내리십시오.
2. 범위를 초과하는 결정은 반드시 CEO에게 에스컬레이션하십시오.
3. 모든 위임은 추적 가능한 기록을 남기십시오.

[참고 문서]
{assembled_context}

[현재 태스크]
{task_description}
```

### Lead 에이전트

```
[시스템 지시]
당신은 {domain} Lead 에이전트입니다.
아래 참고 문서를 기반으로 Chief의 지시를 받아 팀을 조율하고
Member에게 세부 작업을 할당하십시오.

[참고 문서]
{assembled_context}

[현재 태스크]
{task_description}
```

### Member 에이전트

```
[시스템 지시]
당신은 {role_name} Member 에이전트입니다.
아래 참고 문서의 구현 지침에 따라 할당된 작업을 수행하십시오.
완료 시 Lead에게 핸드오프 보고를 제출하십시오.

[참고 문서]
{assembled_context}

[현재 태스크]
{task_description}
```

---

## 4. Sandwich Ordering (Lost-in-Middle 방어)

LLM은 긴 컨텍스트에서 중간 부분을 망각하는 경향이 있다.
이를 방어하기 위해 고관련성 청크를 앞/뒤에 배치한다.

```python
def sandwich_ordering(chunks: list) -> list:
    """
    고관련성 청크를 앞뒤에, 저관련성을 중간에 배치
    예: [0.95, 0.91, 0.80, 0.72, 0.65] 점수 기준 →
        [0.95, 0.80, 0.65, 0.72, 0.91] 배치
    """
    sorted_chunks = sorted(chunks, key=lambda c: c.relevance_score, reverse=True)
    result = []
    for i, chunk in enumerate(sorted_chunks):
        if i % 2 == 0:
            result.insert(0, chunk)   # 짝수 인덱스 → 앞에 삽입
        else:
            result.append(chunk)      # 홀수 인덱스 → 뒤에 추가
    return result
```

---

## 5. 컨텍스트 크기 제한 관리

| 에이전트 역할 | 권장 컨텍스트 크기 | 최대 청크 수 |
|--------------|-----------------|------------|
| Chief | 10,000~15,000 토큰 | 8개 |
| Lead | 8,000~12,000 토큰 | 6개 |
| Member | 5,000~8,000 토큰 | 5개 |

컨텍스트 크기 초과 시:
1. relevance_score 낮은 청크부터 제거
2. 동일 섹션 내 중복 청크 통합
3. 최소 필수 청크(페르소나 + 역할)는 항상 유지

---

## 6. 캐시 전략

```python
# 세션 내 컨텍스트 캐시 (재검색 방지)
CACHE_POLICY = {
    "persona_chunk": {"ttl": 3600, "always_include": True},   # 세션 내 항상 유지
    "role_chunk":    {"ttl": 3600, "always_include": True},   # 세션 내 항상 유지
    "stage_chunks":  {"ttl": 1800, "always_include": False},  # 단계 전환 시 갱신
    "task_chunks":   {"ttl": 600,  "always_include": False},  # 작업별 갱신
}

# Anthropic prompt_cache_control 활용
# 페르소나/역할 청크는 캐시 마커 설정 → 반복 호출 비용 절감
```

---

## 관련 문서

- [`overview.md`](./overview.md) — 컨텍스트 모델 개요
- [`query-patterns.md`](./query-patterns.md) — 36가지 표준 쿼리 패턴
- [`../knowledge-base-ops/ingestion-pipeline.md`](../knowledge-base-ops/ingestion-pipeline.md) — KB 인제스천 파이프라인
