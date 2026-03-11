# Phase 3: Cross-Department Collaboration

## 목표

서로 다른 부서의 에이전트들이 **컨텍스트를 공유**하고,
관련 부서에 **영향을 자동 전파**하며,
부서 간 **자율적 협업**이 가능한 시스템을 구축한다.

---

## 1. 핵심 메커니즘

```
백엔드 에이전트가 API 변경
    │
    ▼
SharedContext 자동 발행
    │
    ├──→ 프론트엔드 에이전트에게 전달
    │       └─ "API 응답 필드가 바뀌었는데, UI도 수정할까?" → Proposal 생성
    │
    └──→ 모바일 에이전트에게 전달
            └─ "이 API 우리도 쓰는데, SDK 업데이트 필요해" → Proposal 생성
```

---

## 2. Event Bus 설계

### 2-1. 프로젝트 레벨 이벤트 버스

```rust
/// 프로젝트 내 부서 간 이벤트 전파
struct ProjectEventBus {
    project_id: String,
    /// 부서별 구독자 — 이벤트 타입별로 구독
    subscribers: HashMap<String, Vec<EventSubscription>>,
    /// 이벤트 큐
    event_queue: VecDeque<ProjectEvent>,
}

struct EventSubscription {
    department_id: String,
    /// 관심 있는 이벤트 타입
    interest: Vec<ContextType>,
}

enum ProjectEvent {
    /// 태스크 완료 → 크로스 영향 감지됨
    CrossImpactDetected {
        source_department_id: String,
        source_task_id: String,
        impact: CrossImpact,
    },
    /// SharedContext 발행됨
    ContextShared {
        context: SharedContext,
    },
    /// Proposal 생성됨
    ProposalCreated {
        proposal: Proposal,
    },
    /// 부서 상태 변경
    DepartmentStatusChanged {
        department_id: String,
        status: DepartmentStatus,
    },
}
```

### 2-2. 구독 규칙 (자동 설정)

부서 카테고리 기반으로 기본 구독을 자동 설정한다:

| 부서 카테고리 | 자동 구독 이벤트 |
|-------------|----------------|
| Backend | `SchemaChange`, `DependencyUpdate` |
| Frontend | `ApiChange`, `DesignChange`, `DependencyUpdate` |
| Mobile | `ApiChange`, `DesignChange` |
| ML | `SchemaChange`, `ApiChange` |
| DevOps | `DependencyUpdate`, `ApiChange` |
| QA | `ApiChange`, `SchemaChange` |
| Finance | `BusinessRule` |
| Business | `BusinessRule`, `ApiChange` |
| Design | `DesignChange` |

사용자가 커스텀 구독을 추가/제거할 수도 있다.

---

## 3. SharedContext 생성 흐름

### 3-1. 자동 생성 (태스크 완료 후)

```
1. 에이전트가 태스크 완료
2. cross_impact_detector가 결과 분석
3. 영향 감지되면 SharedContext 자동 생성
4. EventBus를 통해 구독 부서에 전파
5. 전파받은 부서의 에이전트가 컨텍스트 확인
6. 필요 시 Proposal 생성
```

### 3-2. SharedContext 내용 자동 생성

```rust
impl CrossImpactDetector {
    /// 태스크 결과에서 크로스 부서 영향을 감지하고 SharedContext 생성
    async fn detect_and_create_context(
        &self,
        task_result: &TaskResult,
        source_dept: &Department,
    ) -> Vec<SharedContext> {
        let mut contexts = vec![];

        // 1. 파일 변경 기반 감지
        for file in &task_result.files_changed {
            if let Some(impact) = self.classify_file_impact(file, source_dept) {
                contexts.push(self.create_context_from_impact(impact));
            }
        }

        // 2. stdout 기반 감지 (에이전트가 명시적으로 언급한 경우)
        if let Some(stdout) = &task_result.stdout_excerpt {
            if let Some(impact) = self.parse_explicit_cross_reference(stdout) {
                contexts.push(self.create_context_from_impact(impact));
            }
        }

        contexts
    }
}
```

### 3-3. 파일 패턴 기반 영향 분류

