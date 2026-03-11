# Phase 4: Proposal System — 에이전트 자율 제안

## 목표

에이전트가 **스스로 작업을 제안**하고, 사용자가 **승인/거절**하며,
승인된 제안이 **자동으로 태스크로 변환되어 실행**되는 플로우를 구축한다.

이것이 기존 "사용자가 directive를 내리면 실행"과의 **가장 큰 차이점**이다.

---

## 1. Proposal 생성 트리거

에이전트가 Proposal을 생성하는 5가지 트리거:

### 트리거 1: SharedContext 수신

```
다른 부서에서 SharedContext가 전파됨
  → 에이전트가 분석: "이 API 변경이 우리 부서에 영향 있음"
  → Proposal 생성: "프론트엔드 User 컴포넌트의 API 호출을 v2로 업데이트 제안"
```

### 트리거 2: 정기 코드 분석 (Patrol)

```
에이전트가 주기적으로 워킹디렉터리를 분석
  → 문제 발견: "테스트 커버리지 60% → 기준 80% 미달"
  → Proposal 생성: "누락된 유닛 테스트 20개 추가 제안"
```

### 트리거 3: 태스크 완료 후 후속 제안

```
에이전트가 태스크 완료
  → 후속 작업 인지: "이 리팩터링 후 성능 테스트가 필요함"
  → Proposal 생성: "리팩터링된 모듈에 대한 벤치마크 실행 제안"
```

### 트리거 4: 에러/장애 감지

```
에이전트가 빌드/테스트 실패 감지
  → 원인 분석: "의존성 버전 충돌로 빌드 실패"
  → Proposal 생성: "의존성 버전을 x.y.z로 업데이트 제안"
```

### 트리거 5: 사용자 요청 기반 탐색

```
사용자가 "백엔드 개선점 찾아봐" 같은 탐색 명령
  → 에이전트가 코드 분석 실행
  → Proposal 여러 개 생성: "이런 것들을 개선하면 좋겠습니다"
```

---

## 2. Proposal 생성 엔진

### 2-1. ProposalGenerator

```rust
struct ProposalGenerator {
    project_id: String,
    department_id: String,
    agent_id: String,
}

impl ProposalGenerator {
    /// SharedContext를 받고 Proposal 생성 여부를 판단
    async fn analyze_shared_context(
        &self,
        context: &SharedContext,
        agent: &Agent,
        dept: &Department,
    ) -> Option<Proposal> {
        // 1. 에이전트에게 분석 요청 (경량 프롬프트)
        let analysis_prompt = format!(
            "다른 부서({})에서 다음 변경사항이 공유되었다:\n\n{}\n\n\
             너의 부서({})에 영향이 있는가? 있다면 어떤 작업이 필요한가?\n\
             JSON 형식으로 답변: {{\"has_impact\": bool, \"title\": str, \"description\": str, \"reason\": str, \"impact\": \"low|medium|high\"}}",
            context.source_department_name,
            context.content,
            dept.name,
        );

        let response = self.run_lightweight_analysis(analysis_prompt, agent).await?;

        if response.has_impact {
            Some(Proposal {
                id: generate_id(),
                project_id: self.project_id.clone(),
                source_department_id: self.department_id.clone(),
                source_agent_id: self.agent_id.clone(),
                target_department_ids: vec![self.department_id.clone()],
                title: response.title,
                description: response.description,
                reason: response.reason,
                estimated_impact: response.impact,
                status: ProposalStatus::Pending,
                created_at: Utc::now(),
                reviewed_at: None,
            })
        } else {
            None
        }
    }

    /// 정기 코드 패트롤
    async fn run_patrol(
        &self,
        agent: &Agent,
        dept: &Department,
    ) -> Vec<Proposal> {
        let patrol_prompt = format!(
            "너는 {} 부서의 {}이다.\n\
             워킹디렉터리를 분석하고, 개선이 필요한 항목을 찾아라.\n\
             각 항목을 JSON 배열로 반환:\n\
             [{{\"title\": str, \"description\": str, \"reason\": str, \"impact\": \"low|medium|high\"}}]",
            dept.name,
            agent.role.name,
        );

        let response = self.run_lightweight_analysis(patrol_prompt, agent).await;
        // ... parse and create Proposals
        vec![]
    }
}
```

