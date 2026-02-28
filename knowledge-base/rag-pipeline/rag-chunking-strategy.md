---
domain: rag-pipeline
audience: [chief, lead, member]
keywords: [rag,chunking,strategy]
last-updated: 2026-03-01
---
# RAG 청킹 전략 및 맥락 보존 지침

> **참조:** `advanced-rag-architecture.md`의 1단계 세부 구현 지침
> **최종 수정:** 2026-02-23

---

## 핵심 문제: 왜 청킹이 어려운가?

```
나쁜 예 (Naive RAG):
  "2024년 Q3 마케팅 예산 집행률은 87%였다."
  → 이 청크만 보면 맥락 없음. 87%가 좋은가? 목표 대비? 어느 사업부?

좋은 예 (Contextual Chunking):
  [컨텍스트 헤더]
  "이 내용은 A기업 2024 사업보고서의 '3.2 마케팅 성과 분석' 섹션으로,
   전체 문서의 경영 실적 파트 중 마케팅 부문 세부 지출을 다룬다.
   앞 단락에서는 전체 마케팅 예산 계획(목표 집행률 90%)을 언급했으며,
   이후에는 채널별 ROI 분석으로 이어진다."
  [원본 청크]
  "2024년 Q3 마케팅 예산 집행률은 87%였다..."
```

---

## 1. 컨텍스트 헤더 생성 (Anthropic Contextual Retrieval 방식)

### 1-1. 헤더 생성 프롬프트

```
시스템: 당신은 문서 분석 전문가입니다.

입력:
  전체 문서: {document_full_text}  # 또는 문서 구조 요약
  현재 청크: {chunk_text}
  청크 위치: {section_path} / 페이지 {page_start}~{page_end}

지시:
  아래 현재 청크가 전체 문서에서 어떤 맥락과 역할을 가지는지
  2~4문장으로 간결하게 설명하는 '컨텍스트 헤더'를 작성하라.
  포함 요소:
    1. 이 청크가 속한 문서명과 섹션/주제
    2. 전체 문서에서 이 청크의 위치와 역할
    3. 직전 단락과의 연결 관계 (있으면)
    4. 이후 내용과의 연결 관계 (있으면)

출력 형식 (JSON):
  {
    "context_header": "...",
    "subtitle": "섹션 소제목 (15자 이내)",
    "summary": "내용 요약 (50자 이내)",
    "keywords": ["키워드1", "키워드2", ...]
  }
```

### 1-2. 헤더 생성 비용 최적화

대규모 문서의 경우 전체 문서를 매 청크마다 프롬프트에 투입하면 비용이 폭증한다.

**최적화 전략:**

```
옵션 A - 문서 구조 요약 활용 (권장):
  1. 문서 전체를 LLM으로 1회 구조 분석 → 계층 구조 JSON 생성
  2. 각 청크 헤더 생성 시 전체 문서 대신 "구조 요약 + 인접 섹션"만 투입
  비용: 문서당 1회 고비용 + 청크당 저비용

옵션 B - 배치 처리:
  동일 섹션 내 청크들은 섹션 컨텍스트를 재활용
  첫 청크만 전체 맥락 분석, 이후 청크는 델타만 업데이트

옵션 C - 캐싱:
  prompt_cache_control 활용 (Anthropic API)
  동일 문서 반복 처리 시 90%+ 토큰 절감
```

---

## 2. 청킹 크기 기준

### 2-1. 기본 청킹 파라미터

```yaml
# 단락 단위 청킹 기본값
chunk_size: 512        # 토큰 기준 (영어), 한국어는 약 300자
chunk_overlap: 64      # 앞뒤 오버랩 (맥락 연속성 보장)
min_chunk_size: 100    # 너무 작은 청크 병합
max_chunk_size: 1024   # 너무 큰 청크 강제 분할

# 섹션 단위 청킹 (중규모 문서)
section_chunk_size: 2048
section_overlap: 128
```

### 2-2. 청크 오버랩의 중요성

오버랩(`chunk_overlap=64`)은 청크 경계의 의미 손실을 줄이기 위한 필수 장치다.

1. 청크 1의 끝부분 일부를 오버랩 구간으로 유지한다.
2. 동일 구간을 청크 2 시작부분에 다시 포함한다.
3. 경계에서 문장이 끊겨도 어느 청크가 검색되든 완전한 문장을 복구할 수 있다.

---

## 3. 문서 규모별 전략

### 3-1. 소규모 문서 (< 50페이지 / < 100,000 토큰)

**전략: 전체 문서 컨텍스트 윈도우 직접 투입**

```
장점: 청킹, 검색 단계 생략 → 가장 정확한 맥락 유지
단점:
  - 비용 증가 (매 질문마다 전체 문서 투입)
  - "Lost in the Middle" 현상: LLM이 긴 문서 중간 내용을 망각 (성능 30% 하락)
```

**방어 로직:**

