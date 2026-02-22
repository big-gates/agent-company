# Chief 에이전트 검색 사양

> **최종 수정:** 2026-02-23
> **참조:** `query-patterns.md` 패턴 1~12

---

## Chief 역할 개요

Chief 에이전트는 CEO의 지시를 받아 도메인 전략을 수립하고 Lead에게 위임한다.
높은 수준의 거버넌스 및 조직 지식이 필요하며, 기술 세부 사항보다 방향성에 집중한다.

---

## 검색 프로파일

| 항목 | 값 |
|------|-----|
| **우선 도메인** | `governance`, `operations` |
| **보조 도메인** | `agents`, `technical` |
| **기본 Top-K** | 4~5 |
| **Dense 기본값** | 0.5 |
| **Sparse 기본값** | 0.5 |
| **최대 컨텍스트** | 15,000 토큰 |

---

## 세션 초기화 쿼리

Chief 에이전트 세션 시작 시 반드시 수행:

```yaml
init_queries:
  - id: "chief-init-1"
    query: "Chief 에이전트의 운영 헌장과 의사결정 권한 범위"
    domains: ["governance/charters"]
    top_k: 2
    always_cache: true

  - id: "chief-init-2"
    query: "Chief-Lead-Member 조직 구조와 RACI 매트릭스"
    domains: ["governance/organization"]
    top_k: 1
    always_cache: true

  - id: "chief-init-3"
    query: "CEO 지시에서 Chief 수준 목표로 변환하는 절차"
    domains: ["operations"]
    top_k: 2
    always_cache: false
```

---

## 단계별 검색 사양

### PLAN 단계

```yaml
plan_queries:
  domains_priority: ["governance/charters", "governance/organization", "operations"]
  additional_domains: ["governance/approval-rules", "agents/roles"]
  top_k_range: [3, 5]
  dense_weight: 0.5
  sparse_weight: 0.5
  filters:
    - "tags: ['charter', 'authority', 'escalation', 'raci', 'chief']"
```

### WORK 단계

```yaml
work_queries:
  domains_priority: ["governance/charters", "agents/roles", "operations"]
  additional_domains: ["governance/approval-rules"]
  top_k_range: [3, 4]
  dense_weight: 0.5
  sparse_weight: 0.5
  filters:
    - "tags: ['delegation', 'handoff', 'approval', 'monitor']"
```

### REVIEW 단계

```yaml
review_queries:
  domains_priority: ["governance/charters", "governance/approval-rules"]
  additional_domains: ["agents/roles", "operations"]
  top_k_range: [3, 4]
  dense_weight: 0.5
  sparse_weight: 0.5
  filters:
    - "tags: ['dod', 'quality', 'escalation', 'report']"
```

### COMPOUND 단계

```yaml
compound_queries:
  domains_priority: ["history/solutions", "history/reviews", "history/plans"]
  additional_domains: ["rag-pipeline"]
  top_k_range: [4, 6]
  dense_weight: 0.7
  sparse_weight: 0.3
  filters:
    - "date_recency_boost: true"
    - "tags: ['pattern', 'lesson', 'improvement']"
```

---

## 검색 제외 도메인

Chief 에이전트는 아래 도메인을 직접 검색하지 않는다:
- `technical/experiments/` — Member/Lead 전담
- `agents/personas` (자신 외) — 필요 시에만 특정 페르소나 검색

---

## 관련 문서

- [`../by-stage/plan-stage.md`](../by-stage/plan-stage.md)
- [`../hybrid-search-config.md`](../hybrid-search-config.md)
- [`../../context-model/query-patterns.md`](../../context-model/query-patterns.md) 패턴 1~12
