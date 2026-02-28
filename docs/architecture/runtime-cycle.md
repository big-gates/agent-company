# 런타임 사이클 생명주기

## 사이클 상태 머신

```mermaid
stateDiagram-v2
    [*] --> PLAN: Directive 수신
    PLAN --> WORK: chief 승인
    WORK --> REVIEW: lead/chief 승인
    REVIEW --> COMPOUND: chief 승인
    REVIEW --> ADDITIONAL_WORK: chief 승인 (보완 필요)
    ADDITIONAL_WORK --> REVIEW: lead/chief 승인
    COMPOUND --> CYCLE_END: chief + 사용자 승인
    CYCLE_END --> [*]
```

## 전결 승인 흐름

```mermaid
flowchart LR
    subgraph governed["Governed 모드"]
        P1[PLAN] -->|chief| W1[WORK]
        W1 -->|lead/chief| R1[REVIEW]
        R1 -->|chief| C1[COMPOUND]
        R1 -->|chief| A1[ADDITIONAL_WORK]
        A1 -->|lead/chief| R1
        C1 -->|chief+사용자| E1[CYCLE_END]
    end

    subgraph sv["Silicon-Valley 모드"]
        P2[PLAN] -->|lead/chief| W2[WORK]
        W2 -->|lead/member| R2[REVIEW]
        R2 -->|lead/chief| C2[COMPOUND]
        R2 -->|lead| A2[ADDITIONAL_WORK]
        A2 -->|lead/member| R2
        C2 -->|chief+사용자| E2[CYCLE_END]
    end
```

## 단계별 설명

### PLAN

- Chief 에이전트가 Directive를 분석하고 실행 계획을 수립
- `git ls-files` 기반 파일 탐색을 강제, `execution-plan.md` 필수 작성
- Workstream 테이블 작성 → 멀티 에이전트 자동 프로비저닝
- RAG 컨텍스트 + 과거 경험(insights) + git history 참조
- Plan Quality Gate: 0-100 점수, 50점 미만 시 재시도

### WORK

- 자동 실행 단계: CLI(claude/gemini/codex)를 서브프로세스로 호출
- 멀티 에이전트: lead 먼저 실행 → member들 병렬 실행 (isolated worktree)
- 30초마다 스냅샷 저장, 실패 시 스냅샷 기반 재시도
- 진행률 감지: `NN%`, `[N/M]`, `Step N of M` 패턴 파싱 → WebSocket 스트리밍
- 타임아웃: plan confidence에 따라 동적 조정 (conf<40 → 1.5배, conf≥70 → 0.8배)

### REVIEW

- 계획 대비 실제 diff 비교 (적대적 리뷰)
- 리스크 분류: High/Medium/Low
- 경험 기반 리뷰 체크리스트 자동 생성
- `review-report.md` 작성
- 계획 대비 달성도 점수 파싱 → 메트릭 기록

### COMPOUND

- PLAN/WORK/REVIEW 산출물 통합
- 커밋 지시 포함
- 머지 충돌 감지 및 힌트 제공
- 성공 시 자동 PR 생성 (gh CLI 존재 시)

### CYCLE_END

- Chief + 사용자(CEO) 최종 승인 필수
- 사이클 완료 후 성과 보고서 생성 (10 에피소드마다)
- 경험 학습 루프: 반성(reflection) → 인사이트 추출 → KB 자동 패치

## 자동 실행 설정

| 설정 | 설명 |
|---|---|
| `directive_auto_approve: true` | 모든 승인 이벤트를 사전 생성하여 수동 승인 없이 진행 |
| `AGENT_COMPANY_RUNTIME_AUTO_EXECUTE: true` | WORK 단계 CLI 자동 실행 활성화 |
| `claude_extra_args` | `-p --dangerously-skip-permissions` (비대화형 모드) |
| `gemini_extra_args` | `-y -p` (자동 승인 + 비대화형) |
| `codex_extra_args` | `-s danger-full-access` (전체 접근 모드) |
