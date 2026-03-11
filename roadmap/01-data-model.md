# Phase 0: Foundation — 데이터 모델 재설계

## 목표

기존 단일 워크스페이스 + Chief/Lead/Member 계층 모델을 버리고,
**Project → Department → Agent** 3-tier 모델로 전면 교체한다.

---

## 1. 핵심 엔티티

### 1-1. Project (프로젝트)

사용자가 관리하는 최상위 단위. 하나의 회사, 프로덕트, 또는 목적을 나타낸다.

```rust
struct Project {
    id: String,              // UUID v7 (시간순 정렬 가능)
    name: String,            // "내 스타트업", "사이드 프로젝트"
    description: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    settings: ProjectSettings,
}

struct ProjectSettings {
    /// 에이전트 제안 자동 승인 여부
    auto_approve_proposals: bool,           // default: false
    /// 부서 간 컨텍스트 공유 활성화
    cross_department_sharing: bool,         // default: true
    /// 프로젝트 레벨 알림 설정
    notification_level: NotificationLevel,  // default: Important
}
```

### 1-2. Department (부서/팀)

프로젝트 하위의 작업 단위. 워킹디렉터리와 1:1 매핑된다.

```rust
struct Department {
    id: String,              // UUID v7
    project_id: String,      // FK → Project
    name: String,            // "백엔드", "프론트엔드", "ML", "재무"
    description: Option<String>,
    category: DepartmentCategory,
    workdir: PathBuf,        // 실제 작업 디렉터리 경로
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    settings: DepartmentSettings,
}

enum DepartmentCategory {
    // 개발
    Backend,
    Frontend,
    Mobile,       // Android, iOS 통합 또는 분리 가능
    ML,
    DevOps,
    QA,
    // 비개발
    Finance,
    Business,
    Design,
    Marketing,
    Legal,
    HR,
    // 사용자 정의
    Custom(String),
}

struct DepartmentSettings {
    /// 이 부서의 주요 언어/프레임워크 (프로젝트 분석 시 자동 감지 가능)
    tech_stack: Vec<String>,          // ["Rust", "Axum", "PostgreSQL"]
    /// 부서별 RAG 인덱싱 활성화
    rag_enabled: bool,                // default: true
    /// 에이전트 최대 수
    max_agents: u32,                  // default: 5
    /// 부서별 실행 타임아웃 (초)
    execution_timeout_sec: u64,       // default: 600
}
```

### 1-3. Agent (에이전트)

부서에 배치된 AI 에이전트 인스턴스.

```rust
struct Agent {
    id: String,              // UUID v7
    department_id: String,   // FK → Department
    project_id: String,      // FK → Project (비정규화, 조회 편의)
    name: String,            // "Claude Backend Dev", "Gemini Reviewer"
    agent_type: AgentType,   // Claude, Codex, Gemini
    role: AgentRole,         // 부서 내 역할
    model_override: Option<String>,  // "claude-opus-4-20250514"
    is_active: bool,
    created_at: DateTime<Utc>,
    settings: AgentSettings,
}

enum AgentType {
    Claude,
    Codex,
    Gemini,
}

struct AgentRole {
    name: String,            // "developer", "reviewer", "analyst", "planner"
    description: String,     // 자유 서술
    capabilities: Vec<String>,  // ["code-write", "code-review", "test-run"]
}

struct AgentSettings {
    /// CLI 추가 인자
    extra_cli_args: Option<String>,
    /// 에이전트별 시스템 프롬프트 커스텀
    custom_system_prompt: Option<String>,
    /// 자동 실행 허용 여부
    auto_execute: bool,      // default: true
    /// 최대 동시 태스크 수
    max_concurrent_tasks: u32,  // default: 1
}
```

---

## 2. 관계 다이어그램

