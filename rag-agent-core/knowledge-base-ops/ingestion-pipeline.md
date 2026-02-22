# KB 수집/인덱싱 파이프라인 (Ingestion Pipeline)

> **최종 수정:** 2026-02-23
> **참조:** `knowledge-base/_rag-config/`, `rag-pipeline/rag-chunking-strategy.md`

---

## 파이프라인 개요

```
원본 문서 (knowledge-base/**/*.md)
    ↓
1. 문서 분석 및 도메인 분류 (_rag-config/domain-taxonomy.yaml)
    ↓
2. 청킹 (도메인별 chunking-rules.yaml 적용)
    ↓
3. 컨텍스트 헤더 생성 (Anthropic Contextual Retrieval)
    ↓
4. 요약문 + 키워드 생성
    ↓
5. 임베딩 생성 (summary_embedding + chunk_embedding)
    ↓
6. 저장 (벡터 DB + BM25 인덱스 + 원본 청크 저장소)
    ↓
7. index-manifest.yaml 업데이트
```

---

## 1단계: 문서 분석

```python
def analyze_document(file_path: str) -> DocumentMeta:
    """
    문서 구조를 분석하고 도메인을 자동 분류한다.
    """
    content = read_markdown(file_path)

    # 파일 경로로 1차 도메인 분류
    domain = classify_by_path(file_path, DOMAIN_TAXONOMY)

    # 메타데이터 추출
    return DocumentMeta(
        doc_id=generate_doc_id(file_path),
        file_path=file_path,
        domain=domain,
        title=extract_h1(content),
        last_modified=get_file_mtime(file_path),
        estimated_size=estimate_size(content),
        structure=extract_heading_structure(content)
    )
```

---

## 2단계: 청킹

```python
def chunk_document(doc: DocumentMeta, content: str) -> list[Chunk]:
    """
    도메인별 chunking-rules.yaml 설정에 따라 청크 생성
    """
    rules = CHUNKING_RULES[doc.domain]

    # 문서 크기에 따른 전략 선택
    if doc.estimated_size < 50_000:
        strategy = "full_context"   # 전체 투입 (작은 문서)
    elif doc.estimated_size < 200_000:
        strategy = "section"        # 섹션 단위
    else:
        strategy = "hierarchical"   # 계층적 청킹

    chunks = split_by_strategy(content, strategy, rules)
    return chunks
```

---

## 3단계: 컨텍스트 헤더 생성

```python
def generate_context_headers(doc: DocumentMeta, chunks: list[Chunk]) -> list[Chunk]:
    """
    Anthropic Contextual Retrieval: 각 청크에 맥락 헤더 생성
    비용 최적화: prompt_cache_control으로 문서 구조 반복 투입 절감
    """
    # 문서 구조 요약 1회 생성 (재활용)
    doc_structure_summary = summarize_structure(doc.structure)

    for chunk in chunks:
        header = claude_client.messages.create(
            model="claude-haiku-4-5-20251001",
            system="당신은 문서 분석 전문가입니다.",
            messages=[{
                "role": "user",
                "content": [
                    # 문서 구조 캐싱 (반복 청크 처리 비용 절감)
                    {"type": "text", "text": doc_structure_summary,
                     "cache_control": {"type": "ephemeral"}},
                    {"type": "text",
                     "text": f"현재 청크:\n{chunk.text}\n\n2~4문장 컨텍스트 헤더 작성"}
                ]
            }]
        )
        chunk.context_header = header.content[0].text
    return chunks
```

---

## 4단계: 요약 및 키워드 생성

```python
def generate_summaries(chunks: list[Chunk]) -> list[Chunk]:
    """배치 처리로 요약문, 소제목, 키워드 생성"""
    for chunk in chunks:
        result = claude_client.messages.create(
            model="claude-haiku-4-5-20251001",
            messages=[{"role": "user", "content": SUMMARY_PROMPT.format(chunk.text)}]
        )
        parsed = json.loads(result.content[0].text)
        chunk.subtitle = parsed["subtitle"]
        chunk.summary = parsed["summary"]
        chunk.keywords = parsed["keywords"]
    return chunks
```

---

## 5단계: 임베딩 생성

```python
def generate_embeddings(chunks: list[Chunk]) -> list[Chunk]:
    """
    summary_embedding: 검색용 (summary 기준 임베딩)
    chunk_embedding:   보조 검색용 (원본 청크 기준 임베딩)
    """
    texts_for_summary_embed = [
        f"{c.subtitle}\n{c.summary}" for c in chunks
    ]
    texts_for_chunk_embed = [
        f"{c.context_header}\n{c.original_text[:500]}" for c in chunks
    ]

    summary_embeddings = embed_batch(texts_for_summary_embed, model=EMBEDDING_MODEL)
    chunk_embeddings = embed_batch(texts_for_chunk_embed, model=EMBEDDING_MODEL)

    for chunk, se, ce in zip(chunks, summary_embeddings, chunk_embeddings):
        chunk.summary_embedding = se
        chunk.chunk_embedding = ce
    return chunks
```

---

## 6단계: 저장

```python
def store_chunks(chunks: list[Chunk]):
    """3개 저장소에 동시 저장"""
    # 1. 벡터 DB (Qdrant)
    vector_db.upsert(collection="kb_chunks", points=[
        {"id": c.chunk_id, "vector": c.summary_embedding,
         "payload": {k: v for k, v in c.to_dict().items() if k != "summary_embedding"}}
        for c in chunks
    ])

    # 2. BM25 인덱스 (OpenSearch)
    bm25_engine.bulk_index(index="kb_chunks", docs=[
        {"_id": c.chunk_id,
         "subtitle": c.subtitle,
         "keywords": c.keywords,
         "original_text": c.original_text}
        for c in chunks
    ])

    # 3. 원본 청크 저장소 (PostgreSQL)
    db.bulk_insert("rag_chunks", [c.to_full_dict() for c in chunks])
```

---

## 인제스천 실행 방법

```bash
# 전체 KB 재인덱싱
python ingest.py --source knowledge-base/ --config knowledge-base/_rag-config/

# 특정 도메인만 재인덱싱
python ingest.py --domain governance --source knowledge-base/governance/

# 변경된 파일만 인덱싱 (증분)
python ingest.py --incremental --since 2026-02-01

# 드라이런 (실제 저장 없이 청크 미리보기)
python ingest.py --dry-run --source knowledge-base/agents/
```

---

## 관련 문서

- [`update-procedures.md`](./update-procedures.md) — 기존 인덱스 업데이트 절차
- [`quality-metrics.md`](./quality-metrics.md) — 인제스천 품질 검증
- [`../../knowledge-base/_rag-config/chunking-rules.yaml`](../../knowledge-base/_rag-config/chunking-rules.yaml)
