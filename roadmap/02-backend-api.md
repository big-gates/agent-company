# Phase 1: Backend API 재설계

## 목표

새 데이터 모델(Project → Department → Agent)에 맞춰 REST API를 전면 재설계한다.
기존 `/api/runtime/*` 단일 네임스페이스를 **리소스 중심 RESTful API**로 교체한다.

---

## 1. API 네임스페이스 설계

```
/api/v1/
├── projects/                          # 프로젝트 CRUD
│   ├── POST   /                       # 프로젝트 생성
│   ├── GET    /                       # 프로젝트 목록
│   ├── GET    /:projectId             # 프로젝트 상세
│   ├── PUT    /:projectId             # 프로젝트 수정
│   ├── DELETE /:projectId             # 프로젝트 삭제
│   │
│   ├── departments/                   # 부서 CRUD
│   │   ├── POST   /:projectId/departments
│   │   ├── GET    /:projectId/departments
│   │   ├── GET    /:projectId/departments/:deptId
│   │   ├── PUT    /:projectId/departments/:deptId
│   │   ├── DELETE /:projectId/departments/:deptId
│   │   │
│   │   ├── agents/                    # 에이전트 CRUD
│   │   │   ├── POST   /:projectId/departments/:deptId/agents
│   │   │   ├── GET    /:projectId/departments/:deptId/agents
│   │   │   ├── GET    /:projectId/departments/:deptId/agents/:agentId
│   │   │   ├── PUT    /:projectId/departments/:deptId/agents/:agentId
│   │   │   └── DELETE /:projectId/departments/:deptId/agents/:agentId
│   │   │
│   │   └── tasks/                     # 태스크
│   │       ├── POST   /:projectId/departments/:deptId/tasks
│   │       ├── GET    /:projectId/departments/:deptId/tasks
│   │       └── GET    /:projectId/departments/:deptId/tasks/:taskId
│   │
│   ├── proposals/                     # 제안
│   │   ├── GET    /:projectId/proposals
│   │   ├── GET    /:projectId/proposals/:proposalId
│   │   ├── POST   /:projectId/proposals/:proposalId/approve
│   │   ├── POST   /:projectId/proposals/:proposalId/reject
│   │   └── GET    /:projectId/proposals/pending    # 대기 중 제안만
│   │
│   ├── contexts/                      # 부서 간 공유 컨텍스트
│   │   ├── GET    /:projectId/contexts
│   │   └── GET    /:projectId/contexts/:contextId
│   │
│   └── dashboard/                     # 대시보드 집계 데이터
│       ├── GET    /:projectId/dashboard/summary
│       └── GET    /:projectId/dashboard/activity
│
└── ws/                                # WebSocket
    └── /ws/projects/:projectId        # 프로젝트별 실시간 스트림
```

---

## 2. 주요 API 상세

### 2-1. Project APIs

#### `POST /api/v1/projects` — 프로젝트 생성

```json
// Request
{
  "name": "내 스타트업",
  "description": "AI 기반 커머스 플랫폼",
  "settings": {
    "auto_approve_proposals": false,
    "cross_department_sharing": true
  }
}

// Response 201
{
  "id": "01JQ...",
  "name": "내 스타트업",
  "description": "AI 기반 커머스 플랫폼",
  "settings": { ... },
  "created_at": "2026-03-11T...",
  "departments": [],
  "stats": {
    "department_count": 0,
    "agent_count": 0,
    "pending_proposals": 0
  }
}
```

#### `GET /api/v1/projects` — 프로젝트 목록

```json
// Response 200
{
  "projects": [
    {
      "id": "01JQ...",
      "name": "내 스타트업",
      "department_count": 5,
      "agent_count": 8,
      "active_tasks": 3,
      "pending_proposals": 2,
      "updated_at": "2026-03-11T..."
    }
  ]
}
```

### 2-2. Department APIs

#### `POST /api/v1/projects/:projectId/departments` — 부서 생성

```json
// Request
{
  "name": "백엔드",
  "category": "backend",
  "workdir": "/Users/foo/projects/my-startup/backend",
  "description": "API 서버 개발",
  "settings": {
    "tech_stack": ["Rust", "Axum", "PostgreSQL"],
    "max_agents": 3
  }
}

// Response 201
{
  "id": "01JQ...",
  "project_id": "01JQ...",
  "name": "백엔드",
  "category": "backend",
  "workdir": "/Users/foo/projects/my-startup/backend",
  "workdir_status": {        // 자동 감지
    "exists": true,
    "is_git_repo": true,
    "detected_tech": ["Rust", "Axum"],
    "file_count": 142
  },
  "agents": [],
  "active_tasks": 0
}
```

