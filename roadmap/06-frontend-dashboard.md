# Phase 5: Frontend Dashboard 재설계

## 목표

멀티 프로젝트, 부서별 에이전트, 제안 시스템을 시각적으로 관리하는 대시보드를 구축한다.
기존 단일 런타임 대시보드를 **프로젝트 중심 멀티뷰**로 전면 재설계한다.

---

## 1. 페이지 구조

```
/                              → 프로젝트 목록 (홈)
/projects/:id                  → 프로젝트 대시보드 (메인)
/projects/:id/departments/:did → 부서 상세
/projects/:id/proposals        → 제안 관리
/projects/:id/settings         → 프로젝트 설정
/projects/new                  → 프로젝트 생성
```

---

## 2. 페이지별 상세

### 2-1. 프로젝트 목록 (`/`)

```
┌─────────────────────────────────────────────────────┐
│  agentCompany                          [+ 새 프로젝트] │
├─────────────────────────────────────────────────────┤
│                                                     │
│  ┌─────────────────────────┐  ┌──────────────────┐  │
│  │ 🏢 내 스타트업            │  │ 🏢 사이드 프로젝트  │  │
│  │                         │  │                  │  │
│  │ 부서 5개 · 에이전트 8개    │  │ 부서 2개 · 에이전트 3│  │
│  │ 🔔 제안 3개 대기 중        │  │ ✅ 제안 없음        │  │
│  │ ⚡ 태스크 2개 실행 중       │  │ 💤 유휴 상태       │  │
│  │                         │  │                  │  │
│  │ 최근: 10분 전             │  │ 최근: 2시간 전      │  │
│  └─────────────────────────┘  └──────────────────┘  │
│                                                     │
└─────────────────────────────────────────────────────┘
```

### 2-2. 프로젝트 대시보드 (`/projects/:id`)

메인 화면. 한눈에 프로젝트 전체 상태를 파악할 수 있다.

```
┌──────────────────────────────────────────────────────────────────┐
│  ← 내 스타트업                    [제안 🔔3] [설정 ⚙️]            │
├──────────────────────────────────────────────────────────────────┤
│                                                                  │
│  ┌─── 부서 개요 ──────────────────────────────────────────────┐  │
│  │                                                            │  │
│  │  ┌────────────┐ ┌────────────┐ ┌────────────┐            │  │
│  │  │ 🔧 백엔드   │ │ 🎨 프론트엔드│ │ 🤖 ML      │            │  │
│  │  │            │ │            │ │            │            │  │
│  │  │ Claude ●   │ │ Gemini ●   │ │ Claude ●   │            │  │
│  │  │ Codex ○    │ │ Claude ●   │ │            │            │  │
│  │  │            │ │            │ │            │            │  │
│  │  │ Task: API  │ │ 💤 idle    │ │ Task: 훈련  │            │  │
│  │  │ [▓▓▓▓░] 72%│ │            │ │ [▓▓░░░] 40%│            │  │
│  │  └────────────┘ └────────────┘ └────────────┘            │  │
│  │                                                            │  │
│  │  ┌────────────┐ ┌────────────┐ ┌────────────┐            │  │
│  │  │ 📱 Android │ │ 💰 재무     │ │ 📊 사업     │            │  │
│  │  │            │ │            │ │            │            │  │
│  │  │ Gemini ○   │ │ Claude ○   │ │ Gemini ○   │            │  │
│  │  │            │ │            │ │            │            │  │
│  │  │ 💤 idle    │ │ 💤 idle    │ │ 💤 idle    │            │  │
│  │  └────────────┘ └────────────┘ └────────────┘            │  │
│  └────────────────────────────────────────────────────────────┘  │
│                                                                  │
│  ┌─── 최근 제안 ──────────────────────────────────────────────┐  │
│  │                                                            │  │
│  │  🔴 [High] User API v2 스키마 변경 제안    백엔드→프론트,ML   │  │
│  │  🟡 [Med]  접근성 개선 (ARIA 라벨)         프론트엔드        │  │
│  │  🟢 [Low]  플레이키 테스트 수정             QA              │  │
│  │                                                            │  │
│  │                          [전체 보기] [일괄 승인] [일괄 거절]  │  │
│  └────────────────────────────────────────────────────────────┘  │
│                                                                  │
│  ┌─── 최근 활동 ──────────────────────────────────────────────┐  │
│  │  10:32  백엔드 Claude  ✅ 로그인 API 버그 수정 완료         │  │
│  │  10:28  ML Claude     ⚡ 모델 재훈련 시작                   │  │
│  │  10:15  백엔드 Codex   ✅ DB 마이그레이션 완료               │  │
│  │  10:10  프론트 Gemini  📝 API 변경사항 컨텍스트 수신         │  │
│  │  09:55  백엔드 Claude  📋 User API v2 스키마 변경 제안       │  │
│  └────────────────────────────────────────────────────────────┘  │
│                                                                  │
│  ┌─── 부서 간 관계도 ─────────────────────────────────────────┐  │
│  │          Frontend ←── ApiChange ── Backend                 │  │
│  │              ↑                        │                    │  │
│  │         DesignChange            SchemaChange               │  │
│  │              │                        ↓                    │  │
│  │           Design                     ML                    │  │
│  └────────────────────────────────────────────────────────────┘  │
└──────────────────────────────────────────────────────────────────┘
```

