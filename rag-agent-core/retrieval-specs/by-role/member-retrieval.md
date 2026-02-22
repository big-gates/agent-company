# Member 에이전트 검색 사양

> **최종 수정:** 2026-02-23
> **참조:** `query-patterns.md` 패턴 25~36

---

## Member 역할 개요

Member 에이전트는 Lead의 할당을 받아 구체적인 작업을 수행한다.
기술 구현 지침과 자신의 역할 정의에 집중하며, 거버넌스보다 실행에 중점을 둔다.

---

## 검색 프로파일

| 항목 | 값 |
|------|-----|
| **우선 도메인** | `agents/roles`, `technical` |
| **보조 도메인** | `operations`, `governance/charters` |
| **기본 Top-K** | 3~5 |
| **Dense 기본값** | 0.6 |
| **Sparse 기본값** | 0.4 |
| **최대 컨텍스트** | 8,000 토큰 |

---

## 세션 초기화 쿼리

Member 에이전트 세션 시작 시 반드시 수행:

```yaml
init_queries:
  - id: "member-init-1"
    query: "내 역할({role_name})의 책임, DoD, 핸드오프 규칙"
    domains: ["agents/roles"]
    top_k: 2
    always_cache: true

  - id: "member-init-2"
    query: "내 페르소나({persona_name})의 특성과 소통 스타일"
    domains: ["agents/personas"]
    top_k: 1
    always_cache: true
```

---

## 단계별 검색 사양

### PLAN 단계

```yaml
plan_queries:
  domains_priority: ["agents/roles", "agents/personas"]
  additional_domains: ["governance/charters", "technical"]
  top_k_range: [2, 4]
  dense_weight: 0.55
  sparse_weight: 0.45
  filters:
    - "tags: ['role', 'responsibility', 'dod', 'input-output']"
```

### WORK 단계

```yaml
work_queries:
  domains_priority: ["technical"]
  additional_domains: ["history/solutions", "governance/charters"]
  top_k_range: [3, 5]
  dense_weight: 0.6
  sparse_weight: 0.4
  filters:
    - "tags: ['implementation', 'architecture', 'security', 'testing']"
  code_priority: true   # 코드 예제 포함 청크 우선 부스트
```

### REVIEW 단계

```yaml
review_queries:
  domains_priority: ["agents/roles", "technical"]
  additional_domains: ["agents/protocols"]
  top_k_range: [2, 3]
  dense_weight: 0.5
  sparse_weight: 0.5
  filters:
    - "tags: ['dod', 'testing', 'handoff', 'quality']"
```

### COMPOUND 단계

```yaml
compound_queries:
  domains_priority: ["history/solutions", "history/reviews"]
  top_k_range: [2, 4]
  dense_weight: 0.7
  sparse_weight: 0.3
  filters:
    - "date_recency_boost: true"
    - "tags: ['pattern', 'fix', 'lesson', 'improvement']"
```

---

## 검색 제외 도메인

Member 에이전트는 아래 도메인을 검색하지 않는다 (불필요):
- `governance/organization` — 조직 구조는 Chief/Lead 전담
- `governance/approval-rules` — 승인 규칙은 Lead 이상 전담
- `operations/ceo-command-orchestration.md` — CEO 지휘 절차는 Chief 전담

---

## 관련 문서

- [`../../context-model/query-patterns.md`](../../context-model/query-patterns.md) 패턴 25~36
- [`../hybrid-search-config.md`](../hybrid-search-config.md)
