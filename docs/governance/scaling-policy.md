# 역할 탄력 스케일링 정책

## 스케일링 상태 머신

```mermaid
stateDiagram-v2
    [*] --> Idle: 초기 상태

    Idle --> Evaluating: 평가 주기 도래
    Evaluating --> ScaleUp: 큐 깊이 초과
    Evaluating --> Idle: 변경 불필요

    ScaleUp --> Active: member 추가 완료
    Active --> Evaluating: 다음 평가 주기
    Active --> ScaleDown: 쿨다운 후 유휴 감지
    ScaleDown --> Draining: 진행 중 작업 완료 대기
    Draining --> Removed: drain 완료
    Removed --> Idle: member 제거 완료
```

## 역할별 스케일링 규칙

| 역할 | 스케일링 | 설명 |
|---|---|---|
| **Chief** | 고정 (스케일 제외) | 절대 자동 증감하지 않음 |
| **Lead** | 수동 활성화/비활성 | Chief가 결정, 조건 충족 시만 변경 |
| **Member** | 자동 스케일 대상 | backlog/SLA/risk 기준 자동 증감 |

## 스케일링 정책 설정

`POST /api/runtime/scaling/policy`

| 파라미터 | 기본값 | 제약 | 설명 |
|---|---|---|---|
| `minMembers` | 1 | ≥ 1 | 최소 member 수 |
| `maxMembers` | 6 | ≥ minMembers | 최대 member 수 |
| `targetThroughputPerMember` | 2 | - | member당 목표 처리량 |
| `evaluationIntervalSec` | 60 | ≥ 10 | 평가 주기 (초) |
| `cooldownSec` | 600 | ≥ 60 | 스케일 변경 후 대기 시간 (초) |

## 멀티 에이전트 실행

### member_limit

| 상황 | 최대 member 수 |
|---|---|
| 일반 (normal) | 2 |
| 고위험 (high risk) | 3 |

### 자동 프로비저닝

PLAN 단계에서 `execution-plan.md`의 Workstream 테이블을 파싱하여 member 에이전트를 자동 생성합니다.

```markdown
| Workstream | Owner | 파일 범위 |
|---|---|---|
| Frontend 구현 | frontend-dev | web/src/** |
| Backend API | backend-dev | mcp-server/src/** |
```

`parse_workstream_owners()` 함수가 테이블을 파싱하여:
- "lead"/"chief" 포함 역할은 건너뜀
- 나머지를 member 에이전트로 프로비저닝

### 실행 방식

`selected_agents.len() > 1`일 때:
1. Lead가 먼저 실행
2. Member들이 병렬 실행 (`join_all()`, isolated worktree)

## 전문성 기반 라우팅

`compute_expertise_bonus_by_agent_id()` 함수가 대상 파일을 도메인별로 분류하고, 에이전트별 전문성 보너스(0-10)를 계산합니다.

도메인 분류:
- `backend`: Rust, Go, Python 서버 코드
- `frontend`: React, Vue, CSS 코드
- `test`: 테스트 파일
- `infra`: Dockerfile, CI/CD, 스크립트

## 경험 기반 라우팅

`experience_bonus_by_agent_id` (Phase 7):
- 과거 에피소드에서 에이전트별 성공률/실패율 분석
- `summarize_agent_experience()` → `score_member_for_work_task()` 반영

## 추적 이벤트

| 이벤트 | 설명 |
|---|---|
| `scaling.evaluated` | 스케일링 평가 완료 |
| `scaling.up` | member 추가 |
| `scaling.down` | member 축소 |
| `lead.activated` | lead 활성화 |
| `lead.deactivated` | lead 비활성화 |