### 2-2. Lightweight Analysis (경량 분석)

Proposal 생성을 위한 분석은 **경량 모드**로 실행한다:
- 전체 태스크 실행보다 훨씬 짧은 타임아웃 (30초)
- 파일 수정 없음 (read-only)
- 결과는 JSON 구조화

```rust
async fn run_lightweight_analysis(
    &self,
    prompt: &str,
    agent: &Agent,
) -> Option<AnalysisResponse> {
    // claude: --max-tokens 500 으로 짧게
    // codex: exec 대신 분석만
    // gemini: -y 없이 read-only
    let args = build_analysis_cli_args(agent, prompt);
    let output = execute_cli_command(args, &self.workdir, Duration::from_secs(30)).await;
    parse_json_response(&output)
}
```

---

## 3. Proposal 워크플로우

```
                    ┌─────────────────┐
                    │   Proposal 생성   │
                    └────────┬────────┘
                             │
                             ▼
                    ┌─────────────────┐
                    │    Pending       │ ←─ 사용자에게 알림 (WebSocket + Dashboard)
                    └────────┬────────┘
                             │
                    ┌────────┴────────┐
                    ▼                 ▼
           ┌──────────────┐  ┌──────────────┐
           │   Approved    │  │   Rejected    │
           └───────┬──────┘  └──────────────┘
                   │
                   ▼
           ┌──────────────┐
           │ Task(s) 생성  │ ←─ Proposal → Task 자동 변환
           └───────┬──────┘
                   │
                   ▼
           ┌──────────────┐
           │  InProgress   │ ←─ TaskExecutor가 실행
           └───────┬──────┘
                   │
              ┌────┴────┐
              ▼         ▼
      ┌───────────┐ ┌────────┐
      │ Completed  │ │ Failed  │
      └───────────┘ └────────┘
```

### 3-1. Proposal → Task 변환

```rust
impl ProposalWorkflow {
    /// 제안 승인 시 태스크 자동 생성
    async fn approve_proposal(
        &self,
        proposal_id: &str,
        user_comment: Option<String>,
    ) -> Vec<Task> {
        let proposal = self.store.get_proposal(proposal_id).await;
        let mut tasks = vec![];

        // 각 대상 부서별로 태스크 생성
        for dept_id in &proposal.target_department_ids {
            // 해당 부서에서 적합한 에이전트 선택
            let agent = self.select_best_agent(dept_id, &proposal).await;

            let task = Task {
                id: generate_id(),
                project_id: proposal.project_id.clone(),
                department_id: dept_id.clone(),
                proposal_id: Some(proposal_id.to_string()),
                assigned_agent_id: agent.id.clone(),
                title: format!("[제안] {}", proposal.title),
                description: format!(
                    "{}\n\n---\n원본 제안: {}\n사유: {}\n사용자 코멘트: {}",
                    proposal.description,
                    proposal.title,
                    proposal.reason,
                    user_comment.as_deref().unwrap_or("없음"),
                ),
                status: TaskStatus::Queued,
                result: None,
                created_at: Utc::now(),
                started_at: None,
                completed_at: None,
            };

            tasks.push(task);
        }

        tasks
    }
}
```

### 3-2. 자동 승인 모드

`ProjectSettings.auto_approve_proposals = true`이면:
- Low/Medium impact 제안은 자동 승인
- High/Critical impact 제안은 여전히 사용자 승인 필요

---

## 4. Patrol (정기 분석) 스케줄러

### 4-1. Patrol 주기

```rust
struct PatrolScheduler {
    /// 정기 분석 주기 (기본: 1시간)
    interval: Duration,
    /// 부서별 마지막 패트롤 시각
    last_patrol: HashMap<String, DateTime<Utc>>,
}

impl PatrolScheduler {
    async fn maybe_run_patrol(
        &mut self,
        dept: &Department,
        agents: &[Agent],
        state: &AppState,
    ) {
        let last = self.last_patrol.get(&dept.id)
            .copied()
            .unwrap_or(DateTime::UNIX_EPOCH);

        if Utc::now() - last >= self.interval {
            // idle 상태인 에이전트 중 하나를 선택하여 패트롤 실행
            if let Some(agent) = agents.iter().find(|a| a.is_idle(state)) {
                let generator = ProposalGenerator::new(&dept, agent);
                let proposals = generator.run_patrol(agent, dept).await;

                for proposal in proposals {
                    state.save_proposal(proposal).await;
                    state.broadcast_ws(WsEvent::ProposalCreated { proposal }).await;
                }

                self.last_patrol.insert(dept.id.clone(), Utc::now());
            }
        }
    }
}
```

