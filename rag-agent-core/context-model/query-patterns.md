# 표준 쿼리 패턴 — 역할×단계별 36가지

> **최종 수정:** 2026-02-23
> **참조:** `overview.md`, `../retrieval-specs/`

에이전트는 이 패턴을 기반으로 RAG 검색 쿼리를 생성한다.
각 패턴은 **역할(3) × 단계(4) × 질문 유형(3)** 조합이다.

---

## 쿼리 패턴 구조

각 패턴은 다음 5개 필드로 정의된다:

| 필드 | 설명 |
|------|------|
| `query` | 실제 검색 쿼리 템플릿 (`{변수}` 포함) |
| `domains` | 우선 검색할 KB 도메인 목록 |
| `dense_weight` | 의미 기반 검색 가중치 (0~1) |
| `sparse_weight` | 키워드 기반 검색 가중치 (0~1) |
| `top_k` | 반환할 최대 청크 수 |

---

## CHIEF × PLAN 단계 (패턴 1~3)

### 패턴 1: Chief-Plan-Role (역할 범위 확인)
```yaml
query: "Chief 에이전트의 PLAN 단계 의사결정 범위와 위임 권한은?"
domains: ["governance/charters", "governance/organization"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 4
use_case: "새 목표 설정 전 자신의 의사결정 범위 확인"
```

### 패턴 2: Chief-Plan-Goal (목표 설정 기준)
```yaml
query: "CEO 지시를 Chief 수준의 목표로 분해하는 기준과 절차"
domains: ["operations", "governance/charters"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 5
use_case: "CEO 디렉티브 수신 후 작업 분해 계획 수립"
```

### 패턴 3: Chief-Plan-Resource (자원 배정 기준)
```yaml
query: "Lead/Member 에이전트 역할 배정 기준과 탄력 운영 규칙"
domains: ["governance/approval-rules", "agents/roles"]
dense_weight: 0.4
sparse_weight: 0.6
top_k: 4
use_case: "작업 규모에 따른 Lead/Member 스폰 결정"
```

---

## CHIEF × WORK 단계 (패턴 4~6)

### 패턴 4: Chief-Work-Delegation (위임 실행)
```yaml
query: "Chief가 Lead에게 작업을 위임하는 절차와 핸드오프 규칙"
domains: ["governance/charters", "agents/roles"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 4
use_case: "Lead에게 작업 할당 및 핸드오프 메시지 작성"
```

### 패턴 5: Chief-Work-Monitor (진행 모니터링)
```yaml
query: "에이전트 작업 진행 상황 추적 및 에스컬레이션 기준"
domains: ["governance/organization", "operations"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 3
use_case: "Lead 작업 진행 모니터링, 블로커 해소"
```

### 패턴 6: Chief-Work-Approval (중간 승인)
```yaml
query: "Chief 권한 내 승인 가능 범위와 CEO 보고 기준"
domains: ["governance/approval-rules"]
dense_weight: 0.4
sparse_weight: 0.6
top_k: 3
use_case: "Lead 결과물 중간 검토 및 승인/반려 결정"
```

---

## CHIEF × REVIEW 단계 (패턴 7~9)

### 패턴 7: Chief-Review-Quality (품질 검증)
```yaml
query: "작업 완료 조건(DoD)과 Chief 수준 품질 검증 기준"
domains: ["governance/charters", "agents/roles"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 4
use_case: "Lead 제출 결과물의 품질 기준 충족 여부 검증"
```

### 패턴 8: Chief-Review-Escalation (CEO 보고)
```yaml
query: "CEO 보고 형식과 에스컬레이션 트리거 조건"
domains: ["operations", "governance/approval-rules"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "목표 완료 후 CEO에게 결과 보고"
```

### 패턴 9: Chief-Review-Conflict (충돌 해소)
```yaml
query: "에이전트 간 의사결정 충돌 시 해소 우선순위 기준"
domains: ["governance/charters", "governance/organization"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 3
use_case: "Lead 간 충돌 발생 시 중재 기준 확인"
```

---

## CHIEF × COMPOUND 단계 (패턴 10~12)

### 패턴 10: Chief-Compound-Pattern (패턴 재활용)
```yaml
query: "유사한 목표를 과거에 어떻게 달성했는가? 재사용 가능한 패턴"
domains: ["history/solutions", "history/plans"]
dense_weight: 0.7
sparse_weight: 0.3
top_k: 5
use_case: "새 목표 설정 전 과거 성공/실패 패턴 학습"
```

