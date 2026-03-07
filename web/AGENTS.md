# AGENTS.md — Web Frontend Module

## 1. 목적

React 기반 SPA 웹 프론트엔드. Feature-Based Architecture로 도메인별 기능 모듈을 분리한다.

| 항목 | 값 |
|---|---|
| 프레임워크 | React 19.2 + Vite 7.1 |
| 아키텍처 | Feature-Based Architecture (도메인별 기능 모듈 분리) |
| 진입점 | `src/app/main.tsx` |
| 개발 서버 | `npm run dev` → Vite dev server (`:5173`) |
| 빌드 | `npm run build` → `tsc --noEmit && vite build` |
| 백엔드 연동 | REST API (`http://127.0.0.1:4070`) + WebSocket (`ws://127.0.0.1:4070/ws/runtime`) |

---

## 2. 에이전트 문서 라우팅

> 에이전트가 특정 파일을 수정할 때, 아래 패턴에 매칭되는 가이드 문서를 **먼저** 참조해야 한다.

| 파일 패턴 | 참조 문서 |
|---|---|
| `src/app/**` | `docs/architecture/README.md` |
| `src/features/*/ui/**` | `docs/react/component-guide.md` |
| `src/features/*/store/**` | `docs/zustand/store-guide.md` |
| `src/features/*/api/**` | `docs/tanstack-query/query-guide.md` |
| `src/features/*/model/**` | `docs/typescript/type-guide.md` |
| `src/features/*/schema/**` | `docs/typescript/type-guide.md` |
| `src/features/*/routes/**` | `docs/react/routing-guide.md` |
| `src/shared/**` | `docs/architecture/README.md` |
| `src/shared/ui/hooks/**` | `docs/react/hooks-guide.md` |
| `src/shared/state/**` | `docs/zustand/store-guide.md` |
| `src/shared/lib/**` | `docs/architecture/folder-structure.md` |
| `**/*.test.tsx`, `**/*.test.ts` | `docs/convention/testing-guide.md` |
| `vite.config.ts` | `docs/vite/config-guide.md` |
| `tsconfig*.json` | `docs/vite/config-guide.md` |
| `package.json` | `docs/vite/config-guide.md` |

---

## 3. 프로젝트 전반 원칙

### 3-1. 기술 스택

| 영역 | 기술 | 버전 |
|---|---|---|
| UI 프레임워크 | React | 19.2 |
| 빌드 도구 | Vite | 7.1 |
| 라우팅 | React Router | 7.2 |
| 서버 상태 | TanStack Query | 5.66 |
| 클라이언트 상태 | Zustand | 5.0 |
| 폼 관리 | React Hook Form | 7.58 |
| 스키마 검증 | Zod | 3.24 |
| 드래그 앤 드롭 | @dnd-kit | core 6.2 + sortable 10.0 |
| 관측성 | OpenTelemetry 1.9 + Sentry 9.0 | — |
| 언어 | TypeScript | 5.8 (strict mode) |

### 3-2. 아키텍처

- **Feature-Based Architecture**: 도메인별 기능 모듈(`features/`)로 분리
- **모듈 내부 구조**: `ui/`, `model/`, `api/`, `schema/`, `store/`, `routes/`
- **공유 모듈**: `shared/` — 도메인 비종속 유틸리티, 타입, 컴포넌트

### 3-3. 상태 관리 전략

| 상태 유형 | 도구 | 위치 |
|---|---|---|
| 서버 상태 | TanStack Query | `features/*/api/` |
| 클라이언트 전역 상태 | Zustand | `features/*/store/` |
| 로컬 UI 상태 | `useState` | 컴포넌트 내부 |
| URL 상태 | React Router `searchParams` | `features/*/routes/` |
| WebSocket 상태 | Zustand + WS 연결 | `features/*/store/` |

### 3-4. TypeScript 규칙

- `any` 사용 금지
- `enum` 사용 금지 — `as const` 객체 또는 union type 사용
- 비-null 단언(`!`) 사용 금지
- `interface`는 객체 형태, `type`은 union/intersection에 사용

### 3-5. 컴포넌트 규칙

- 함수 컴포넌트만 사용 (클래스 컴포넌트 금지)
- 파일명은 `kebab-case.tsx`
- 컴포넌트 함수명은 `PascalCase`
- Props는 `interface`로 정의

---

## 4. 의존성 규칙 (CRITICAL)

```
features/{domain} → shared/     허용
features/{A} → features/{B}     금지
shared/ → features/             금지
```

- `features/` 내부 도메인 모듈은 서로 직접 import할 수 없다.
- 도메인 간 통신이 필요하면 `shared/` 계층을 통해야 한다.
- `shared/`는 어떤 `features/` 모듈에도 의존하지 않는다.

---

## 5. 에이전트 판단 규칙

### 새 파일 생성 시 배치 기준

| 파일 유형 | 배치 위치 |
|---|---|
| 도메인 UI 컴포넌트 | `src/features/{feature}/ui/` |
| 도메인 타입 정의 | `src/features/{feature}/model/` |
| 도메인 API 함수 | `src/features/{feature}/api/` |
| 도메인 Zod 스키마 | `src/features/{feature}/schema/` |
| 도메인 Zustand 스토어 | `src/features/{feature}/store/` |
| 도메인 페이지 컴포넌트 | `src/features/{feature}/routes/` |
| 공유 컴포넌트 | `src/shared/ui/components/` |
| 공유 훅 | `src/shared/ui/hooks/` |
| 공유 유틸리티 | `src/shared/utils/` |
| 공유 타입 | `src/shared/types/` |
| 라우트 정의 | `src/app/routes/` |
| 프로바이더 | `src/app/providers/` |

### 새 도메인 모듈 생성 시

1. `src/features/{new-feature}/` 디렉토리 생성
2. 최소 `ui/`, `model/`, `routes/` 하위 디렉토리 구성
3. 필요에 따라 `api/`, `schema/`, `store/` 추가
4. 라우트를 `src/app/routes/`에 등록

---

## 6. 세부 지침 문서 위치

| 문서 | 경로 |
|---|---|
| 아키텍처 개요 | `docs/architecture/README.md` |
| 폴더 구조 가이드 | `docs/architecture/folder-structure.md` |
| 컴포넌트 가이드 | `docs/react/component-guide.md` |
| 훅 가이드 | `docs/react/hooks-guide.md` |
| 상태 관리 가이드 | `docs/react/state-guide.md` |
| 라우팅 가이드 | `docs/react/routing-guide.md` |
| 타입 가이드 | `docs/typescript/type-guide.md` |
| 네이밍 가이드 | `docs/typescript/naming-guide.md` |
| TanStack Query 가이드 | `docs/tanstack-query/query-guide.md` |
| Zustand 스토어 가이드 | `docs/zustand/store-guide.md` |
| 테스팅 가이드 | `docs/convention/testing-guide.md` |
| Vite 설정 가이드 | `docs/vite/config-guide.md` |

---

## 7. 문서 운영 규칙

- 새 패턴이 도입되면 해당 가이드 문서를 **즉시** 갱신한다.
- 문서 간 중복 기술을 피하고, 하나의 SoT를 유지한다.
- 문서 내 코드 예제는 범용 도메인(order, product, user 등)을 사용한다.
- 가이드 문서 추가/변경 시 이 AGENTS.md의 6번 테이블도 함께 갱신한다.
