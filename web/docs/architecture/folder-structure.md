# 폴더 구조 가이드

## 1. 전체 구조

```
src/
├── app/                              # 앱 계층: 진입점, 라우트, 프로바이더
│   ├── main.tsx                      # React 앱 진입점
│   ├── composition/                  # cross-feature 페이지/화면 조립
│   │   └── {screen-name}/            # 조립 화면과 로컬 보조 컴포넌트/훅
│   ├── providers/                    # 전역 프로바이더 설정
│   │   ├── query-client.tsx          # TanStack Query 클라이언트
│   │   ├── router.tsx                # React Router 라우터
│   │   ├── store-provider.tsx        # Zustand 스토어 프로바이더
│   │   └── observability.ts          # OpenTelemetry + Sentry 초기화
│   ├── routes/                       # 라우트 정의 (layout + page 매핑)
│   │   ├── root.tsx                  # 루트 레이아웃
│   │   └── {feature-name}.tsx        # 각 기능별 라우트 파일
│   └── styles/                       # 전역 스타일
│       └── material3.css             # Material 3 디자인 토큰
├── features/                         # 기능 모듈 (도메인별 분리)
│   ├── {feature-a}/                  # 기능 모듈 A
│   ├── {feature-b}/                  # 기능 모듈 B
│   └── ...
└── shared/                           # 공유 유틸리티 (도메인 비종속)
    ├── api/                          # HTTP 클라이언트, 쿼리 키, cross-feature 런타임 인프라 API
    ├── ui/                           # 공용 컴포넌트, 훅
    ├── types/                        # 공용 타입 선언
    ├── utils/                        # 유틸리티 함수
    ├── state/                        # 스토어 팩토리 + cross-feature 전역 스토어
    └── lib/                          # 서드파티 라이브러리 래퍼
```

---

## 2. Feature 모듈 내부 구조

모든 기능 모듈은 아래 표준 구조를 따른다. 필요 없는 디렉토리는 생략할 수 있다.

```
features/{feature-name}/
├── ui/           # UI 컴포넌트
├── model/        # 타입 정의 (interface, type, const)
├── api/          # API 호출 함수
├── schema/       # Zod 스키마 (폼 검증, 응답 파싱)
├── store/        # Zustand 스토어
└── routes/       # 페이지 컴포넌트 (라우트 진입점)
```

### 각 디렉토리 역할

| 디렉토리 | 역할 | 파일 예시 |
|---|---|---|
| `ui/` | 화면에 렌더링되는 컴포넌트. Container + Presentational 모두 포함 | `order-list-panel.tsx`, `product-card.tsx` |
| `model/` | 도메인 타입 정의. API 응답 타입, 도메인 모델, 상수 | `order-types.ts`, `order-status.ts` |
| `api/` | REST API 호출 함수. TanStack Query의 `queryFn`/`mutationFn`으로 사용 | `order-api.ts`, `product-api.ts` |
| `schema/` | Zod 기반 런타임 검증 스키마. React Hook Form과 연동 | `order-schema.ts`, `product-form-schema.ts` |
| `store/` | Zustand 스토어. 클라이언트 전역 상태 관리 | `order-filter-store.ts`, `product-editor-store.ts` |
| `routes/` | 라우트 진입점 페이지 컴포넌트. `app/routes/`에서 참조 | `order-list-page.tsx`, `product-detail-page.tsx` |

### 모듈 구조 예시

```
features/{feature-name}/
├── ui/
│   ├── {feature-name}-panel.tsx
│   ├── {feature-name}-card.tsx
│   └── {feature-name}-form.tsx
├── model/
│   └── {feature-name}-types.ts
├── api/
│   └── {feature-name}-api.ts
├── schema/
│   └── {feature-name}-schema.ts
├── store/
│   └── {feature-name}-store.ts
└── routes/
    └── {feature-name}-page.tsx
```

---

## 3. 파일 네이밍 규칙

### 디렉토리

- **모든 디렉토리**: `kebab-case`
- 예: `order-management/`, `product-catalog/`, `user-profile/`

### 파일

| 유형 | 네이밍 | 예시 |
|---|---|---|
| 컴포넌트 | `kebab-case.tsx` | `order-list-panel.tsx`, `product-card.tsx` |
| 페이지 | `kebab-case-page.tsx` | `order-list-page.tsx`, `product-detail-page.tsx` |
| 타입 정의 | `kebab-case.ts` | `order-types.ts`, `product.ts` |
| API 함수 | `kebab-case-api.ts` | `order-api.ts`, `product-api.ts` |
| Zod 스키마 | `kebab-case-schema.ts` | `order-schema.ts`, `product-form-schema.ts` |
| Zustand 스토어 | `kebab-case-store.ts` | `order-filter-store.ts`, `product-editor-store.ts` |
| 훅 | `use-kebab-case.ts` | `use-page-title.ts`, `use-debounce.ts` |
| 유틸리티 | `kebab-case.ts` | `cn.ts`, `http-client.ts`, `query-keys.ts` |
| 테스트 | `원본파일명.test.ts(x)` | `order-api.test.ts`, `product-card.test.tsx` |
| 스타일 | `kebab-case.css` | `material3.css` |
| 타입 선언 | `kebab-case.d.ts` | `env.d.ts` |

