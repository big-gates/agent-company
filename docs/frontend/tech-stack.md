# 프론트엔드 기술 스택

## 핵심 기술

| 기술 | 버전 | 역할 |
|---|---|---|
| React | 18 | UI 프레임워크 |
| Vite | - | 빌드 도구 + 개발 서버 (:5173) |
| TypeScript | - | 타입 안전성 |
| TanStack Query | - | 서버 상태 관리 (React Query) |
| WebSocket | Native | 실시간 이벤트 수신 |

## 프로젝트 구조

```
web/
├── src/
│   ├── app.tsx                    # 앱 엔트리포인트
│   ├── pages/
│   │   └── dashboard.tsx          # CEO 대시보드 메인 페이지
│   ├── lib/
│   │   ├── runtime-api.ts         # REST API 클라이언트 함수
│   │   └── runtime-types.ts       # TypeScript 타입 정의
│   └── components/
│       └── ...                    # UI 컴포넌트
├── dist/                          # 프로덕션 빌드 산출물
├── package.json
├── vite.config.ts
└── tsconfig.json
```

## API 통신

### REST API

`runtime-api.ts`에서 `fetch()` 기반으로 MCP Server와 통신합니다.

주요 함수:
- `initWorkspace(workdir)` — 워크스페이스 초기화
- `submitDirective(workdir, instruction, ...)` — Directive 제출
- `getRuntimeStatus(workdir)` — 런타임 상태 조회
- `getCycleReport(workdir, workId)` — 사이클 보고서 조회
- `getExperienceStats(workdir)` — 경험 통계 조회

### WebSocket

`ws://127.0.0.1:4070/ws/runtime`에 연결하여 실시간 이벤트를 수신합니다.

주요 이벤트:
- `runtime:snapshot` — 전체 상태 갱신
- `runtime:agent_stream` — 에이전트 출력 (stdout/stderr)
- `runtime:log` — 진행률 (`PROGRESS:{pct}:{desc}`)

## TanStack Query 패턴

```typescript
// 서버 상태 캐싱 및 자동 갱신
const { data } = useQuery({
  queryKey: ['runtime-status', workdir],
  queryFn: () => getRuntimeStatus(workdir),
  refetchInterval: 3000,
});
```

## 빌드 및 실행

```bash
# 개발 모드
cd web && npm install && npm run dev  # :5173

# 프로덕션 빌드
cd web && npm run build  # dist/ 생성

# 프로덕션 서빙 (MCP Server가 dist/ 정적 파일 서빙)
cd mcp-server && cargo run --release
```
