---
domain: rag-pipeline
audience: [chief, lead, member]
keywords: [advanced,rag,architecture]
last-updated: 2026-03-01
---
# Advanced RAG 아키텍처 설계 지침

> **작성자:** 수석 데이터 엔지니어 (RAG 시스템 설계 담당)
> **최종 수정:** 2026-02-23
> **참조:** [Compound Engineering 철학](https://news.hada.io/topic?id=26560), Anthropic Contextual Retrieval

---

## 개요

기존 단순 RAG(Naive RAG)의 핵심 문제는 **맥락 단절**이다. 문서를 기계적으로 잘라 벡터 DB에 저장하면, 검색된 청크는 "책 한 페이지를 달랑 찢어준 것"과 같아 LLM이 정확한 답변을 생성하기 어렵다.

본 지침은 이를 극복하는 **5가지 고도화 방법론**을 통합한 Advanced RAG 파이프라인을 정의한다.

---

## 시스템 전체 흐름

| 단계 | 목적 | 주요 처리 |
|---|---|---|
| 1단계: 문서 전처리 및 저장 | 검색 가능한 지식 단위로 문서를 준비 | 원본 문서 분석 → 맥락 보존 청킹 → 요약 생성 → 벡터/BM25/요약 인덱스 저장 |
| 2단계: 사용자 질문 및 검색 | 질문과 관련된 후보 청크 선별 | 질문 분석/확장 → 하이브리드 검색(의미+키워드) → 결과 융합 → reranking/filtering → Top-K 선별 |
| 3단계: 최종 AI 답변 생성 | 원본 근거 기반 답변 생성 | 선별 chunk_id로 원본 단락 로드 → 컨텍스트 조립 → LLM 답변 생성 → 출처 인용 포함 반환 |

---

## 1단계: 문서 전처리 및 저장

### 1-1. 문서 분석 및 구조 파악

```
입력: 원본 문서 (PDF, Word, Markdown, HTML 등)
처리:
  1. 문서 전체 구조 추출 (제목, 섹션, 서브섹션 계층)
  2. 문서 메타데이터 생성:
     - 문서명, 작성일, 작성자, 버전
     - 도메인 태그 (재무/마케팅/기술/HR 등)
     - 전체 요약 (LLM으로 생성)
  3. 문서 규모 판단 → 청킹 전략 분기 결정
출력: 구조화된 문서 객체 + 메타데이터
```

### 1-2. 맥락 보존 청킹 (Anthropic Contextual Chunking)

> 상세 규칙은 `rag-chunking-strategy.md` 참조

**핵심 원리:** 청크를 자르기 전에 LLM이 해당 청크의 위치와 맥락을 설명하는 **컨텍스트 헤더**를 자동 생성하여 청크 앞에 붙인다.

청크 저장 형식은 아래와 같다.

- 컨텍스트 헤더(LLM 생성):  
  `"이 내용은 [문서명]의 [섹션명] 파트로, [전체 문서에서의 역할/위치 설명]. 앞 단락에서는 [이전 맥락], 이후에는 [다음 맥락]을 다룬다."`
- 원본 청크 텍스트: 실제 문서 내용
- 저장 키: `chunk_id`, `doc_id`, `section_path`, `page_range`

### 1-3. 요약 생성 (Search Index용)

각 청크에 대해 **경량 요약문과 소제목**을 LLM으로 별도 생성한다.

```python
# 저장 데이터 구조 예시
{
  "chunk_id": "doc001_sec3_chunk5",
  "doc_id": "doc001",
  "section": "3.2 마케팅 지출 현황",
  "page_range": [12, 14],

  # 검색용 (가볍고 빠름)
  "summary": "A기업 2024 Q3 마케팅 예산 집행률 87%, 디지털 채널 집중",
  "subtitle": "2024년 3분기 마케팅 지출 분석",
  "keywords": ["마케팅", "Q3", "예산", "디지털"],

  # 생성용 (원본 전체 보존)
  "contextual_chunk": "[컨텍스트 헤더]\n[원본 청크 전체]",
  "original_text": "[원본 청크 텍스트 그대로]",

  # 인덱스 벡터 (요약문 기준으로 임베딩)
  "summary_embedding": [...],
  "chunk_embedding": [...]
}
```

### 1-4. 인덱스 구축 (3개 인덱스 병행)

| 인덱스 | 대상 텍스트 | 용도 |
|--------|------------|------|
| 벡터 인덱스 (Dense) | 요약문 + 컨텍스트 헤더 임베딩 | 의미 기반 검색 |
| BM25 인덱스 (Sparse) | 원본 텍스트 + 키워드 | 키워드 기반 검색 |
| 요약 인덱스 | 요약문 + 소제목 텍스트 | 빠른 1차 필터링 |

---

## 2단계: 사용자 질문 및 검색

### 2-1. 질문 분석 및 확장

```
입력: 사용자 질문 원문
처리:
  1. 질문 의도 분류 (사실 조회 / 분석 요청 / 비교 / 요약)
  2. 질문 확장 (HyDE - 가상 답변 생성 후 그 답변으로 검색)
  3. 키워드 추출 (BM25용)
  4. 쿼리 임베딩 생성 (Dense Search용)
출력: {원본_질문, 확장_질문, 키워드_목록, 쿼리_벡터}
```

### 2-2. 하이브리드 검색

> 상세 규칙은 `rag-search-pipeline.md` 참조

```
병렬 실행:
  ① 의미 기반 검색: 쿼리 벡터 ↔ summary_embedding (Top-N 후보)
  ② 키워드 기반 검색: 키워드 ↔ BM25 인덱스 (Top-N 후보)

결과 융합:
  → RRF(Reciprocal Rank Fusion) 또는 가중 혼합으로 통합
  → 중복 제거 후 Top-2N 후보 생성
```

### 2-3. Reranking / Filtering

```
입력: Top-2N 후보 청크
처리:
  1. Cross-Encoder 재점수화 (질문-청크 쌍 직접 비교)
  2. 관련성 임계값 필터 (점수 < threshold → 제거)
  3. 다양성 보장 (동일 문서에서 과도 집중 방지, Max Marginal Relevance)
  4. 최종 Top-K 청크 선별 (K = 5~10)
출력: 선별된 Top-K chunk_id 목록
```

---

## 3단계: 최종 AI 답변 생성

### 3-1. 원본 단락 로드 (Search by Summary, Read by Original)

```
입력: Top-K chunk_id 목록
처리:
  → 각 chunk_id로 저장소에서 original_text 전체 로드
  → 컨텍스트 헤더 포함 contextual_chunk 조립
출력: 원본 단락 전체 텍스트 목록
```

### 3-2. 컨텍스트 조립 및 LLM 호출

```
프롬프트 구조:
  [시스템 지시]
    "아래 문서 단락들을 근거로 질문에 답하라.
     답변 시 반드시 출처(문서명, 섹션, 페이지)를 인용하라.
     문서에 없는 내용은 추측하지 말라."

  [컨텍스트 블록]
    [단락 1] 출처: {doc_id} / {section} / p.{page}
    {contextual_chunk_1}
    ---
    [단락 2] ...

  [사용자 질문]
    {원본_질문}

출력: 출처 인용 포함 최종 답변
```

### 3-3. 품질 보증 체크

- 답변 내 인용 출처가 실제 컨텍스트에 존재하는지 검증
- 환각 탐지: 컨텍스트에 없는 고유명사/수치 등장 시 경고 플래그
- 신뢰도 점수 반환 (검색 점수 기반)

---

## 문서 규모별 전략 매트릭스

| 기준 | 소규모 (<50페이지) | 중규모 (50~500페이지) | 대규모 (>500페이지) |
|------|-------------------|----------------------|---------------------|
| 청킹 | 전체 문서 컨텍스트 투입 가능 | 섹션 단위 청킹 | 단락 단위 청킹 |
| 검색 | 검색 생략, 직접 투입 | 하이브리드 검색 | 하이브리드 + 계층 검색 |
| Reranking | 불필요 | Cross-Encoder | Cross-Encoder + 앙상블 |
| 비용 방어 | 캐싱 필수 | 요약 인덱스 우선 | 2단계 필터링 |
| 중간 손실 방어 | 중요 정보 앞/뒤 배치 | 청크 오버랩 | 컨텍스트 헤더 강화 |

> 상세 규칙은 `rag-chunking-strategy.md` 의 "문서 규모별 전략" 섹션 참조

---

## Graph RAG 대안 전략

Graph RAG는 문서 간 인용 관계를 그래프로 구축하여 높은 정확도를 보이나, **구축 및 유지보수 비용이 막대**하다. 아래 실용적 대안을 우선 적용한다.

### 대안 1: 메타데이터 기반 관계 추적

```python
# 문서 메타데이터에 관계 정보 직접 기록
{
  "doc_id": "policy_2024_v3",
  "references": ["policy_2023_v2", "guideline_001"],
  "supersedes": ["policy_2024_v2"],
  "related_topics": ["예산", "승인 절차"]
}
```

검색 시 관련 문서 ID를 메타데이터 필터로 함께 조회 → Graph 없이 1-hop 관계 탐색 가능

### 대안 2: 계층적 요약 인덱스 (HiRAG 패턴)

HiRAG 계층은 아래 순서로 구성한다.

1. `L0`: 문서 전체 요약
2. `L1`: 섹션 요약
3. `L2`: 단락 요약
4. `L3`: 원본 청크

전체적 질문 → L0~L1 검색 / 세부 질문 → L2~L3 검색으로 계층 분리

### 대안 3: 문서 클러스터링

유사 문서를 사전에 클러스터링하여 검색 범위를 미리 좁힘.
Graph 없이 주제 기반 문서 그룹을 구성하여 관련 문서 집합 탐색 가능.

---

## Compound Engineering 통합 원칙

[Compound Engineering](https://news.hada.io/topic?id=26560) 철학에 따라 RAG 파이프라인 자체도 **Plan → Work → Review → Compound** 사이클로 운영한다.

| 단계 | RAG 파이프라인 적용 |
|------|-------------------|
| Plan | 문서 도메인/규모 분석 → 청킹 전략 결정 |
| Work | 인덱스 구축, 파이프라인 실행 |
| Review | 검색 품질 평가 (Recall@K, MRR, NDCG) |
| Compound | 실패 케이스를 `knowledge-base/history/solutions/`에 기록, 프롬프트 템플릿 고도화 |

---

## 관련 문서

- [`rag-chunking-strategy.md`](./rag-chunking-strategy.md) - 청킹 전략 상세
- [`rag-search-pipeline.md`](./rag-search-pipeline.md) - 검색 파이프라인 상세
- [`knowledge-base/agents/personas/rag-data-engineer.md`](../agents/personas/rag-data-engineer.md) - RAG 엔지니어 에이전트 페르소나
- [`knowledge-base/agents/roles/rag-engineer.md`](../agents/roles/rag-engineer.md) - RAG 엔지니어 역할 정의
