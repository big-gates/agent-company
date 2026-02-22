# COMPOUND 단계 검색 사양

> **최종 수정:** 2026-02-23
> **해당 패턴:** Chief 10~12, Lead 22~24, Member 34~36
> **참조:** [Compound Engineering](https://news.hada.io/topic?id=26560)

---

## COMPOUND 단계 목적

완료된 사이클의 결과를 **기록하고, 학습하고, 다음 사이클에 반영**하는 단계.
과거 히스토리 검색과 KB 갱신 결정에 집중한다.

---

## COMPOUND 단계 두 가지 방향

```
방향 A: 학습 및 기록 (REVIEW 완료 후)
  → history/solutions, history/reviews에 기록
  → 재사용 가능한 패턴 추출

방향 B: 다음 사이클 준비 (새 PLAN 전)
  → history/plans, history/solutions 탐색
  → 과거 성공 패턴을 새 계획에 반영
```

---

## 공통 검색 패턴

```yaml
common_compound_queries:
  - query: "이번 사이클과 유사한 과거 성공 사례와 재사용 패턴"
    domains: ["history/solutions", "history/plans"]
    top_k: 5
    dense_weight: 0.7
    sparse_weight: 0.3

  - query: "이전 리뷰에서 도출된 개선 필요 사항"
    domains: ["history/reviews"]
    top_k: 3
    dense_weight: 0.7
    sparse_weight: 0.3
    filters:
      - "date_recency_boost: true"
```

---

## 역할별 COMPOUND 단계 추가 검색

### Chief — COMPOUND

```yaml
chief_compound:
  focus: "전략적 패턴 학습 및 KB 갱신 결정"
  required_queries:
    - "도메인 수준의 과거 성공 패턴"                  # 패턴 10
    - "전략적 개선 사항과 다음 사이클 반영점"          # 패턴 11
    - "KB 갱신 조건과 절차"                          # 패턴 12
  primary_domains: ["history", "rag-pipeline"]
  top_k: 4~6
```

### Lead — COMPOUND

```yaml
lead_compound:
  focus: "팀 솔루션 기록 및 다음 스프린트 준비"
  required_queries:
    - "솔루션 패턴 기록 형식"                        # 패턴 22
    - "유사 작업의 재사용 가능한 접근법"              # 패턴 23
    - "팀 회고 기록 형식"                             # 패턴 24
  primary_domains: ["history/solutions", "history/reviews"]
  top_k: 3~5
```

### Member — COMPOUND

```yaml
member_compound:
  focus: "개인 솔루션 기록 및 학습 반영"
  required_queries:
    - "개인 솔루션 기록 형식"                        # 패턴 34
    - "이전 실패 사례와 개선 방법"                   # 패턴 35
    - "역할 작업 효율화 제안"                         # 패턴 36
  primary_domains: ["history"]
  top_k: 2~4
```

---

## COMPOUND 단계 출력물

```
1. history/solutions/ 신규 파일
   - 재사용 가능한 솔루션 패턴 문서화

2. history/reviews/ 신규 파일
   - 회고 및 교훈 기록

3. 다음 PLAN 단계 인풋
   - 과거 패턴 기반 접근법 초안
```

---

## 관련 문서

- [`review-stage.md`](./review-stage.md)
- [`plan-stage.md`](./plan-stage.md)
- [`../../knowledge-base-ops/update-procedures.md`](../../knowledge-base-ops/update-procedures.md)
