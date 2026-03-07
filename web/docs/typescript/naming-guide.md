# 네이밍 가이드

## 1. 파일 네이밍

### 1-1. 규칙 요약

| 파일 유형 | 케이스 | 확장자 | 예시 |
|---|---|---|---|
| 컴포넌트 | `kebab-case` | `.tsx` | `order-list-panel.tsx` |
| 페이지 | `kebab-case-page` | `.tsx` | `product-detail-page.tsx` |
| 훅 | `use-kebab-case` | `.ts` | `use-page-title.ts` |
| Zustand 스토어 | `kebab-case-store` | `.ts` | `order-filter-store.ts` |
| API 함수 | `kebab-case-api` | `.ts` | `order-api.ts`, `product-api.ts` |
| 타입 정의 | `kebab-case` | `.ts` | `order-types.ts`, `product.ts` |
| Zod 스키마 | `kebab-case-schema` | `.ts` | `product-form-schema.ts` |
| 유틸리티 | `kebab-case` | `.ts` | `cn.ts`, `http-client.ts` |
| 상수 | `kebab-case` | `.ts` | `query-keys.ts` |
| 타입 선언 | `kebab-case` | `.d.ts` | `env.d.ts` |
| 스타일 | `kebab-case` | `.css` | `material3.css` |
| 테스트 | `원본파일명.test` | `.ts(x)` | `order-api.test.ts` |
| 설정 파일 | 도구별 관례 | — | `vite.config.ts`, `tsconfig.json` |

### 1-2. 예시

```
features/{feature-name}/
├── ui/
│   ├── {feature-name}-panel.tsx         ← 컴포넌트
│   ├── {feature-name}-list.tsx          ← 컴포넌트
│   └── {feature-name}-detail-modal.tsx  ← 컴포넌트
├── model/
│   ├── {feature-name}-types.ts          ← 타입 정의
│   └── {feature-name}-status.ts         ← 타입 정의
├── api/
│   └── {feature-name}-api.ts            ← API 함수
├── schema/
│   └── {feature-name}-schema.ts         ← Zod 스키마
├── store/
│   └── {feature-name}-store.ts          ← Zustand 스토어
└── routes/
    └── {feature-name}-page.tsx          ← 페이지 컴포넌트
```

---

## 2. 컴포넌트 함수 네이밍

### 2-1. PascalCase 함수명

파일명은 `kebab-case.tsx`이지만, 컴포넌트 함수명은 `PascalCase`를 사용한다.

```typescript
// 파일명: order-list-panel.tsx
// 함수명: OrderListPanel

export function OrderListPanel() {
  return <div>...</div>;
}
```

```typescript
// 파일명: product-card.tsx
// 함수명: ProductCard

export function ProductCard({ name, price }: ProductCardProps) {
  return <article>...</article>;
}
```

### 2-2. 파일명 <-> 함수명 대응 규칙

| 파일명 | 함수명 |
|---|---|
| `order-list-panel.tsx` | `OrderListPanel` |
| `product-card.tsx` | `ProductCard` |
| `user-profile-modal.tsx` | `UserProfileModal` |
| `order-chart.tsx` | `OrderChart` |
| `page-shell.tsx` | `PageShell` |

**규칙**: 파일명의 `kebab-case`를 `PascalCase`로 변환하면 함수명이 된다.

---

## 3. 훅 네이밍

### 3-1. use 접두사 (camelCase)

```typescript
// 올바른 훅 이름
function usePageTitle(title: string) { ... }
function useDebounce<T>(value: T, delay: number) { ... }
function useOrders(categoryId: string) { ... }

// 잘못된 훅 이름
function getPageTitle(title: string) { ... }  // use 접두사 없음
function UsePageTitle(title: string) { ... }  // PascalCase 금지
```

### 3-2. 파일명과 훅 이름

| 파일명 | 훅 이름 |
|---|---|
| `use-page-title.ts` | `usePageTitle` |
| `use-debounce.ts` | `useDebounce` |

---

## 4. Zustand 스토어 네이밍

### 4-1. 파일명

```
{feature-name}-store.ts
{feature-name}-{concern}-store.ts
```

예시:
- `order-filter-store.ts`
- `product-editor-store.ts`
- `user-settings-store.ts`
- `catalog-layout-store.ts`

### 4-2. 스토어 훅 이름

```typescript
// 파일명: order-filter-store.ts
export const useOrderFilterStore = create<OrderFilterState>(...);

// 파일명: product-editor-store.ts
export const useProductEditorStore = create<ProductEditorState>(...);

// 파일명: catalog-layout-store.ts
export const useCatalogLayoutStore = create<CatalogLayoutState>(...);
```

**규칙**: `use` + 파일명의 PascalCase 변환 (Store 접미사 포함)

---

## 5. 타입/인터페이스 네이밍

### 5-1. PascalCase

```typescript
// PascalCase
interface OrderSummary { ... }
interface ProductCardProps { ... }
type OrderStatus = 'pending' | 'confirmed' | 'shipped' | 'delivered';
type PaymentMethod = 'card' | 'bank-transfer' | 'cash';

// 잘못된 네이밍
interface orderSummary { ... }        // camelCase
interface ORDER_SUMMARY { ... }       // SCREAMING_SNAKE_CASE
type order_status = '...';            // snake_case
```

### 5-2. 접미사 규칙