### 2-3. Agent APIs

#### `POST /api/v1/projects/:pid/departments/:did/agents` — 에이전트 추가

```json
// Request
{
  "name": "Claude Developer",
  "agent_type": "claude",
  "role": {
    "name": "developer",
    "description": "백엔드 API 개발 담당",
    "capabilities": ["code-write", "test-run", "code-review"]
  },
  "model_override": "claude-sonnet-4-20250514",
  "settings": {
    "auto_execute": true,
    "max_concurrent_tasks": 1
  }
}

// Response 201
{
  "id": "01JQ...",
  "department_id": "01JQ...",
  "name": "Claude Developer",
  "agent_type": "claude",
  "role": { ... },
  "is_active": true,
  "cli_available": true      // 해당 CLI가 시스템에 설치되어 있는지
}
```

### 2-4. Proposal APIs

#### `GET /api/v1/projects/:pid/proposals/pending` — 대기 중 제안

```json
// Response 200
{
  "proposals": [
    {
      "id": "01JQ...",
      "source": {
        "department": "백엔드",
        "agent": "Claude Developer"
      },
      "targets": ["프론트엔드", "ML"],
      "title": "User API v2 스키마 변경 제안",
      "description": "사용자 프로필에 preferences 필드를 추가하면 ...",
      "reason": "ML 모델의 개인화 정확도를 15% 향상시킬 수 있습니다",
      "estimated_impact": "high",
      "created_at": "2026-03-11T..."
    }
  ]
}
```

#### `POST /api/v1/projects/:pid/proposals/:id/approve` — 제안 승인

```json
// Request (옵션: 승인 시 코멘트)
{
  "comment": "좋은 제안이네. 다만 preferences 필드는 optional로 해줘",
  "modified_scope": null     // 스코프 조정이 필요하면 여기에
}

// Response 200
{
  "proposal_id": "01JQ...",
  "status": "approved",
  "created_tasks": [
    {
      "task_id": "01JQ...",
      "department": "백엔드",
      "agent": "Claude Developer",
      "title": "User API v2 스키마 변경 구현"
    },
    {
      "task_id": "01JQ...",
      "department": "프론트엔드",
      "agent": "Gemini Frontend Dev",
      "title": "User 프로필 UI에 preferences 반영"
    }
  ]
}
```

### 2-5. Task APIs

#### `POST /api/v1/projects/:pid/departments/:did/tasks` — 직접 태스크 생성

```json
// Request (사용자가 직접 에이전트에게 작업 할당)
{
  "title": "로그인 API 버그 수정",
  "description": "토큰 만료 시 500 에러 반환하는 문제",
  "assigned_agent_id": "01JQ...",
}

// Response 201
{
  "id": "01JQ...",
  "status": "queued",
  "assigned_agent": "Claude Developer",
  "department": "백엔드"
}
```

### 2-6. Dashboard APIs

#### `GET /api/v1/projects/:pid/dashboard/summary` — 프로젝트 대시보드

```json
{
  "project": {
    "id": "01JQ...",
    "name": "내 스타트업"
  },
  "departments": [
    {
      "id": "01JQ...",
      "name": "백엔드",
      "category": "backend",
      "agents": [
        {
          "id": "01JQ...",
          "name": "Claude Developer",
          "status": "idle",       // idle | working | error
          "current_task": null,
          "tasks_completed_today": 3
        }
      ],
      "recent_activity": [
        {
          "type": "task_completed",
          "title": "로그인 API 버그 수정",
          "agent": "Claude Developer",
          "at": "2026-03-11T..."
        }
      ]
    }
  ],
  "pending_proposals": 2,
  "active_tasks": 3,
  "completed_tasks_today": 7
}
```

---

## 3. WebSocket 재설계

기존 단일 `/ws/runtime` → **프로젝트별 WebSocket**.

```
ws://127.0.0.1:4070/ws/projects/:projectId
```

### 이벤트 타입

```typescript
type WsEvent =
  | { type: "agent:status_changed"; department_id: string; agent_id: string; status: "idle" | "working" | "error" }
  | { type: "task:started"; task_id: string; department_id: string; agent_id: string }
  | { type: "task:progress"; task_id: string; percent: number; message: string }
  | { type: "task:completed"; task_id: string; result: TaskResult }
  | { type: "task:failed"; task_id: string; error: string }
  | { type: "proposal:created"; proposal: Proposal }
  | { type: "context:shared"; context: SharedContext }
  | { type: "agent:stdout"; task_id: string; agent_id: string; line: string }
```

