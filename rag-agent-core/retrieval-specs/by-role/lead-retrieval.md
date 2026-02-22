# Lead 에이전트 검색 사양

> **최종 수정:** 2026-02-23
> **참조:** `query-patterns.md` 패턴 13~24

---

## Lead 역할 개요

Lead 에이전트는 Chief의 위임을 받아 팀을 조율하고 Member에게 세부 작업을 할당한다.
에이전트 소통 프로토콜과 기술 지침 모두에 접근하며, 중간 관리자 역할을 한다.

---

## 검색 프로파일

| 항목 | 값 |
|------|-----|
| **우선 도메인** | `agents`, `governance/charters` |
| **보조 도메인** | `technical`, `operations` |
| **기본 Top-K** | 3~5 |
| **Dense 기본값** | 0.55 |
| **Sparse 기본값** | 0.45 |
| **최대 컨텍스트** | 12,000 토큰 |

---

## 세션 초기화 쿼리

Lead 에이전트 세션 시작 시 반드시 수행:

```yaml
init_queries:
  - id: "lead-init-1"
    query: "Lead 에이전트의 운영 헌장과 팀 관리 권한"
    domains: ["governance/charters"]
    top_k: 1
    always_cache: true

  - id: "lead-init-2"
    query: "Member 에이전트 역할 목록과 각 역할의 책임"
    domains: ["agents/roles"]
    top_k: 3
    always_cache: true

  - id: "lead-init-3"
    query: "에이전트 간 소통 규칙과 핸드오프 절차"
    domains: ["agents/protocols"]
    top_k: 2
    always_cache: false
```

---

## 단계별 검색 사양

### PLAN 단계

```yaml
plan_queries:
  domains_priority: ["agents/roles", "governance/charters", "agents/protocols"]
  additional_domains: ["governance/organization"]
  top_k_range: [3, 5]
  dense_weight: 0.55
  sparse_weight: 0.45
  filters:
    - "tags: ['role', 'responsibility', 'handoff', 'input-output']"
```

### WORK 단계

```yaml
work_queries:
  domains_priority: ["technical", "agents/roles", "operations"]
  additional_domains: ["agents/protocols"]
  top_k_range: [4, 6]
  dense_weight: 0.6
  sparse_weight: 0.4
  filters:
    - "tags: ['implementation', 'architecture', 'blocker', 'coordination']"
```

### REVIEW 단계

```yaml
review_queries:
  domains_priority: ["agents/roles", "agents/protocols", "governance/charters"]
  additional_domains: ["technical"]
  top_k_range: [3, 5]
  dense_weight: 0.5
  sparse_weight: 0.5
  filters:
    - "tags: ['dod', 'handoff', 'integration', 'report']"
```

### COMPOUND 단계

```yaml
compound_queries:
  domains_priority: ["history/solutions", "history/reviews"]
  additional_domains: ["history/plans"]
  top_k_range: [3, 5]
  dense_weight: 0.7
  sparse_weight: 0.3
  filters:
    - "date_recency_boost: true"
```

---

## 관련 문서

- [`../../context-model/query-patterns.md`](../../context-model/query-patterns.md) 패턴 13~24
- [`../hybrid-search-config.md`](../hybrid-search-config.md)