| 용도 | 접미사 | 예시 |
|---|---|---|
| 컴포넌트 Props | `Props` | `ProductCardProps`, `PageShellProps` |
| API 요청 | `Request` | `CreateOrderRequest`, `UpdateProductRequest` |
| API 응답 | `Response` | `OrderListResponse`, `ProductDetailResponse` |
| 스토어 상태 | `State` | `OrderFilterState`, `CatalogLayoutState` |
| 폼 데이터 | `FormData` 또는 `Data` | `OrderFormData`, `ProductFormData` |
| 이벤트 핸들러 | — (함수 타입) | `type OnSubmit = (data: FormData) => void` |

### 5-3. 금지 패턴

```typescript
// 금지: I 접두사 (헝가리안 표기법)
interface IProduct { ... }

// 올바름
interface Product { ... }

// 금지: T 접두사 (제네릭 매개변수 제외)
type TProductType = 'physical' | 'digital';

// 올바름
type ProductType = 'physical' | 'digital';
```

---

## 6. 상수 네이밍

### 6-1. SCREAMING_SNAKE_CASE

```typescript
// 상수는 SCREAMING_SNAKE_CASE
const API_BASE_URL = 'http://localhost:8080';
const MAX_RETRY_COUNT = 3;
const DEFAULT_PAGE_SIZE = 20;

// as const 객체도 SCREAMING_SNAKE_CASE
const ORDER_STATUSES = {
  PENDING: 'pending',
  CONFIRMED: 'confirmed',
  SHIPPED: 'shipped',
  DELIVERED: 'delivered',
  CANCELLED: 'cancelled',
} as const;

type OrderStatus = typeof ORDER_STATUSES[keyof typeof ORDER_STATUSES];
```

### 6-2. 쿼리 키 상수

```typescript
// shared/api/query-keys.ts

export const queryKeys = {
  orders: {
    all: ['orders'] as const,
    list: (categoryId: string) => ['orders', 'list', categoryId] as const,
    detail: (id: string) => ['orders', 'detail', id] as const,
  },
  products: {
    all: ['products'] as const,
    list: (filters?: Record<string, string>) => ['products', 'list', filters] as const,
    detail: (id: string) => ['products', 'detail', id] as const,
  },
  users: {
    all: ['users'] as const,
    detail: (id: string) => ['users', 'detail', id] as const,
  },
} as const;
```

---

## 7. 이벤트 핸들러 네이밍

### 7-1. 내부 핸들러: handle 접두사

```typescript
export function ProductCard({ product, onEdit, onDelete }: ProductCardProps) {
  // 내부 핸들러는 handle 접두사
  const handleEditClick = () => {
    onEdit(product.id);
  };

  const handleDeleteClick = () => {
    if (confirm('삭제하시겠습니까?')) {
      onDelete(product.id);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      handleEditClick();
    }
  };

  return (
    <div onKeyDown={handleKeyDown}>
      <button onClick={handleEditClick}>편집</button>
      <button onClick={handleDeleteClick}>삭제</button>
    </div>
  );
}
```

### 7-2. Props 콜백: on 접두사

```typescript
// Props 콜백은 on 접두사
interface ProductCardProps {
  product: Product;
  onEdit: (id: string) => void;
  onDelete: (id: string) => void;
  onSelect: (id: string) => void;
  onStatusChange: (id: string, status: string) => void;
}
```

### 7-3. 핸들러 이름 패턴

| 동작 | 내부 (handle) | Props (on) |
|---|---|---|
| 클릭 | `handleClick` | `onClick` |
| 제출 | `handleSubmit` | `onSubmit` |
| 변경 | `handleChange` | `onChange` |
| 토글 | `handleToggle` | `onToggle` |
| 선택 | `handleSelect` | `onSelect` |
| 닫기 | `handleClose` | `onClose` |
| 삭제 | `handleDelete` | `onDelete` |

---

## 8. Boolean 네이밍

### 8-1. is/has/can/should 접두사

```typescript
// 올바른 boolean 네이밍
interface CatalogState {
  isLoading: boolean;
  isPaused: boolean;
  isConnected: boolean;
  hasError: boolean;
  hasSelection: boolean;
  canEdit: boolean;
  canDelete: boolean;
  shouldAutoRefresh: boolean;
}

// 잘못된 boolean 네이밍
interface CatalogState {
  loading: boolean;       // is 접두사 없음
  paused: boolean;        // is 접두사 없음
  error: boolean;         // has 접두사 없음 (error는 에러 객체와 혼동)
  editable: boolean;      // can 접두사 선호
}
```

### 8-2. 변수/상수

```typescript
const isLoading = true;
const hasPermission = user.role === 'admin';
const canSubmit = formState.isValid && !formState.isSubmitting;
const shouldShowBanner = errorCount >= 3;
```

---

## 9. 디렉토리 네이밍

모든 디렉토리는 `kebab-case`를 사용한다.

```
올바른 디렉토리명
order-management/
product-catalog/
user-profile/
order-analytics/

잘못된 디렉토리명
orderManagement/      (camelCase)
OrderManagement/      (PascalCase)
order_management/     (snake_case)
```

---

## 10. 네이밍 체크리스트

- [ ] 파일명이 `kebab-case`인가?
- [ ] 컴포넌트 함수명이 `PascalCase`인가?
- [ ] 훅 이름이 `use` 접두사 + `camelCase`인가?
- [ ] 스토어 이름이 `use` + PascalCase + `Store`인가?
- [ ] 타입/인터페이스가 `PascalCase`인가?
- [ ] 상수가 `SCREAMING_SNAKE_CASE`인가?
- [ ] 이벤트 핸들러가 `handle`/`on` 접두사를 사용하는가?
- [ ] Boolean이 `is`/`has`/`can`/`should` 접두사를 사용하는가?
- [ ] 디렉토리가 `kebab-case`인가?
- [ ] `I` 접두사(헝가리안)를 사용하지 않았는가?
