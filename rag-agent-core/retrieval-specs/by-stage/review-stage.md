# REVIEW 단계 검색 사양

> **최종 수정:** 2026-02-23
> **해당 패턴:** Chief 7~9, Lead 19~21, Member 31~33

---

## REVIEW 단계 목적

작업 결과물의 품질을 검증하고 승인 여부를 결정하는 단계.
**완료 조건(DoD), 승인 기준, 보고 형식** 검색에 집중한다.

---

## 공통 검색 패턴

```yaml
common_review_queries:
  - query: "작업 완료 기준(DoD)과 품질 체크리스트"
    domains: ["agents/roles", "governance/charters"]
    top_k: 3
    dense_weight: 0.5
    sparse_weight: 0.5

  - query: "결과물 검토 및 피드백 형식"
    domains: ["agents/protocols"]
    top_k: 2
```

---

## 역할별 REVIEW 단계 추가 검색

### Chief — REVIEW

```yaml
chief_review:
  focus: "최종 승인 및 CEO 보고 준비"
  required_queries:
    - "Chief 수준 품질 검증 기준과 승인 권한 범위"    # 패턴 7
    - "CEO 보고 형식과 포함 내용"                    # 패턴 8
    - "에이전트 간 결정 충돌 해소 기준"               # 패턴 9
  primary_domains: ["governance/approval-rules", "operations"]
  top_k: 3~4
```

### Lead — REVIEW

```yaml
lead_review:
  focus: "Member 결과물 통합 및 Chief 보고"
  required_queries:
    - "Member 결과물 DoD 검증 체크리스트"            # 패턴 19
    - "여러 결과물 통합 방법과 충돌 해소"             # 패턴 20
    - "Chief 보고 형식"                              # 패턴 21
  primary_domains: ["agents/roles", "agents/protocols"]
  top_k: 3~5
```

### Member — REVIEW

```yaml
member_review:
  focus: "자기 검토 및 핸드오프 준비"
  required_queries:
    - "자기 검토 체크리스트"                         # 패턴 31
    - "테스트 기준과 검증 방법"                      # 패턴 32
    - "Lead 핸드오프 형식"                           # 패턴 33
  primary_domains: ["agents/roles", "technical"]
  top_k: 2~4
```

---

## REVIEW → COMPOUND 전환 조건

REVIEW 결과에 따라 다음 단계가 결정된다:

```
승인 → COMPOUND 단계 (패턴 기록 및 사이클 완료)
반려 → WORK 단계 재진입 (피드백 반영)
에스컬레이션 → 상위 역할에 보고
```

---

## 관련 문서

- [`work-stage.md`](./work-stage.md)
- [`compound-stage.md`](./compound-stage.md)
