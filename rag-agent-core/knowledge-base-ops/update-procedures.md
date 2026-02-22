# KB 업데이트 및 유지보수 절차

> **최종 수정:** 2026-02-23
> **참조:** `ingestion-pipeline.md`, `quality-metrics.md`

---

## KB 업데이트 트리거

| 트리거 | 처리 범위 | 우선순위 |
|--------|----------|---------|
| 새 에이전트 페르소나/역할 문서 추가 | 해당 파일만 증분 인덱싱 | 즉시 |
| 거버넌스 문서 변경 | 변경된 섹션 재처리 | 즉시 |
| 기술 문서 업데이트 | 변경된 파일 재처리 | 1일 이내 |
| 히스토리 기록 추가 | 신규 파일 증분 인덱싱 | 1일 이내 |
| 임베딩 모델 업그레이드 | **전체 KB 재인덱싱** | 계획된 유지보수 |
| 20% 이상 문서 변경 | 해당 도메인 전체 재처리 | 즉시 |

---

## 증분 업데이트 절차 (일반 케이스)

```bash
# 1. 변경된 파일 감지
git diff --name-only HEAD~1 -- knowledge-base/

# 2. 변경 파일에 대한 증분 인덱싱
python ingest.py --incremental --files <changed_files>

# 3. 품질 검증
python validate.py --check-recent --since $(date -d '1 hour ago' +%Y-%m-%dT%H:%M:%S)

# 4. index-manifest.yaml 업데이트
python update-manifest.py --source knowledge-base/
```

---

## 문서 변경 시 처리 흐름

```python
def handle_document_update(file_path: str):
    """
    문서 변경 감지 → 최소 범위 재처리
    """
    # 1. 변경된 섹션 감지
    changed_sections = detect_changed_sections(file_path)

    # 2. 기존 청크 deprecated 처리
    old_chunks = db.fetch_chunks_by_doc(doc_id_from_path(file_path))
    for chunk in old_chunks:
        if chunk.section_path in changed_sections:
            db.mark_deprecated(chunk.chunk_id)

    # 3. 변경 섹션만 재청킹 및 재인덱싱
    new_chunks = rechunk_sections(file_path, changed_sections)
    store_chunks(new_chunks)

    # 4. 인접 청크 컨텍스트 헤더 재검토
    # (연결 관계 변경 가능성)
    adjacent_chunks = get_adjacent_chunks(old_chunks)
    regenerate_context_headers(adjacent_chunks)
```

---

## 전체 재인덱싱 절차 (임베딩 모델 교체 시)

임베딩 모델 교체는 **모든 벡터를 무효화**하므로 전체 재처리가 필요하다.

```bash
# 1. 유지보수 모드 진입 (검색 서비스 일시 중단)
kubectl set env deployment/rag-service MAINTENANCE_MODE=true

# 2. 새 컬렉션 생성 (기존 컬렉션 유지)
python vector_db.py --create-collection kb_chunks_v2 --dimension 3072

# 3. 전체 재인덱싱 (새 모델로)
python ingest.py \
  --source knowledge-base/ \
  --config knowledge-base/_rag-config/ \
  --target-collection kb_chunks_v2 \
  --embedding-model text-embedding-3-large

# 4. 품질 검증 후 트래픽 전환
python validate.py --collection kb_chunks_v2 --benchmark
kubectl set env deployment/rag-service COLLECTION=kb_chunks_v2

# 5. 기존 컬렉션 정리 (1주일 후)
python vector_db.py --drop-collection kb_chunks_v1
```

---

## KB 파일 네이밍 및 버전 관리

### 신규 문서 추가 규칙

1. `knowledge-base/<domain>/` 적절한 위치에 파일 생성
2. 파일명: `kebab-case.md`
3. `_rag-config/index-manifest.yaml`에 엔트리 추가
4. 증분 인덱싱 실행

### Deprecated 문서 처리

```python
# 문서 삭제 대신 deprecated 처리 (히스토리 보존)
DEPRECATED_HANDLING = {
    "method": "soft_delete",          # 실제 삭제 대신 플래그
    "add_front_matter": True,         # 파일 상단에 deprecated 주석 추가
    "index_action": "remove_from_active_index",  # 검색 제외
    "retain_in_history": True         # 히스토리 검색에는 유지
}
```

---

## 관련 문서

- [`ingestion-pipeline.md`](./ingestion-pipeline.md)
- [`quality-metrics.md`](./quality-metrics.md)
- [`../../knowledge-base/_rag-config/index-manifest.yaml`](../../knowledge-base/_rag-config/index-manifest.yaml)