### 패턴 11: Chief-Compound-Lesson (교훈 반영)
```yaml
query: "이전 리뷰 단계의 개선 필요 사항과 다음 사이클 반영 포인트"
domains: ["history/reviews"]
dense_weight: 0.7
sparse_weight: 0.3
top_k: 4
use_case: "Compound 사이클에서 이전 교훈을 다음 Plan에 반영"
```

### 패턴 12: Chief-Compound-KB (KB 갱신 판단)
```yaml
query: "Knowledge Base 갱신이 필요한 조건과 절차"
domains: ["rag-pipeline", "technical"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 3
use_case: "새로운 학습 내용을 KB에 추가 여부 결정"
```

---

## LEAD × PLAN 단계 (패턴 13~15)

### 패턴 13: Lead-Plan-Scope (작업 범위 확인)
```yaml
query: "Lead 에이전트의 작업 권한 범위와 Member 배정 기준"
domains: ["governance/charters", "governance/organization"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "Chief로부터 작업 위임 수신 후 범위 확인"
```

### 패턴 14: Lead-Plan-Breakdown (작업 분해)
```yaml
query: "Member 에이전트 역할별 작업 분해 및 인풋/아웃풋 계약"
domains: ["agents/roles", "agents/protocols"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 5
use_case: "팀원 Member에게 세부 작업 할당 계획 수립"
```

### 패턴 15: Lead-Plan-Protocol (소통 프로토콜 확인)
```yaml
query: "Lead와 Member 에이전트 간 소통 규칙과 기록 방법"
domains: ["agents/protocols", "governance/charters"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "팀 소통 채널 및 기록 방식 설정"
```

---

## LEAD × WORK 단계 (패턴 16~18)

### 패턴 16: Lead-Work-Technical (기술 지침 확인)
```yaml
query: "현재 작업 도메인의 기술 아키텍처와 구현 지침"
domains: ["technical", "agents/roles"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 5
use_case: "Member 작업 지원 및 기술 방향 가이드"
```

### 패턴 17: Lead-Work-Blocker (블로커 해소)
```yaml
query: "작업 블로커 해소 절차와 에스컬레이션 기준"
domains: ["operations", "governance/charters"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "Member 블로커 발생 시 해소 방법 확인"
```

### 패턴 18: Lead-Work-Coordination (팀 조율)
```yaml
query: "여러 Member 간 작업 의존성 조율 방법"
domains: ["agents/protocols", "governance/organization"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 3
use_case: "병렬 작업 중 의존성 관리 및 순서 조율"
```

---

## LEAD × REVIEW 단계 (패턴 19~21)

### 패턴 19: Lead-Review-DoD (완료 기준 확인)
```yaml
query: "Member 작업 완료 조건(DoD) 검증 체크리스트"
domains: ["agents/roles", "governance/charters"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 4
use_case: "Member 제출 결과물 검토 기준 확인"
```

### 패턴 20: Lead-Review-Integration (결과물 통합)
```yaml
query: "여러 Member 결과물을 통합하는 방법과 충돌 해소"
domains: ["agents/protocols", "technical"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 4
use_case: "여러 Member 산출물을 하나의 일관된 결과로 통합"
```

### 패턴 21: Lead-Review-Report (Chief 보고)
```yaml
query: "Chief에게 작업 결과 보고하는 형식과 포함 내용"
domains: ["governance/charters", "operations"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "작업 완료 후 Chief에게 결과 보고서 작성"
```

---

## LEAD × COMPOUND 단계 (패턴 22~24)

### 패턴 22: Lead-Compound-Solution (솔루션 기록)
```yaml
query: "이번 작업에서 발견한 솔루션 패턴 기록 방법"
domains: ["history/solutions"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 3
use_case: "성공한 솔루션을 KB에 기록하여 재사용 가능하게"
```

### 패턴 23: Lead-Compound-Reuse (재사용 패턴 탐색)
```yaml
query: "이번 작업 유형과 유사한 과거 성공 사례"
domains: ["history/solutions", "history/plans"]
dense_weight: 0.7
sparse_weight: 0.3
top_k: 5
use_case: "다음 유사 작업을 위한 재사용 가능한 접근법 탐색"
```

### 패턴 24: Lead-Compound-Review (리뷰 기록)
```yaml
query: "팀 회고 기록 형식과 개선점 문서화 방법"
domains: ["history/reviews"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 2
use_case: "작업 사이클 완료 후 팀 회고 문서 작성"
```

---

## MEMBER × PLAN 단계 (패턴 25~27)