### 4-2. Patrol 분석 항목 (부서 카테고리별)

| 카테고리 | 분석 항목 |
|---------|----------|
| Backend | 미사용 엔드포인트, 에러 핸들링 누락, 테스트 커버리지, 성능 병목 |
| Frontend | 접근성 이슈, 번들 사이즈, 미사용 컴포넌트, 타입 안전성 |
| Mobile | 플랫폼별 호환성, 메모리 누수 패턴, 미사용 리소스 |
| ML | 모델 성능 저하, 데이터 드리프트, 훈련 파이프라인 효율 |
| QA | 테스트 갭, 플레이키 테스트, 커버리지 추세 |
| Finance | 데이터 정합성, 보고서 정확도, 규정 준수 |

---

## 5. 제안 품질 관리

### 5-1. 중복 제안 방지

```rust
impl ProposalDeduplicator {
    /// 새 제안이 기존 제안과 유사한지 검사
    fn is_duplicate(&self, new: &Proposal, existing: &[Proposal]) -> bool {
        existing.iter().any(|p| {
            p.status != ProposalStatus::Rejected
                && p.source_department_id == new.source_department_id
                && self.title_similarity(&p.title, &new.title) > 0.8
        })
    }
}
```

### 5-2. 제안 빈도 제한

- 부서당 시간당 최대 5개 제안
- 거절된 제안과 유사한 제안은 7일간 재생성 금지
- Critical impact 제안은 제한 없음

### 5-3. 사용자 피드백 학습

```rust
struct ProposalFeedbackTracker {
    /// 카테고리별 승인율 추적
    approval_rates: HashMap<ContextType, f64>,
    /// 승인율이 낮은 카테고리의 제안은 자동 필터링
    min_approval_rate: f64,  // default: 0.3
}
```

---

## 6. 알림 & UI 연동

### 6-1. WebSocket 이벤트

```typescript
// 새 제안 알림
{ type: "proposal:created", proposal: Proposal }

// 제안 상태 변경
{ type: "proposal:status_changed", proposal_id: string, status: ProposalStatus }

// 제안에서 생성된 태스크 시작
{ type: "proposal:task_started", proposal_id: string, task_id: string }
```

### 6-2. 대시보드 알림 배지

```
🔔 3개의 새 제안이 있습니다
  - [High] 백엔드: User API v2 스키마 변경 제안
  - [Medium] 프론트엔드: 접근성 개선 (ARIA 라벨 추가)
  - [Low] QA: 플레이키 테스트 3개 수정 제안
```

---

## 7. 구현 태스크

### 7-1. 핵심 모듈

- [ ] `src/application/usecases/proposal_generator.rs` — Proposal 생성 엔진
- [ ] `src/application/usecases/proposal_workflow.rs` — 승인/거절/태스크 변환 (Phase 1에서 시작, 여기서 완성)
- [ ] `src/application/usecases/patrol_scheduler.rs` — 정기 분석 스케줄러
- [ ] `src/application/usecases/proposal_deduplicator.rs` — 중복 방지
- [ ] `src/application/usecases/lightweight_analysis.rs` — 경량 분석 실행기

### 7-2. 저장소

- [ ] Proposal 피드백 트래커 저장

### 7-3. 완료 기준

- [ ] SharedContext 수신 시 에이전트가 자동으로 Proposal 생성
- [ ] 정기 Patrol이 동작하여 개선 제안 생성
- [ ] 사용자가 Proposal을 승인하면 Task가 자동 생성되어 실행
- [ ] 중복 제안이 필터링됨
- [ ] WebSocket으로 제안 알림이 실시간 전달됨
- [ ] 자동 승인 모드가 정상 동작
