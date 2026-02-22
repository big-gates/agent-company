# PLAN 단계 검색 사양

> **최종 수정:** 2026-02-23
> **해당 패턴:** Chief 1~3, Lead 13~15, Member 25~27

---

## PLAN 단계 목적

에이전트가 작업 시작 전 **역할 확인, 목표 분해, 자원 배정 계획**을 수립하는 단계.
이 단계의 검색은 **거버넌스 문서와 역할 정의**에 집중한다.

---

## 공통 검색 패턴

PLAN 단계에서 모든 역할에 공통으로 적용되는 검색:

```yaml
common_plan_queries:
  - query: "현재 작업의 완료 조건(DoD)과 성공 기준"
    domains: ["agents/roles", "governance/charters"]
    top_k: 2

  - query: "이 작업 유형의 과거 계획 사례"
    domains: ["history/plans"]
    top_k: 2
    dense_weight: 0.7
    sparse_weight: 0.3
```

---

## 역할별 PLAN 단계 추가 검색

### Chief — PLAN

```yaml
chief_plan:
  required_queries:
    - "CEO 지시를 Chief 목표로 분해하는 기준"        # 패턴 2
    - "Lead 에이전트 배정 기준과 탄력 운영 규칙"      # 패턴 3
  primary_domains: ["governance", "operations"]
  top_k: 4~5
```

### Lead — PLAN

```yaml
lead_plan:
  required_queries:
    - "Member 역할별 인풋/아웃풋 계약 정의"           # 패턴 14
    - "에이전트 간 소통 프로토콜"                     # 패턴 15
  primary_domains: ["agents/roles", "agents/protocols"]
  top_k: 3~5
```

### Member — PLAN

```yaml
member_plan:
  required_queries:
    - "내 역할의 구체적 책임과 핸드오프 규칙"          # 패턴 25
    - "이 작업의 기술 스택과 코딩 규칙"               # 패턴 26
  primary_domains: ["agents/roles", "technical"]
  top_k: 3~4
```

---

## PLAN 단계 출력물 (검색 결과 활용)

```
PLAN 단계 검색 결과 → 다음 문서 생성에 활용:
  - 작업 계획서 (목표, DoD, 담당자)
  - 자원 배정 계획 (역할별 태스크 분해)
  - 위험 요소 및 의존성 목록
```

---

## 관련 문서

- [`../../context-model/query-patterns.md`](../../context-model/query-patterns.md)
- [`work-stage.md`](./work-stage.md)