```
User (사용자)
 │
 ├─ Project A
 │   ├─ Department A-1 (backend)    → workdir: /path/a
 │   │   ├─ Agent A-1-1 (claude)
 │   │   └─ Agent A-1-2 (codex)
 │   ├─ Department A-2 (frontend)   → workdir: /path/b
 │   │   └─ Agent A-2-1 (gemini)
 │   └─ Department A-3 (finance)    → workdir: /path/c
 │       └─ Agent A-3-1 (claude)
 │
 └─ Project B
     ├─ Department B-1 (fullstack)  → workdir: /path/d
     │   └─ Agent B-1-1 (claude)
     └─ Department B-2 (design)     → workdir: /path/e
         └─ Agent B-2-1 (gemini)
```

**관계 요약:**
- User : Project = 1 : N
- Project : Department = 1 : N
- Department : Agent = 1 : N
- Department : WorkDir = 1 : 1

---

## 3. 보조 엔티티

### 3-1. Proposal (제안)

에이전트가 자율적으로 생성하는 작업 제안.

```rust
struct Proposal {
    id: String,
    project_id: String,
    source_department_id: String,     // 제안을 생성한 부서
    source_agent_id: String,          // 제안을 생성한 에이전트
    target_department_ids: Vec<String>, // 영향받는 부서들
    title: String,
    description: String,              // 제안 상세 설명
    reason: String,                   // 왜 이걸 해야 하는지
    estimated_impact: Impact,
    status: ProposalStatus,
    created_at: DateTime<Utc>,
    reviewed_at: Option<DateTime<Utc>>,
}

enum ProposalStatus {
    Pending,        // 사용자 검토 대기
    Approved,       // 승인됨 → 실행 예정
    Rejected,       // 거절됨
    InProgress,     // 실행 중
    Completed,      // 완료
    Failed,         // 실행 실패
}

enum Impact {
    Low,
    Medium,
    High,
    Critical,
}
```

### 3-2. Task (실행 태스크)

승인된 제안 또는 사용자가 직접 생성한 작업 단위.

```rust
struct Task {
    id: String,
    project_id: String,
    department_id: String,
    proposal_id: Option<String>,      // 제안에서 생성된 경우
    assigned_agent_id: String,
    title: String,
    description: String,
    status: TaskStatus,
    result: Option<TaskResult>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
}

enum TaskStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

struct TaskResult {
    summary: String,
    files_changed: Vec<String>,
    stdout_excerpt: Option<String>,
    duration_sec: u64,
}
```

### 3-3. SharedContext (부서 간 공유 컨텍스트)

```rust
struct SharedContext {
    id: String,
    project_id: String,
    source_department_id: String,
    context_type: ContextType,
    title: String,
    content: String,              // 공유할 내용 (API 변경, 스키마 변경 등)
    relevant_files: Vec<String>,
    created_at: DateTime<Utc>,
    consumed_by: Vec<String>,     // 이 컨텍스트를 확인한 부서 ID 목록
}

enum ContextType {
    ApiChange,        // API 스펙 변경
    SchemaChange,     // DB/데이터 스키마 변경
    DependencyUpdate, // 의존성 업데이트
    DesignChange,     // 디자인 변경
    BusinessRule,     // 비즈니스 규칙 변경
    Announcement,     // 일반 공지
    Custom(String),
}
```

---

## 4. 파일 스토리지 구조

기존 file-based 접근을 유지하되, 프로젝트/부서 단위로 구조화한다.

