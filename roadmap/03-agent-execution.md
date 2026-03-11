# Phase 2: Agent Execution Engine

## 목표

부서별 워킹디렉터리에서 독립적으로 에이전트를 실행하는 엔진을 구축한다.
기존 고정 사이클(PLAN→WORK→REVIEW→COMPOUND) 대신 **태스크 기반 실행**으로 전환한다.

---

## 1. 실행 모델 변경

### AS-IS (기존)

```
directive → PLAN → WORK → REVIEW → COMPOUND → CYCLE_END
             │      │       │         │
           chief   lead   chief     chief
           (고정)  (고정)  (고정)    (고정)
```

- 5단계 고정 사이클
- 계층별 역할 고정
- 전체 워크스페이스에서 실행

### TO-BE (신규)

```
Task → Agent가 workdir에서 실행 → 결과 보고
        │
        ├─ 필요 시 다른 부서에 SharedContext 발행
        └─ 필요 시 Proposal 생성 (크로스 부서 작업 제안)
```

- 태스크 단위 실행 (단순하고 명확)
- 에이전트 역할은 사용자가 자유 정의
- 부서별 워킹디렉터리에서 격리 실행

---

## 2. Task Executor 설계

### 2-1. TaskExecutor (핵심 엔진)

```rust
/// 부서별 태스크 실행 엔진
struct TaskExecutor {
    project_id: String,
    department_id: String,
    workdir: PathBuf,
}

impl TaskExecutor {
    /// 태스크를 에이전트에게 할당하여 실행
    async fn execute_task(
        &self,
        task: &Task,
        agent: &Agent,
        context: ExecutionContext,
    ) -> Result<TaskResult, ExecutionError> {
        // 1. 시스템 프롬프트 조립
        let system_prompt = self.build_system_prompt(agent, &context);

        // 2. 태스크 프롬프트 조립
        let task_prompt = self.build_task_prompt(task, &context);

        // 3. CLI 인자 조립 (기존 cli_resolution.rs 재사용)
        let cli_args = resolve_cli_args(agent, &system_prompt, &task_prompt);

        // 4. 실행 (기존 command_execution.rs 재사용)
        let output = execute_cli_command(cli_args, &self.workdir, timeout).await?;

        // 5. 결과 분석
        let result = self.analyze_output(output, task).await;

        // 6. 크로스 부서 영향도 감지
        if let Some(shared) = self.detect_cross_department_impact(&result) {
            self.publish_shared_context(shared).await;
        }

        Ok(result)
    }
}
```

### 2-2. ExecutionContext (실행 컨텍스트)

```rust
struct ExecutionContext {
    /// 프로젝트 정보
    project_name: String,
    /// 부서 정보
    department_name: String,
    department_category: DepartmentCategory,
    tech_stack: Vec<String>,
    /// 워킹디렉터리 분석 결과 (project_analyzer 재사용)
    workdir_analysis: Option<ProjectContext>,
    /// 부서 내 다른 에이전트 정보
    sibling_agents: Vec<AgentSummary>,
    /// 이 부서가 수신한 미확인 SharedContext
    pending_shared_contexts: Vec<SharedContext>,
    /// 최근 태스크 결과 (히스토리)
    recent_task_results: Vec<TaskResultSummary>,
    /// 사용자 코멘트 (있을 경우)
    user_comment: Option<String>,
}
```

---

## 3. 시스템 프롬프트 전략

기존: AGENTS.md에서 가이드라인 추출 + RAG 컨텍스트 주입

신규: **부서/에이전트 설정 기반 동적 프롬프트 조립**

### 3-1. 프롬프트 구조

```
[시스템 프롬프트]
- 너는 {project_name} 프로젝트의 {department_name} 부서에서 일하는 {agent.role.name}이다.
- 역할: {agent.role.description}
- 능력: {agent.role.capabilities}
- 워킹디렉터리: {workdir} ({tech_stack})
- 부서 내 동료: {sibling_agents}

[컨텍스트]
- 프로젝트 구조: {workdir_analysis}
- 다른 부서에서 공유된 변경사항: {pending_shared_contexts}
- 최근 작업 기록: {recent_task_results}

[커스텀 시스템 프롬프트]
- {agent.settings.custom_system_prompt}

[태스크]
- {task.title}: {task.description}
- 사용자 코멘트: {user_comment}
```

### 3-2. 부서 카테고리별 기본 프롬프트 보강

| 카테고리 | 자동 추가 지시사항 |
|---------|------------------|
| Backend | "API 변경 시 스키마와 엔드포인트 목록을 결과에 포함해라" |
| Frontend | "UI 변경 시 영향받는 컴포넌트와 라우트를 결과에 포함해라" |
| Mobile | "플랫폼별 차이점과 테스트 디바이스 정보를 결과에 포함해라" |
| ML | "모델 성능 메트릭 변화를 결과에 포함해라" |
| Finance | "재무 데이터 변경 시 영향 범위를 결과에 포함해라" |
| Design | "변경된 디자인 토큰/컴포넌트를 결과에 포함해라" |
| QA | "테스트 커버리지 변화를 결과에 포함해라" |

---

## 4. 태스크 큐 & 스케줄링

### 4-1. 부서별 태스크 큐