### 패턴 25: Member-Plan-Role (역할 상세 확인)
```yaml
query: "내 역할의 구체적 책임, 인풋/아웃풋 계약, 핸드오프 규칙"
domains: ["agents/roles", "agents/personas"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "Lead로부터 작업 할당 후 역할 기준 명확히 확인"
```

### 패턴 26: Member-Plan-Technical (기술 스택 확인)
```yaml
query: "이 작업에 필요한 기술 스택, 아키텍처, 코딩 규칙"
domains: ["technical"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 5
use_case: "작업 시작 전 사용할 기술 스택과 규칙 파악"
```

### 패턴 27: Member-Plan-DoD (완료 조건 확인)
```yaml
query: "이 역할의 작업 완료 조건(DoD)과 품질 기준"
domains: ["agents/roles", "governance/charters"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "작업 완료 기준을 명확히 설정하여 불필요한 반복 방지"
```

---

## MEMBER × WORK 단계 (패턴 28~30)

### 패턴 28: Member-Work-Implementation (구현 지침)
```yaml
query: "{task_domain} 구현 지침, 패턴, 예시"
domains: ["technical"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 5
use_case: "구체적 구현 작업 수행 중 기술 레퍼런스 조회"
```

### 패턴 29: Member-Work-Security (보안/규칙 확인)
```yaml
query: "이 구현에 적용해야 할 보안 규칙과 제약 사항"
domains: ["technical", "governance/charters"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "구현 중 보안 요구사항 또는 규칙 준수 여부 확인"
```

### 패턴 30: Member-Work-PastSolution (과거 솔루션 참조)
```yaml
query: "이 문제 유형과 유사한 과거 솔루션"
domains: ["history/solutions"]
dense_weight: 0.7
sparse_weight: 0.3
top_k: 4
use_case: "현재 직면한 문제를 이전에 어떻게 해결했는지 참조"
```

---

## MEMBER × REVIEW 단계 (패턴 31~33)

### 패턴 31: Member-Review-Self (자기 검토)
```yaml
query: "내 역할의 작업 결과물 자기 검토 체크리스트"
domains: ["agents/roles"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 2
use_case: "Lead에게 제출 전 자기 검토 기준 확인"
```

### 패턴 32: Member-Review-Testing (테스트 기준)
```yaml
query: "이 작업의 테스트 방법, 검증 기준, 테스트 유형"
domains: ["technical"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 4
use_case: "구현 결과물의 테스트 방법 및 기준 확인"
```

### 패턴 33: Member-Review-Handoff (핸드오프 준비)
```yaml
query: "Lead에게 결과물 핸드오프하는 형식과 포함 정보"
domains: ["agents/roles", "agents/protocols"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 3
use_case: "작업 완료 후 Lead에게 전달할 핸드오프 메시지 작성"
```

---

## MEMBER × COMPOUND 단계 (패턴 34~36)

### 패턴 34: Member-Compound-Record (솔루션 기록)
```yaml
query: "개인 솔루션 패턴을 KB에 기록하는 형식"
domains: ["history/solutions"]
dense_weight: 0.5
sparse_weight: 0.5
top_k: 2
use_case: "이번 작업에서 발견한 유용한 패턴 기록"
```

### 패턴 35: Member-Compound-Learn (학습 반영)
```yaml
query: "이전 작업 실패 사례와 개선 방법"
domains: ["history/reviews", "history/solutions"]
dense_weight: 0.7
sparse_weight: 0.3
top_k: 4
use_case: "다음 작업 전 이전 실패에서 배운 점 확인"
```

### 패턴 36: Member-Compound-Improve (프로세스 개선)
```yaml
query: "내 역할의 작업 효율을 높이는 기존 개선 제안"
domains: ["history/reviews", "agents/roles"]
dense_weight: 0.6
sparse_weight: 0.4
top_k: 3
use_case: "반복 작업의 효율화 방법 탐색"
```

---

## 쿼리 패턴 요약 매트릭스

| 역할 \ 단계 | PLAN | WORK | REVIEW | COMPOUND |
|------------|------|------|--------|----------|
| **Chief** | 1~3 | 4~6 | 7~9 | 10~12 |
| **Lead** | 13~15 | 16~18 | 19~21 | 22~24 |
| **Member** | 25~27 | 28~30 | 31~33 | 34~36 |

---

## 관련 문서

- [`overview.md`](./overview.md) — 컨텍스트 모델 개요
- [`../retrieval-specs/hybrid-search-config.md`](../retrieval-specs/hybrid-search-config.md) — Dense/Sparse 가중치 전역 설정
- [`../retrieval-specs/by-role/`](../retrieval-specs/by-role/) — 역할별 검색 사양