**● = 작업 중 (working), ○ = 유휴 (idle)**

### 2-3. 부서 상세 (`/projects/:id/departments/:did`)

특정 부서의 에이전트와 태스크를 관리한다.

```
┌──────────────────────────────────────────────────────────────────┐
│  ← 내 스타트업 / 🔧 백엔드          [+ 에이전트 추가] [설정 ⚙️]   │
├──────────────────────────────────────────────────────────────────┤
│                                                                  │
│  📂 Workdir: /Users/foo/backend    [Rust, Axum]  📊 142 files   │
│                                                                  │
│  ┌─── 에이전트 ─────────────────────────────────────────────┐    │
│  │                                                          │    │
│  │  ┌──────────────────────────┐ ┌────────────────────────┐│    │
│  │  │ 🤖 Claude Developer      │ │ 🤖 Codex Reviewer     ││    │
│  │  │ claude-sonnet-4          │ │ codex                  ││    │
│  │  │ Role: developer          │ │ Role: reviewer         ││    │
│  │  │ Status: ● working        │ │ Status: ○ idle         ││    │
│  │  │                          │ │                        ││    │
│  │  │ Current: API 버그 수정    │ │                        ││    │
│  │  │ [▓▓▓▓░░] 72%            │ │ Tasks today: 2         ││    │
│  │  │ Tasks today: 4           │ │                        ││    │
│  │  └──────────────────────────┘ └────────────────────────┘│    │
│  └──────────────────────────────────────────────────────────┘    │
│                                                                  │
│  ┌─── 태스크 ──────────────────────────────────────────────┐     │
│  │ [+ 직접 태스크 생성]                                     │     │
│  │                                                          │     │
│  │  ⚡ API 버그 수정         Claude Developer  [▓▓▓▓░] 72%  │     │
│  │  ✅ DB 마이그레이션       Codex Reviewer    완료 10:15   │     │
│  │  ✅ 인증 미들웨어 추가     Claude Developer  완료 09:30   │     │
│  │  📋 [대기] 캐시 레이어 추가  미배정                       │     │
│  └──────────────────────────────────────────────────────────┘     │
│                                                                  │
│  ┌─── 수신 컨텍스트 ──────────────────────────────────────┐      │
│  │  📨 [미확인] Design팀: 디자인 토큰 v2 업데이트           │      │
│  │  ✅ [확인] Frontend팀: 컴포넌트 API 변경 반영 완료        │      │
│  └──────────────────────────────────────────────────────────┘     │
│                                                                  │
│  ┌─── 실시간 로그 ─────────────────────────────────────────┐     │
│  │  [Claude Developer] > cargo test --lib                   │     │
│  │  running 42 tests                                        │     │
│  │  test auth::test_login ... ok                            │     │
│  │  test auth::test_refresh_token ... ok                    │     │
│  │  ...                                                     │     │
│  └──────────────────────────────────────────────────────────┘     │
└──────────────────────────────────────────────────────────────────┘
```

### 2-4. 제안 관리 (`/projects/:id/proposals`)