```rust
fn classify_file_impact(&self, file: &str, dept: &Department) -> Option<CrossImpact> {
    let patterns = vec![
        // API 관련
        (r"(routes|endpoints|api|controllers)/", ContextType::ApiChange),
        (r"(openapi|swagger|\.proto|\.graphql)", ContextType::ApiChange),
        // 스키마 관련
        (r"(migrations?|schema|models?/)", ContextType::SchemaChange),
        (r"\.(sql|prisma)$", ContextType::SchemaChange),
        // 의존성 관련
        (r"(package\.json|Cargo\.toml|pyproject\.toml|go\.mod)", ContextType::DependencyUpdate),
        // 디자인 관련
        (r"(tokens?|theme|styles?/global)", ContextType::DesignChange),
        // 비즈니스 로직
        (r"(policies|rules|config/business)", ContextType::BusinessRule),
    ];

    for (pattern, ctx_type) in &patterns {
        if Regex::new(pattern).unwrap().is_match(file) {
            return Some(CrossImpact {
                impact_type: ctx_type.clone(),
                description: format!("{} 파일 변경: {}", ctx_type, file),
                affected_files: vec![file.to_string()],
                suggested_targets: self.suggest_targets(ctx_type, dept),
            });
        }
    }
    None
}
```

---

## 4. 컨텍스트 전파 & 소비

### 4-1. 전파 흐름

```rust
impl ProjectEventBus {
    async fn propagate_context(&self, context: SharedContext, state: &AppState) {
        // 1. 관련 부서 찾기 (구독 기반 + 명시적 타겟)
        let target_depts = self.find_interested_departments(&context);

        for dept_id in target_depts {
            // 2. 해당 부서의 pending contexts에 추가
            state.add_pending_context(&dept_id, &context).await;

            // 3. WebSocket 이벤트 발행
            state.broadcast_ws(WsEvent::ContextShared {
                context: context.clone(),
            }).await;

            // 4. 해당 부서에 활성 에이전트가 있으면 → 자동 분석 트리거
            if let Some(agent) = state.get_idle_agent(&dept_id).await {
                self.trigger_context_analysis(agent, &context, state).await;
            }
        }
    }
}
```

### 4-2. 에이전트의 컨텍스트 소비

에이전트가 다음 태스크를 실행할 때, 미확인 SharedContext가 있으면:

1. **자동 주입** — 시스템 프롬프트의 `[컨텍스트]` 섹션에 포함
2. **에이전트 판단** — 에이전트가 "이건 내 부서에 영향이 있다" → Proposal 자동 생성
3. **확인 처리** — consumed_by에 부서 ID 추가

---

## 5. 부서 간 의존성 그래프

### 5-1. 자동 의존성 감지

프로젝트 내 부서 간 의존성을 자동으로 추적한다:

```rust
struct DepartmentDependencyGraph {
    project_id: String,
    /// (소스 부서, 대상 부서) → 의존 관계
    edges: Vec<DependencyEdge>,
}

struct DependencyEdge {
    from_department_id: String,
    to_department_id: String,
    dependency_type: ContextType,
    /// SharedContext 발생 횟수 기반 가중치
    weight: u32,
    last_interaction: DateTime<Utc>,
}
```

### 5-2. 시각화 (대시보드용)

```
         ┌──────────┐
         │ Frontend │
         └────┬─────┘
    ApiChange │  DesignChange
              ▼          ▲
         ┌──────────┐   │
         │ Backend  │   │
         └────┬─────┘   │
  SchemaChange│         │
              ▼         │
         ┌──────────┐  │
         │    ML    │  │
         └──────────┘  │
                       │
         ┌──────────┐  │
         │  Design  ├──┘
         └──────────┘
```

---

## 6. 컨텍스트 요약 & 압축

SharedContext가 누적되면 오래된 것은 요약하여 압축한다:

```rust
struct ContextSummarizer {
    /// 7일 이상 된 컨텍스트는 요약으로 압축
    retention_days: u32,          // default: 7
    /// 요약 시 AI 에이전트 사용 (간단한 요약)
    use_ai_summarization: bool,   // default: false (시작은 단순 트렁케이션)
}
```

---

## 7. 구현 태스크

### 7-1. 핵심 모듈

- [ ] `src/application/usecases/event_bus.rs` — ProjectEventBus 구현
- [ ] `src/application/usecases/cross_impact_detector.rs` — 크로스 부서 영향 감지 (Phase 2에서 시작, 여기서 완성)
- [ ] `src/application/usecases/context_propagation.rs` — 컨텍스트 전파 로직
- [ ] `src/application/usecases/dependency_graph.rs` — 부서 간 의존성 그래프

### 7-2. 저장소

- [ ] `src/adapters/outbound/persistence/shared_context_store.rs` — SharedContext CRUD
- [ ] `src/adapters/outbound/persistence/dependency_graph_store.rs` — 의존성 그래프 저장

### 7-3. 완료 기준

- [ ] 태스크 완료 후 크로스 부서 영향이 자동 감지됨
- [ ] SharedContext가 관련 부서에 자동 전파됨
- [ ] 전파된 컨텍스트가 다음 태스크 프롬프트에 자동 주입됨
- [ ] 부서 간 의존성 그래프가 자동 업데이트됨
- [ ] WebSocket으로 컨텍스트 공유 이벤트가 실시간 전달됨