```rust
struct DepartmentTaskQueue {
    department_id: String,
    /// 대기 중 태스크 (FIFO, 우선순위 조정 가능)
    queued: VecDeque<Task>,
    /// 실행 중 태스크 (에이전트별 max_concurrent_tasks 제한)
    running: HashMap<String, Task>,  // agent_id → Task
}
```

### 4-2. 스케줄링 규칙

1. **에이전트 가용성 체크** — `max_concurrent_tasks` 미달인 에이전트에게만 할당
2. **태스크 우선순위** — 사용자 직접 생성 > 제안 승인 > 에이전트 자체 생성
3. **에이전트 매칭** — 태스크의 요구 capability와 에이전트 capabilities 매칭
4. **부서 내 복수 에이전트** — 같은 부서에 여러 에이전트가 있으면 병렬 실행 가능

### 4-3. 실행 루프 (부서별)

```rust
/// 부서별 실행 루프 — tokio::spawn으로 독립 구동
async fn department_execution_loop(
    dept_id: String,
    state: Arc<AppState>,
) {
    loop {
        // 1. 큐에서 다음 태스크 가져오기
        let next_task = state.get_next_task(&dept_id).await;

        if let Some(task) = next_task {
            // 2. 적합한 에이전트 선택
            let agent = state.select_agent(&dept_id, &task).await;

            // 3. 실행 (non-blocking spawn)
            let state_clone = state.clone();
            tokio::spawn(async move {
                let executor = TaskExecutor::new(&dept_id, &workdir);
                let result = executor.execute_task(&task, &agent, context).await;

                // 4. 결과 저장 + 이벤트 발행
                state_clone.complete_task(&task.id, result).await;
            });
        }

        // 5. 루프 간격
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
```

---

## 5. CLI 실행 매핑 (기존 재사용)

에이전트 타입별 CLI 호출은 기존 `cli_resolution.rs` 로직을 거의 그대로 재사용한다.

| Agent Type | CLI Command | 핵심 인자 |
|-----------|------------|----------|
| Claude | `claude` | `-p --dangerously-skip-permissions --system "<system>" "<prompt>"` |
| Codex | `codex exec` | `-s danger-full-access "<prompt>"` |
| Gemini | `gemini` | `-y -p "<prompt>"` |

**변경점:** `workdir` 인자가 부서별로 달라짐 → CLI 실행 시 `cwd`를 `department.workdir`로 설정.

---

## 6. 결과 분석 & 크로스 부서 감지

### 6-1. 결과 분석

태스크 실행 후 stdout/stderr를 분석하여:

```rust
struct TaskResult {
    summary: String,
    files_changed: Vec<String>,
    stdout_excerpt: Option<String>,
    duration_sec: u64,
    /// 자동 감지된 크로스 부서 영향
    cross_impacts: Vec<CrossImpact>,
}

struct CrossImpact {
    impact_type: ContextType,   // ApiChange, SchemaChange, etc.
    description: String,
    affected_files: Vec<String>,
    suggested_targets: Vec<DepartmentCategory>,  // 영향받을 부서 카테고리
}
```

### 6-2. 크로스 부서 영향 감지 규칙

| 감지 패턴 | 영향 유형 | 대상 부서 |
|----------|---------|----------|
| API 라우트/엔드포인트 파일 변경 | `ApiChange` | Frontend, Mobile |
| DB 마이그레이션/스키마 파일 변경 | `SchemaChange` | Backend, ML |
| 공유 타입/인터페이스 파일 변경 | `DependencyUpdate` | 전체 |
| 디자인 토큰/스타일 파일 변경 | `DesignChange` | Frontend, Mobile |
| 비즈니스 로직/정책 문서 변경 | `BusinessRule` | Finance, Business |
| package.json / Cargo.toml 변경 | `DependencyUpdate` | 관련 부서 |

---

## 7. 에피소드 기록 (기존 experience_store 활용)

태스크 실행 결과를 에피소드로 기록 (기존 로직 부서 스코프로 변경):

```
~/.agentCompany/projects/{pid}/departments/{did}/episodes/{task-id}.json
```

---

## 8. 구현 태스크

### 8-1. 핵심 모듈

- [ ] `src/application/usecases/task_executor.rs` — TaskExecutor 핵심 엔진
- [ ] `src/application/usecases/task_scheduler.rs` — 태스크 큐 & 스케줄링
- [ ] `src/application/usecases/execution_context.rs` — ExecutionContext 조립
- [ ] `src/application/usecases/prompt_builder.rs` — 시스템/태스크 프롬프트 빌더
- [ ] `src/application/usecases/cross_impact_detector.rs` — 크로스 부서 영향 감지

### 8-2. 기존 모듈 리팩터링

- [ ] `cli_resolution.rs` — 부서별 workdir 지원 추가
- [ ] `command_execution.rs` — cwd 파라미터화
- [ ] `project_analyzer.rs` — 부서 workdir 분석으로 확장
- [ ] `experience_store.rs` — 부서 스코프 에피소드 저장

### 8-3. 완료 기준

- [ ] 부서별 독립 태스크 실행 동작
- [ ] claude/codex/gemini 세 타입 모두 부서별 실행 가능
- [ ] 태스크 큐잉 + 스케줄링 동작
- [ ] 크로스 부서 영향 감지 기본 동작
- [ ] 에피소드 기록이 부서별로 저장됨