---

## 4. 기존 API 매핑 (삭제 대상)

| 기존 API | 대체 | 비고 |
|---------|------|------|
| `POST /api/runtime/workdir` | `POST /api/v1/projects` + `POST .../departments` | 워크스페이스 초기화 → 프로젝트+부서 생성 |
| `POST /api/runtime/directives` | `POST .../tasks` 또는 Proposal 승인 | directive → task |
| `GET /api/runtime/status` | `GET .../dashboard/summary` | 상태 조회 |
| `POST /api/runtime/agents` | `POST .../departments/:did/agents` | 부서 귀속 |
| `GET /api/runtime/experience-stats` | `GET .../dashboard/activity` | 통계 |
| `POST /api/runtime/pause\|resume` | 부서별 또는 에이전트별 pause/resume | 세분화 |
| `ws://*/ws/runtime` | `ws://*/ws/projects/:pid` | 프로젝트별 |

---

## 5. Axum 라우터 구조

```rust
// src/adapters/inbound/http/mod.rs

pub fn api_router(state: AppState) -> Router {
    Router::new()
        .nest("/api/v1", api_v1_router(state))
}

fn api_v1_router(state: AppState) -> Router {
    Router::new()
        .nest("/projects", project_routes(state.clone()))
        .route("/ws/projects/:project_id", get(ws_handler))
}

fn project_routes(state: AppState) -> Router {
    Router::new()
        .route("/", post(create_project).get(list_projects))
        .route("/:project_id", get(get_project).put(update_project).delete(delete_project))
        .nest("/:project_id/departments", department_routes(state.clone()))
        .nest("/:project_id/proposals", proposal_routes(state.clone()))
        .nest("/:project_id/contexts", context_routes(state.clone()))
        .nest("/:project_id/dashboard", dashboard_routes(state))
}

fn department_routes(state: AppState) -> Router {
    Router::new()
        .route("/", post(create_department).get(list_departments))
        .route("/:dept_id", get(get_department).put(update_department).delete(delete_department))
        .nest("/:dept_id/agents", agent_routes(state.clone()))
        .nest("/:dept_id/tasks", task_routes(state))
}
```

---

## 6. 구현 태스크

### 6-1. HTTP 핸들러

- [ ] `src/adapters/inbound/http/projects.rs` — Project CRUD 핸들러
- [ ] `src/adapters/inbound/http/departments.rs` — Department CRUD 핸들러
- [ ] `src/adapters/inbound/http/agents.rs` — Agent CRUD 핸들러
- [ ] `src/adapters/inbound/http/proposals.rs` — Proposal 핸들러 (조회, 승인, 거절)
- [ ] `src/adapters/inbound/http/tasks.rs` — Task 핸들러
- [ ] `src/adapters/inbound/http/dashboard.rs` — Dashboard 집계 핸들러
- [ ] `src/adapters/inbound/http/ws.rs` — 프로젝트별 WebSocket 핸들러
- [ ] `src/adapters/inbound/http/mod.rs` — 라우터 재구성

### 6-2. Application Layer (UseCases)

- [ ] `src/application/usecases/project_management.rs` — 프로젝트 생성/수정/삭제 로직
- [ ] `src/application/usecases/department_management.rs` — 부서 관리 + workdir 검증
- [ ] `src/application/usecases/agent_management.rs` — 에이전트 배치/설정 + CLI 가용성 체크
- [ ] `src/application/usecases/task_execution.rs` — 태스크 큐잉/실행/완료 처리
- [ ] `src/application/usecases/proposal_workflow.rs` — 제안 생성/승인/거절→태스크 변환

### 6-3. DTO

- [ ] `src/application/dto/project.rs` — Request/Response DTO
- [ ] `src/application/dto/department.rs`
- [ ] `src/application/dto/agent.rs`
- [ ] `src/application/dto/proposal.rs`
- [ ] `src/application/dto/task.rs`
- [ ] `src/application/dto/dashboard.rs`

### 6-4. 완료 기준

- [ ] 모든 CRUD API가 정상 동작 (수동 테스트 또는 통합 테스트)
- [ ] WebSocket이 프로젝트별로 이벤트 브로드캐스트
- [ ] 기존 `/api/runtime/*` 라우트 제거 (또는 deprecated 경고)
