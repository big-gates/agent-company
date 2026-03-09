# 아키텍처 개요

## 1. 기술 스택

| 영역 | 기술 | 역할 |
|---|---|---|
| UI 프레임워크 | React 19.2 | 컴포넌트 기반 UI 렌더링 |
| 빌드 도구 | Vite 7.1 | 번들링, HMR, 개발 서버 |
| 라우팅 | React Router 7.2 | SPA 클라이언트 라우팅 |
| 서버 상태 | TanStack Query 5.66 | API 캐싱, 동기화, 재시도 |
| 클라이언트 상태 | Zustand 5.0 | 전역 클라이언트 상태 관리 |
| 폼 관리 | React Hook Form 7.58 | 폼 상태, 유효성 검증 |
| 스키마 검증 | Zod 3.24 | 런타임 타입 검증 |
| 드래그 앤 드롭 | @dnd-kit (core 6.2 + sortable 10.0) | 요소 정렬, 드래그 UI |
| 관측성 | OpenTelemetry 1.9 + Sentry 9.0 | 분산 트레이싱, 에러 모니터링 |
| 언어 | TypeScript 5.8 strict | 정적 타입 검사 |

---

## 2. 레이어 구조

| 레이어 | 위치 | 역할 | 포함 요소 |
|---|---|---|---|
| App | `src/app/` | 앱 초기 설정, 진입점, cross-feature 조립 | `main.tsx`, `routes/`, `composition/`, `providers/`, `styles/` |
| Features | `src/features/` | 도메인별 기능 모듈 | 각 도메인의 `ui/`, `model/`, `api/`, `schema/`, `store/`, `routes/` |
| Shared | `src/shared/` | 공용 유틸리티 + cross-feature 앱 셸 인프라 | `api/`, `ui/`, `types/`, `utils/`, `state/`, `lib/` |

### 의존 방향

| 방향 | 허용 여부 |
|---|---|
| `app/` → `features/` → `shared/` | 허용 |
| `app/` → `shared/` | 허용 |
| `features/{A}` → `features/{B}` | 금지 |
| `shared/` → `features/` | 금지 |
| `features/` → `app/` | 금지 |

---

## 3. Feature 모듈 구조

각 기능 모듈(`features/{feature-name}/`)은 아래 내부 구조를 따른다.

```
features/{feature-name}/
├── ui/          # UI 컴포넌트 (presentational + container)
├── model/       # 타입 정의 (interface, type)
├── api/         # API 호출 함수 (TanStack Query용)
├── schema/      # Zod 스키마 (폼 검증, API 응답 검증)
├── store/       # Zustand 스토어 (클라이언트 전역 상태)
└── routes/      # 페이지 컴포넌트 (라우트 진입점)
```

---

## 4. 의존성 규칙

### 금지 규칙

| 규칙 | 설명 |
|---|---|
| `features/{A}` → `features/{B}` | 도메인 모듈 간 직접 의존 금지 |
| `shared/` → `features/` | 공유 계층이 도메인에 의존 금지 |
| `features/` → `app/` | 기능 모듈이 앱 계층에 의존 금지 |

### 도메인 간 통신 패턴

도메인 모듈 간 데이터 공유가 필요한 경우:

1. **공유 타입**: `shared/types/`에 공통 인터페이스 정의
2. **공유 API 키**: `shared/api/query-keys.ts`에 공통 쿼리 키 정의
3. **이벤트 기반**: Zustand 스토어의 `subscribe()`를 활용한 반응형 동기화

---

## 5. 앱 계층 (`app/`)

### 5-1. 진입점

`main.tsx`가 React 앱의 진입점이다. 프로바이더를 조립하고 `RouterProvider`를 렌더링한다.

### 5-2. 프로바이더 (`providers/`)

| 파일 | 역할 |
|---|---|
| `query-client.tsx` | TanStack Query의 `QueryClient` 인스턴스 생성 및 `QueryClientProvider` 제공 |
| `router.tsx` | React Router의 `createBrowserRouter` 기반 라우터 정의 |
| `store-provider.tsx` | Zustand 스토어 초기화 (필요 시 Provider 래핑) |
| `observability.ts` | OpenTelemetry + Sentry 초기화 |

### 5-3. 라우트 (`routes/`)

`src/app/routes/` 아래에 라우트 진입점 파일을 배치한다. 각 라우트 파일은 `features/{feature-name}/routes/` 페이지 컴포넌트를 import하여 렌더링한다.

cross-feature 조합이 필요한 대시보드처럼 특정 feature로 귀속하기 어려운 화면은 `src/app/composition/` 아래에서 조립하고, `src/app/routes/*.tsx`는 해당 화면을 re-export하거나 얇게 매핑만 한다.

`src/app/composition/{screen-name}/` 내부에서는 화면 진입 컴포넌트를 얇게 유지하고, 순수 계산은 `*-helpers.ts`, 상태 조립은 `use-*.ts`, 큰 렌더 블록은 `*-sections.tsx` 또는 `*-panel.tsx`로 분리한다. 이 범위에서는 로컬 배럴 파일로 stable import 경로를 유지할 수 있다.

라우트가 직접 소비하는 화면 공개 API는 가능하면 `src/app/composition/{screen-name}/index.ts`에 모은다. 데이터 선로더는 `*-loader.ts`, 여러 컴포넌트와 훅 사이에서 공유되는 명시적 계약은 `*-model.ts`에 둬서 UI 컴포넌트가 훅 `ReturnType`에 직접 결합되지 않게 유지한다.

### 5-4. 스타일 (`styles/`)

| 파일 | 역할 |
|---|---|
| `material3.css` | Material Design 3 디자인 시스템 토큰 (CSS Custom Properties) |

---

## 6. 공유 계층 (`shared/`)

| 경로 | 역할 |
|---|---|
| `api/http-client.ts` | 공통 HTTP 클라이언트 유틸리티 |
| `api/runtime-client.ts` | 런타임 API base URL, JSON/text 요청, WebSocket URL 해석 |
| `api/runtime-workspace-api.ts` | 워킹 디렉터리/설정 파일처럼 여러 feature가 공유하는 워크스페이스 설정 API |
| `api/query-keys.ts` | TanStack Query 키 팩토리 |
| `ui/components/` | 공통 UI 컴포넌트 (PageShell 등) |
| `ui/hooks/` | 공용 커스텀 훅 |
| `types/` | 공용 타입 선언 (환경변수 등) |
| `utils/` | 유틸리티 함수 |
| `state/` | Zustand 스토어 팩토리 + 여러 feature가 함께 쓰는 앱 셸/워크스페이스 스토어 |
| `lib/` | 서드파티 라이브러리 래퍼 (telemetry, sentry, zod error-map 등) |

---

## 7. 백엔드 통신

### 7-1. REST API

- **HTTP 클라이언트**: `shared/api/http-client.ts`
- **API 함수**: `features/{feature-name}/api/{feature-name}-api.ts`

### 7-2. WebSocket

- **상태 관리**: Zustand 스토어에서 WS 연결 및 메시지 상태 관리
- **이벤트 처리**: 스토어의 `onmessage` 핸들러에서 메시지 타입별 분기

### 7-3. 경로 별칭

```typescript
// vite.config.ts
resolve: {
  alias: {
    '@/': path.resolve(__dirname, 'src/'),
  },
}
```

- `@/features/{feature-name}/api/{feature-name}-api` → `src/features/{feature-name}/api/{feature-name}-api.ts`
- `@/shared/api/http-client` → `src/shared/api/http-client.ts`