```
┌──────────────────────────────────────────────────────────────────┐
│  ← 내 스타트업 / 📋 제안 관리           [필터 ▾] [일괄 승인]      │
├──────────────────────────────────────────────────────────────────┤
│                                                                  │
│  ┌─── 대기 중 (3) ────────────────────────────────────────────┐  │
│  │                                                            │  │
│  │  ┌──────────────────────────────────────────────────────┐  │  │
│  │  │ 🔴 [High] User API v2 스키마 변경 제안                │  │  │
│  │  │                                                      │  │  │
│  │  │ 제안자: 백엔드 / Claude Developer                     │  │  │
│  │  │ 대상: 프론트엔드, ML                                  │  │  │
│  │  │                                                      │  │  │
│  │  │ 사유: 사용자 프로필에 preferences 필드를 추가하면       │  │  │
│  │  │ ML 모델의 개인화 정확도를 15% 향상시킬 수 있습니다      │  │  │
│  │  │                                                      │  │  │
│  │  │ 영향받는 부서:                                        │  │  │
│  │  │   프론트엔드 → User 컴포넌트 API 호출 업데이트 필요    │  │  │
│  │  │   ML → 학습 데이터 파이프라인 수정 필요                │  │  │
│  │  │                                                      │  │  │
│  │  │   [코멘트 입력...]                                    │  │  │
│  │  │                          [✅ 승인]  [❌ 거절]          │  │  │
│  │  └──────────────────────────────────────────────────────┘  │  │
│  │                                                            │  │
│  │  ┌──────────────────────────────────────────────────────┐  │  │
│  │  │ 🟡 [Medium] 접근성 개선 ...                          │  │  │
│  │  └──────────────────────────────────────────────────────┘  │  │
│  └────────────────────────────────────────────────────────────┘  │
│                                                                  │
│  ┌─── 최근 처리 ───────────────────────────────────────────────┐ │
│  │  ✅ [승인] 로깅 미들웨어 추가    → 태스크 실행 완료          │ │
│  │  ❌ [거절] 불필요한 리팩터링                                │ │
│  │  ✅ [승인] 테스트 커버리지 개선    → 태스크 실행 중           │ │
│  └─────────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────┘
```

---

## 3. 컴포넌트 구조

```
src/
├── app/
│   ├── App.tsx
│   └── routes.tsx              # 라우트 정의
├── features/
│   ├── projects/
│   │   ├── ProjectListPage.tsx       # 프로젝트 목록
│   │   ├── ProjectCreatePage.tsx     # 프로젝트 생성
│   │   ├── ProjectDashboard.tsx      # 프로젝트 대시보드
│   │   ├── ProjectSettings.tsx       # 프로젝트 설정
│   │   ├── components/
│   │   │   ├── ProjectCard.tsx
│   │   │   ├── DepartmentOverview.tsx    # 부서 카드 그리드
│   │   │   ├── ActivityFeed.tsx          # 최근 활동 피드
│   │   │   └── DependencyGraph.tsx       # 부서 간 관계도
│   │   ├── api/
│   │   │   └── project-api.ts
│   │   └── types/
│   │       └── project-types.ts
│   │
│   ├── departments/
│   │   ├── DepartmentDetailPage.tsx  # 부서 상세
│   │   ├── DepartmentCreateModal.tsx # 부서 생성 모달
│   │   ├── components/
│   │   │   ├── AgentCard.tsx             # 에이전트 카드
│   │   │   ├── TaskList.tsx              # 태스크 목록
│   │   │   ├── TaskCreateModal.tsx       # 태스크 생성 모달
│   │   │   ├── SharedContextInbox.tsx    # 수신 컨텍스트
│   │   │   └── AgentLogStream.tsx        # 실시간 로그
│   │   ├── api/
│   │   │   └── department-api.ts
│   │   └── types/
│   │       └── department-types.ts
│   │
│   ├── proposals/
│   │   ├── ProposalListPage.tsx      # 제안 목록
│   │   ├── components/
│   │   │   ├── ProposalCard.tsx           # 제안 카드 (승인/거절 버튼)
│   │   │   ├── ProposalBadge.tsx          # 알림 배지
│   │   │   └── ProposalHistory.tsx        # 처리 이력
│   │   ├── api/
│   │   │   └── proposal-api.ts
│   │   └── types/
│   │       └── proposal-types.ts
│   │
│   └── agents/
│       ├── AgentCreateModal.tsx       # 에이전트 생성 모달
│       ├── AgentSettingsModal.tsx      # 에이전트 설정
│       ├── api/
│       │   └── agent-api.ts
│       └── types/
│           └── agent-types.ts
│
└── shared/
    ├── components/
    │   ├── Layout.tsx                 # 공통 레이아웃
    │   ├── Sidebar.tsx                # 사이드바 (프로젝트/부서 네비)
    │   ├── StatusBadge.tsx
    │   ├── ProgressBar.tsx
    │   └── ImpactBadge.tsx
    ├── hooks/
    │   ├── useWebSocket.ts            # 프로젝트별 WebSocket
    │   └── useProposalNotification.ts # 제안 알림 훅
    └── stores/
        ├── project-store.ts           # 현재 선택된 프로젝트
        └── notification-store.ts      # 알림 상태
```

