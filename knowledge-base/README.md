---
domain: root
audience: [chief, lead, member]
keywords: [knowledge-base, rag, overview]
last-updated: 2026-03-01
---
# Knowledge Base — Virtual AI Agent Company

이 디렉토리는 모든 에이전트가 공유하는 **중앙 지식 베이스(Central Knowledge Base)** 다.
에이전트는 파일을 통째로 로드하지 않고, RAG 파이프라인을 통해 **필요한 청크만 동적으로 검색**하여 사용한다.

---

## 도메인 분류 구조

| 도메인 | 디렉토리 | 설명 |
|--------|----------|------|
| `agents` | `agents/` | 에이전트 페르소나, 역할, 소통 프로토콜, 목표 라이프사이클 |
| `governance` | `governance/` | 조직 구조, 운영 헌장, 승인 위임, 역할 확장 정책 |
| `operations` | `operations/` | 세션 관리, 작업 디렉토리 가이드라인, CEO 지휘 절차 |
| `technical` | `technical/` | 아키텍처, API, 데이터 모델, 보안, 배포, 실험 프레임워크 |
| `rag-pipeline` | `rag-pipeline/` | Advanced RAG 설계: 아키텍처, 청킹 전략, 검색 파이프라인 |
| `history` | `history/` | 과거 계획, 솔루션, 리뷰 기록 (Compound Engineering 아카이브) |

---

## RAG 검색 가이드

### 에이전트별 주요 검색 도메인

| 에이전트 계층 | 우선 도메인 | 보조 도메인 |
|--------------|------------|------------|
| Chief | `governance`, `operations` | `agents`, `technical` |
| Lead | `agents`, `governance/charters` | `operations`, `technical` |
| Member | `agents/roles`, `technical` | `operations` |
| RAG Engineer | `rag-pipeline`, `technical` | `agents`, `governance` |

### 작업 단계별 쿼리 흐름

```
PLAN 단계  → governance/charters, agents/roles 검색 (역할/범위 확인)
WORK 단계  → technical, operations 검색 (구현 지침 확인)
REVIEW 단계 → governance/approval-rules, history 검색 (검증 기준 확인)
COMPOUND 단계 → history/solutions, rag-pipeline 검색 (패턴 재활용)
```

---

## RAG 설정

인덱싱 설정은 `_rag-config/` 참조:

- [`_rag-config/domain-taxonomy.yaml`](./_rag-config/domain-taxonomy.yaml) — 도메인 분류 체계
- [`_rag-config/chunking-rules.yaml`](./_rag-config/chunking-rules.yaml) — 도메인별 청킹 파라미터
- [`_rag-config/index-manifest.yaml`](./_rag-config/index-manifest.yaml) — 인덱스 메타데이터

---

## 관련 문서

- [`rag-agent-core/`](../rag-agent-core/README.md) — 에이전트 RAG 컨텍스트 모델 설계
- [`rag-agent-core/context-model/query-patterns.md`](../rag-agent-core/context-model/query-patterns.md) — 역할×단계별 36가지 표준 쿼리 패턴
- [`knowledge-base/rag-pipeline/advanced-rag-architecture.md`](../knowledge-base/rag-pipeline/advanced-rag-architecture.md) — RAG 파이프라인 원본 설계 문서