```python
def prepare_full_context(document, query):
    """소규모 문서 전체 투입 시 Lost-in-Middle 방어"""

    # 1. 관련성 기반 섹션 재정렬
    sections = split_by_section(document)
    scored = [(score_relevance(s, query), s) for s in sections]
    scored.sort(reverse=True)

    # 2. 가장 관련성 높은 섹션을 앞/뒤에 배치 (중간 회피)
    n = len(scored)
    reordered = []
    top_half = scored[:n//2]
    bottom_half = scored[n//2:]

    # 홀수: 앞에 배치, 짝수: 뒤에 배치 (sandwich 패턴)
    for i, (score, section) in enumerate(top_half):
        if i % 2 == 0:
            reordered.insert(0, section)   # 맨 앞
        else:
            reordered.append(section)      # 맨 뒤

    # 3. 캐싱으로 비용 방어 (동일 문서 + 유사 질문)
    return build_prompt(reordered, query)
```

**비용 방어:**
- 동일 문서에 대한 반복 질문 시 프롬프트 캐싱 적용
- 세션 내 문서 컨텍스트를 메모리에 유지 (재로드 방지)

### 3-2. 중규모 문서 (50~500페이지)

**전략: 섹션 단위 Contextual Chunking + 하이브리드 검색**

```
처리 흐름:
  1. 문서를 섹션(H2 수준) 단위로 1차 분할
  2. 각 섹션을 단락 단위로 2차 분할 (chunk_size=512)
  3. 각 청크에 컨텍스트 헤더 부착
  4. 섹션 요약 + 단락 요약 이중 인덱스 구축
  5. 검색: 섹션 레벨 필터 → 단락 레벨 검색
```

### 3-3. 대규모 문서 (> 500페이지 / 지식베이스)

**전략: 계층적 Contextual Chunking + 앙상블 검색**

계층 구조:

- `L0`: 문서 전체 요약 (1개)
- `L1`: 챕터/대주제 요약 (N개)
- `L2`: 섹션 요약 (M개, 1차 검색 대상)
- `L3`: 단락 청크 (K개, 2차 검색 대상/원본 제공)

검색 전략:

1. 질문으로 `L2` 요약 인덱스를 검색해 상위 섹션 5개를 선별한다.
2. 선별된 섹션 내부에서 `L3` 청크를 검색해 상위 10개를 선별한다.
3. Reranking 후 최종 원본 청크 5개를 LLM에 전달한다.

---

## 4. 요약 생성 규칙

### 4-1. 요약 프롬프트

```
청크 단락 요약:
  "다음 단락의 핵심 내용을 50자 이내로 요약하라.
   수치, 고유명사, 날짜는 반드시 포함하라.
   주어를 명확히 하라."

섹션 요약:
  "다음 섹션의 핵심 내용과 결론을 100자 이내로 요약하라.
   이 섹션에서 다루는 주요 지표/결정/사실 3가지를 포함하라."
```

### 4-2. 요약 품질 검증

```python
def validate_summary(original, summary):
    """요약 품질 자동 검증"""
    checks = {
        "length": len(summary) <= 200,
        "has_numbers": any(c.isdigit() for c in original) == any(c.isdigit() for c in summary),
        "key_terms": check_key_terms_preserved(original, summary),
        "no_hallucination": verify_factual_consistency(original, summary)
    }
    return all(checks.values()), checks
```

---

## 5. 저장 스키마

```sql
-- 청크 저장 테이블
CREATE TABLE rag_chunks (
    chunk_id        VARCHAR PRIMARY KEY,  -- "doc001_sec3_chunk5"
    doc_id          VARCHAR NOT NULL,
    section_path    VARCHAR,              -- "3.2.1 마케팅 지출"
    page_start      INTEGER,
    page_end        INTEGER,

    -- 검색용 (경량)
    subtitle        VARCHAR(50),
    summary         VARCHAR(200),
    keywords        TEXT[],
    summary_vector  VECTOR(1536),         -- 요약문 임베딩

    -- 생성용 (원본)
    context_header  TEXT,                 -- LLM 생성 맥락 설명
    original_text   TEXT,                 -- 원본 청크 전체
    contextual_chunk TEXT,               -- context_header + original_text
    chunk_vector    VECTOR(1536),         -- 원본 청크 임베딩

    -- 관계 정보 (Graph RAG 대안)
    related_doc_ids VARCHAR[],
    supersedes      VARCHAR,
    tags            VARCHAR[],

    created_at      TIMESTAMP DEFAULT NOW()
);

-- BM25 인덱스 (별도 역인덱스 엔진: Elasticsearch/OpenSearch)
-- 인덱스 대상: subtitle + keywords + original_text
```

---

## 6. 업데이트 및 유지보수

```
문서 변경 시 처리:
  1. 변경된 섹션 감지 (diff 기반)
  2. 해당 섹션 청크만 재생성 (전체 재처리 불필요)
  3. 구버전 청크에 deprecated 플래그
  4. 인접 청크의 컨텍스트 헤더 재검토 (연결 관계 변경 가능)

인덱스 리빌드 기준:
  - 문서 20% 이상 변경 → 전체 섹션 재처리
  - 임베딩 모델 변경 → 전체 벡터 재계산 필요 (버전 관리 중요)
```
