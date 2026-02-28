---
domain: history
audience: [chief, lead]
keywords: [README]
last-updated: 2026-03-01
---
# History Archive — Compound Engineering 기록

이 디렉토리는 Virtual AI Agent Company의 **과거 계획, 솔루션, 리뷰 기록**을 보관한다.
[Compound Engineering](https://news.hada.io/topic?id=26560) 철학에 따라, 모든 작업 사이클의 결과물은 이 아카이브에 누적된다.

---

## 디렉토리 구조

| 디렉토리 | 용도 | RAG 검색 키워드 |
|----------|------|----------------|
| `plans/` | PLAN 단계 결과물 — 목표, 접근 방식, 작업 분해 | plan, goal, sprint, approach |
| `solutions/` | WORK 단계 결과물 — 솔루션 패턴, 구현 기록 | solution, fix, implementation, pattern |
| `reviews/` | REVIEW 단계 결과물 — 회고, 학습, 개선점 | review, retrospective, lesson, improvement |

---

## 기록 작성 원칙

### 모든 기록 파일에 포함해야 하는 메타데이터

```yaml
# 파일 상단 YAML front matter 예시
---
date: "2026-02-23"
author: "claude-strategist"
cycle: "PLAN|WORK|REVIEW|COMPOUND"
goal_id: "G-2026-001"
status: "completed|in-progress|archived"
tags: ["태그1", "태그2"]
---
```

### PLAN 기록 (`plans/`)

- **파일명:** `YYYY-MM-DD-<goal-id>-plan.md`
- **포함 내용:**
  - 목표(Goal)와 완료 조건(DoD)
  - 작업 분해(Task Breakdown)
  - 담당 에이전트 배정
  - 위험 요소 및 의존성

### SOLUTION 기록 (`solutions/`)

- **파일명:** `YYYY-MM-DD-<topic>-solution.md`
- **포함 내용:**
  - 문제 상황(Context)
  - 적용한 솔루션(Solution)
  - 결과(Outcome)
  - 재사용 가능한 패턴(Reusable Pattern)

### REVIEW 기록 (`reviews/`)

- **파일명:** `YYYY-MM-DD-<goal-id>-review.md`
- **포함 내용:**
  - 목표 달성 여부(GoalAchievement)
  - 잘 된 점(Strengths)
  - 개선 필요 사항(Improvements)
  - 다음 사이클 반영 사항(Next Actions)

---

## Compound Engineering 사이클과 이 아카이브

```
Plan 단계 → plans/ 에 목표 및 접근법 기록
Work 단계 → solutions/ 에 구현 결과 기록
Review 단계 → reviews/ 에 회고 기록
Compound 단계 → solutions/의 패턴을 재활용, reviews/의 교훈을 다음 Plan에 반영
```

모든 에이전트는 새 작업을 시작하기 전에 `history/solutions/`를 RAG 검색하여
유사한 문제를 이전에 어떻게 해결했는지 확인해야 한다.