---

## 4. 경로 별칭

`@/`는 `src/` 디렉토리를 가리킨다.

```typescript
// 올바른 import
import { httpClient } from '@/shared/api/http-client';
import { OrderListPanel } from '@/features/order-management/ui/order-list-panel';

// 잘못된 import (상대 경로로 features 간 횡단)
import { ProductCard } from '../../product-catalog/ui/product-card'; // 금지
```

### tsconfig.json 설정

```json
{
  "compilerOptions": {
    "paths": {
      "@/*": ["./src/*"]
    }
  }
}
```

---

## 5. Barrel 파일 (index.ts) 규칙

### 사용하는 경우

- `shared/` 계층의 공개 API를 정리할 때

```typescript
// shared/api/index.ts
export { httpClient } from './http-client';
export { queryKeys } from './query-keys';
```

### 사용하지 않는 경우

- `features/` 모듈 내부에서는 barrel 파일을 사용하지 않는다.
- 직접 파일 경로를 import한다.

```typescript
// 올바른 import: 직접 경로
import { OrderListPanel } from '@/features/order-management/ui/order-list-panel';

// 금지: barrel import (features에서는 사용하지 않음)
import { OrderListPanel } from '@/features/order-management';
```

**이유**: Feature 모듈의 barrel 파일은 트리 셰이킹을 방해하고, 순환 의존성을 유발하기 쉽다.

---

## 6. 새 파일/디렉토리 추가 체크리스트

### 새 기능 모듈 추가 시

- [ ] `src/features/{feature-name}/` 디렉토리 생성
- [ ] 최소 `ui/`, `model/`, `routes/` 하위 디렉토리 생성
- [ ] 페이지 컴포넌트를 `routes/{feature-name}-page.tsx`에 작성
- [ ] `src/app/routes/`에 라우트 등록
- [ ] `src/app/providers/router.tsx`에 라우트 추가

### 새 공유 모듈 추가 시

- [ ] `src/shared/` 하위 적절한 디렉토리에 배치
- [ ] 도메인 비종속성 확인 또는 cross-feature 앱 셸 인프라인지 확인
- [ ] 필요 시 barrel 파일(`index.ts`) 갱신

### cross-feature 화면 조립 시

- [ ] 여러 feature를 동시에 조합하지만 어느 한 feature에도 속하지 않는지 확인
- [ ] `src/app/composition/{screen-name}/` 아래에 화면 조립 로직 배치
- [ ] composition 전용 보조 컴포넌트/훅도 같은 디렉토리에 함께 배치
- [ ] `src/app/routes/*.tsx`는 import/re-export만 담당하도록 유지

### composition 디렉토리 세분화 패턴

`src/app/composition/{screen-name}/`에서는 아래처럼 역할별 파일 분리를 우선한다.

```
app/composition/{screen-name}/
├── index.ts                              # 라우트가 소비하는 로컬 공개 API
├── {screen-name}-loader.ts               # 화면 전용 loader / preload 로직
├── {screen-name}-page.tsx              # 화면 최상위 조립
├── {screen-name}-model.ts              # 화면 내부 공유 계약(명시적 props/state model)
├── {screen-name}-chrome.tsx            # 레이아웃/프레임
├── {screen-name}-sections.tsx          # 큰 렌더 블록
├── {screen-name}-helpers.ts            # 순수 계산/포맷팅
├── {screen-name}-orchestration.ts      # WebSocket/이벤트/동기화 보조
└── use-{screen-name}-*.ts              # 상태 훅
```

화면이 커지면 하위 서브폴더를 도입한다. 예: `page/`, `canvas/`, `command-center/`, `directive/`, `advanced-controls/`, `insights/`, `approval/`, `runtime/`, `stage/`, `tasks/`. 각 서브폴더도 `index.ts`로 공개 API를 정리하고, 폴더 이름은 UI/오케스트레이션 책임이 바로 드러나게 유지한다.

- 화면 진입 컴포넌트는 props 전달과 섹션 조립에 집중한다.
- 라우트에서 직접 import하는 항목은 가능하면 `index.ts`를 통해 노출한다.
- loader 성격의 비동기 진입 로직은 `*-loader.ts`로 분리한다.
- 컴포넌트와 훅이 공유하는 타입 계약은 `*-model.ts`에 명시적으로 선언하고, 훅 `ReturnType`을 화면 공개 타입으로 직접 사용하지 않는다.
- 순수 파생 계산은 `*-helpers.ts`로 이동한다.
- WebSocket 메시지 해석, 상태 전이 판정, UI pulse 같은 cross-state 보조는 `*-orchestration.ts`로 분리할 수 있다.
- `features/`와 달리 `app/composition/**` 내부에서는 로컬 배럴 파일 사용을 허용한다. 목적은 화면 내부 리팩터링 중 import 경로를 안정적으로 유지하는 것이다.

### 새 라이브러리 래퍼 추가 시

- [ ] `src/shared/lib/{library-name}/` 디렉토리 생성
- [ ] 초기화 로직을 `init-{name}.ts`로 분리
- [ ] `app/providers/`에서 초기화 호출 연동
