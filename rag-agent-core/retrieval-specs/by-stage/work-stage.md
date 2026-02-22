# WORK 단계 검색 사양

> **최종 수정:** 2026-02-23
> **해당 패턴:** Chief 4~6, Lead 16~18, Member 28~30

---

## WORK 단계 목적

에이전트가 실제 작업을 수행하는 단계.
**구현 지침, 기술 레퍼런스, 과거 솔루션** 검색에 집중한다.

---

## 공통 검색 패턴

```yaml
common_work_queries:
  - query: "이 작업 도메인의 구현 시 주의 사항과 제약"
    domains: ["technical", "governance/charters"]
    top_k: 3

  - query: "유사한 작업의 과거 솔루션 패턴"
    domains: ["history/solutions"]
    top_k: 3
    dense_weight: 0.7
    sparse_weight: 0.3
```

---

## 역할별 WORK 단계 추가 검색

### Chief — WORK

```yaml
chief_work:
  focus: "위임 실행 및 진행 모니터링"
  required_queries:
    - "Lead 위임 절차와 핸드오프 메시지 형식"         # 패턴 4
    - "진행 모니터링 기준과 에스컬레이션 조건"         # 패턴 5
  primary_domains: ["governance/charters", "agents/roles"]
  top_k: 3~4
```

### Lead — WORK

```yaml
lead_work:
  focus: "팀 조율 및 기술 지원"
  required_queries:
    - "현재 작업 도메인의 기술 아키텍처 지침"          # 패턴 16
    - "Member 블로커 해소 절차"                       # 패턴 17
  primary_domains: ["technical", "operations"]
  top_k: 4~6
```

### Member — WORK

```yaml
member_work:
  focus: "구체적 구현 실행"
  required_queries:
    - "{task_domain} 구현 지침과 코드 패턴"           # 패턴 28
    - "보안 규칙과 제약 사항"                         # 패턴 29
  primary_domains: ["technical"]
  code_priority: true
  top_k: 3~5
```

---

## WORK 단계 온디맨드 검색

작업 중 특정 지식이 필요할 때 즉시 수행하는 검색:

```yaml
on_demand_queries:
  - trigger: "API 설계 필요"
    query: "REST API 설계 규칙과 예시"
    domains: ["technical"]

  - trigger: "보안 체크 필요"
    query: "보안 정책과 인증 구현 규칙"
    domains: ["technical"]

  - trigger: "테스트 작성 필요"
    query: "테스트 유형별 작성 기준"
    domains: ["technical"]

  - trigger: "에스컬레이션 필요"
    query: "에스컬레이션 트리거와 보고 형식"
    domains: ["governance/charters", "operations"]
```

---

## 관련 문서

- [`plan-stage.md`](./plan-stage.md)
- [`review-stage.md`](./review-stage.md)