---

## 4. 상태 관리

### 4-1. Zustand 스토어

```typescript
// project-store.ts
interface ProjectStore {
  projects: Project[];
  currentProjectId: string | null;
  fetchProjects: () => Promise<void>;
  setCurrentProject: (id: string) => void;
}

// notification-store.ts
interface NotificationStore {
  pendingProposals: Map<string, number>; // projectId → count
  addProposal: (projectId: string) => void;
  clearProposals: (projectId: string) => void;
}
```

### 4-2. TanStack Query 키 구조

```typescript
const queryKeys = {
  projects: ['projects'],
  project: (id: string) => ['projects', id],
  departments: (projectId: string) => ['projects', projectId, 'departments'],
  department: (projectId: string, deptId: string) =>
    ['projects', projectId, 'departments', deptId],
  agents: (projectId: string, deptId: string) =>
    ['projects', projectId, 'departments', deptId, 'agents'],
  proposals: (projectId: string) => ['projects', projectId, 'proposals'],
  tasks: (projectId: string, deptId: string) =>
    ['projects', projectId, 'departments', deptId, 'tasks'],
  dashboard: (projectId: string) => ['projects', projectId, 'dashboard'],
};
```

---

## 5. WebSocket 연동

```typescript
// useWebSocket.ts
function useProjectWebSocket(projectId: string) {
  useEffect(() => {
    const ws = new WebSocket(`ws://127.0.0.1:4070/ws/projects/${projectId}`);

    ws.onmessage = (event) => {
      const data: WsEvent = JSON.parse(event.data);

      switch (data.type) {
        case 'agent:status_changed':
          // 에이전트 상태 업데이트
          queryClient.invalidateQueries(queryKeys.department(...));
          break;
        case 'task:progress':
          // 태스크 진행률 업데이트
          updateTaskProgress(data.task_id, data.percent);
          break;
        case 'proposal:created':
          // 제안 알림
          notificationStore.addProposal(projectId);
          toast.info(`새 제안: ${data.proposal.title}`);
          break;
        case 'context:shared':
          // 컨텍스트 공유 알림
          toast.info(`${data.context.source} → 컨텍스트 공유`);
          break;
      }
    };

    return () => ws.close();
  }, [projectId]);
}
```

---

## 6. 구현 태스크

### 6-1. 페이지

- [ ] `ProjectListPage` — 프로젝트 목록 + 생성
- [ ] `ProjectDashboard` — 메인 대시보드
- [ ] `DepartmentDetailPage` — 부서 상세 (에이전트, 태스크, 로그)
- [ ] `ProposalListPage` — 제안 관리 (승인/거절)
- [ ] `ProjectSettings` — 프로젝트 설정 (자동 승인, 크로스 공유)

### 6-2. 컴포넌트

- [ ] `ProjectCard` — 프로젝트 요약 카드
- [ ] `DepartmentOverview` — 부서 그리드 (에이전트 상태 포함)
- [ ] `AgentCard` — 에이전트 상태 + 현재 태스크
- [ ] `ProposalCard` — 제안 상세 + 승인/거절 버튼
- [ ] `TaskList` — 태스크 목록 (진행률 바)
- [ ] `ActivityFeed` — 최근 활동 타임라인
- [ ] `DependencyGraph` — 부서 간 관계도 시각화
- [ ] `SharedContextInbox` — 수신 컨텍스트 목록
- [ ] `AgentLogStream` — 실시간 에이전트 로그

### 6-3. 인프라

- [ ] 라우트 구조 재설계
- [ ] `useProjectWebSocket` 훅
- [ ] TanStack Query 키 구조 + API 함수
- [ ] Zustand 스토어 재설계

### 6-4. 완료 기준

- [ ] 멀티 프로젝트 목록이 표시됨
- [ ] 프로젝트 대시보드에서 모든 부서 상태를 한눈에 파악 가능
- [ ] 부서 상세에서 에이전트 관리, 태스크 생성/모니터링 가능
- [ ] 제안 알림 + 승인/거절 워크플로우 동작
- [ ] WebSocket으로 실시간 업데이트
