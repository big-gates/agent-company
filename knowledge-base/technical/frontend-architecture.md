---
domain: technical
audience: [chief, lead, member]
keywords: [frontend,architecture]
last-updated: 2026-03-01
---
# Frontend Architecture

## 목적

이 문서는 Virtual AI Agent Company 프론트엔드의 표준 기술 스택과 채택 이유를 정의한다.
신규 UI 기능 개발과 프론트엔드 리팩터링은 본 문서를 기준으로 수행한다.

## 12.1 Frontend

| 영역 | 선택 | 이유 |
|---|---|---|
| UI 런타임 | React 19.2 | 최신 안정 버전, 컴포넌트/동시성 개선 |
| 빌드 툴 | Vite 7 | 빠른 dev server/HMR, React 생태계 표준화 |
| 라우팅 | React Router 7 | 데이터 로딩/중첩 라우트 패턴 성숙 |
| 서버 상태 | TanStack Query v5 | 캐시/동기화/에러 재시도 표준 패턴 |
| 클라이언트 상태 | Zustand + Immer | UI 상태 관리 단순화 |
| 폼 | React Hook Form + Zod | 성능 좋은 폼 처리 + 타입 검증 |
| DnD | dnd-kit | 접근성/유연성 높은 DnD 라이브러리 |
| 타입 | TypeScript 5.x | 스키마/Action 타입 안전성 확보 |
| 관측 | OpenTelemetry Web + Sentry | 프론트 에러/트레이싱 표준화 |

## 적용 규칙

- 모든 프론트엔드 앱은 `React + Vite + TypeScript`를 기본 조합으로 시작한다.
- 라우팅은 `React Router`의 데이터 라우터 패턴을 기본으로 사용한다.
- 서버 상태는 `TanStack Query`에서 관리하고, 동일 데이터를 로컬/전역 상태로 중복 저장하지 않는다.
- 클라이언트 상태는 `Zustand + Immer`로 관리한다.
- 폼 상태 및 검증은 `React Hook Form + Zod` 조합으로 통일한다.
- 드래그 앤 드롭 구현은 `dnd-kit`을 우선 사용한다.
- 오류/트레이싱 관측은 `OpenTelemetry Web + Sentry`를 함께 연동한다.
- 색상/타이포/shape 값은 `designsystem` 패키지 토큰을 사용하고, 화면 코드 하드코딩을 금지한다.

## 초기 폴더 구조

초기 프로젝트는 아래 구조를 기본 템플릿으로 사용한다.

```text
src/
  app/
    providers/
      query-client.tsx
      router.tsx
      store-provider.tsx
      observability.ts
    routes/
      root.tsx
      dashboard.tsx
      directives.tsx
      agents.tsx
      goals.tsx
    styles/
      globals.css
    main.tsx
  features/
    directive-orchestration/
      api/
      model/
      store/
      ui/
      routes/
      schema/
    agent-management/
      api/
      model/
      store/
      ui/
      routes/
      schema/
    goal-board/
      api/
      model/
      store/
      ui/
      routes/
      schema/
    communication-log/
      api/
      model/
      store/
      ui/
      routes/
      schema/
    runtime-control/
      api/
      model/
      store/
      ui/
    capacity-scaling/
      api/
      model/
      store/
      ui/
      routes/
      schema/
  shared/
    api/
      http-client.ts
      query-keys.ts
    lib/
      zod/
      dnd/
      telemetry/
      sentry/
    ui/
      components/
      hooks/
    state/
      create-store.ts
    types/
    utils/
```

## 구조 적용 규칙

- `app/`은 전역 초기화와 라우트 진입점만 포함하고 도메인 비즈니스 로직은 두지 않는다.
- `features/`는 도메인 단위로 분리하고, 기능 간 직접 import를 금지한다.
- `shared/`는 공용 모듈만 포함하며 특정 feature 의존 코드를 넣지 않는다.
- 서버 통신은 `features/*/api`와 `shared/api`에서만 수행한다.
- `TanStack Query`의 `queryKey`는 `shared/api/query-keys.ts`에서 규칙화한다.
- `Zustand` 스토어는 feature 내부 `store/`를 기본으로 하고, 전역 스토어는 최소화한다.
- `Zod` 스키마는 feature 내부 `schema/` 또는 `shared/lib/zod`에 배치한다.
- 라우트 파일은 `features/*/routes` 또는 `app/routes`에 두고, UI 컴포넌트와 분리한다.
- CEO 지시 입력/라우팅 UI는 `features/directive-orchestration`에서 단일 진입점으로 관리한다.
- Runtime 제어(WebSocket 구독/스냅샷 반영/내부 명령 실행)는 `features/runtime-control`에서 관리한다.
- 역할 탄력 운영 UI/상태 조회는 `features/capacity-scaling`에서 관리한다.
- CEO 화면에서는 에이전트 직접 명령 UI(`POST /api/runtime/command`)를 노출하지 않는다.
- DnD 공통 센서/유틸은 `shared/lib/dnd`에 두고, 도메인 동작은 feature 내부에서 조합한다.
- OpenTelemetry/Sentry 초기화 코드는 `app/providers/observability.ts`에서 단일 진입점으로 관리한다.
- 인메모리 mock/seed 데이터는 개발 편의용으로만 허용하고, 운영 경로 반영 전 제거 계획을 문서화한다.

## 변경 관리

- 메이저 버전 업그레이드는 사전 영향도 검토 후 일괄 적용한다.
- 스택 변경 또는 예외 도입 시 `knowledge-base/technical/architecture.md`와 본 문서를 함께 갱신한다.
- 변경 후 검증은 `knowledge-base/technical/testing.md` 기준을 따른다.