```
~/.agentCompany/
├── config.json                          # 글로벌 설정
├── projects/
│   ├── {project-id}/
│   │   ├── project.json                 # Project 메타데이터
│   │   ├── departments/
│   │   │   ├── {dept-id}/
│   │   │   │   ├── department.json      # Department 메타데이터
│   │   │   │   ├── agents/
│   │   │   │   │   ├── {agent-id}.json  # Agent 설정
│   │   │   │   │   └── ...
│   │   │   │   ├── tasks/
│   │   │   │   │   ├── {task-id}.json
│   │   │   │   │   └── ...
│   │   │   │   ├── episodes/            # 에이전트 실행 기록
│   │   │   │   │   └── ...
│   │   │   │   └── context/             # 부서 로컬 컨텍스트
│   │   │   │       └── ...
│   │   │   └── ...
│   │   ├── proposals/
│   │   │   ├── {proposal-id}.json
│   │   │   └── ...
│   │   ├── shared-contexts/
│   │   │   ├── {context-id}.json
│   │   │   └── ...
│   │   └── knowledge/                   # 프로젝트 레벨 지식
│   │       └── ...
│   └── ...
└── templates/                           # 부서 템플릿 (재사용)
    ├── backend.json
    ├── frontend.json
    └── ...
```

---

## 5. 기존 모델과의 매핑

| 기존 (AS-IS) | 신규 (TO-BE) | 비고 |
|-------------|-------------|------|
| `workdir` (단일) | `Project` + 여러 `Department.workdir` | 1:1 → 1:N |
| `RuntimeUserAgent` | `Agent` | 필드 단순화, 부서 귀속 |
| `org_level` (chief/lead/member) | `AgentRole` (자유 정의) | 고정 계층 → 자유 역할 |
| `WorkTask` | `Task` | Proposal 연동 추가 |
| `directive` | `Proposal` (에이전트 발의) 또는 직접 `Task` | 명령 → 제안 |
| `RuntimeExecutionSettings` | `ProjectSettings` + `DepartmentSettings` + `AgentSettings` | 3레벨 분리 |
| `experience_store` episodes | `Department/{dept}/episodes/` | 부서 스코프 |
| `AGENTS.md` guideline | 프로젝트/부서별 설정으로 대체 | 단일 파일 → 구조화 |

---

## 6. 구현 태스크

### 6-1. Rust 도메인 모델 (mcp-server)

- [ ] `src/domain/entities/project.rs` — Project 엔티티
- [ ] `src/domain/entities/department.rs` — Department 엔티티
- [ ] `src/domain/entities/agent.rs` — Agent 엔티티
- [ ] `src/domain/entities/proposal.rs` — Proposal 엔티티
- [ ] `src/domain/entities/task.rs` — Task 엔티티
- [ ] `src/domain/entities/shared_context.rs` — SharedContext 엔티티
- [ ] `src/domain/entities/mod.rs` — 모듈 등록
- [ ] `src/domain/value_objects/` — DepartmentCategory, AgentType, ProposalStatus 등

### 6-2. Persistence 어댑터

- [ ] `src/adapters/outbound/persistence/project_store.rs` — Project CRUD
- [ ] `src/adapters/outbound/persistence/department_store.rs` — Department CRUD
- [ ] `src/adapters/outbound/persistence/agent_store.rs` — Agent CRUD
- [ ] `src/adapters/outbound/persistence/proposal_store.rs` — Proposal CRUD
- [ ] `src/adapters/outbound/persistence/task_store.rs` — Task CRUD
- [ ] `src/adapters/outbound/persistence/shared_context_store.rs` — SharedContext CRUD
- [ ] 디렉터리 구조 자동 생성 (`~/.agentCompany/projects/{id}/...`)

### 6-3. TypeScript 타입 (web)

- [ ] `src/shared/types/project.ts` — Project 관련 타입
- [ ] `src/shared/types/department.ts` — Department 관련 타입
- [ ] `src/shared/types/agent.ts` — Agent 관련 타입
- [ ] `src/shared/types/proposal.ts` — Proposal 관련 타입
- [ ] `src/shared/types/task.ts` — Task 관련 타입

### 6-4. 완료 기준

- [ ] 모든 엔티티의 생성/조회/수정/삭제가 file-based로 동작
- [ ] Project → Department → Agent 계층 관계가 정상 동작
- [ ] 기존 단일 워크스페이스 데이터 없이도 서버 기동 가능
