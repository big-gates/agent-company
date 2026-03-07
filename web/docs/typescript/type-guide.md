# 타입 가이드

## 1. 기본 원칙

| 규칙 | 설명 |
|---|---|
| `any` 금지 | `unknown`을 사용하고, 타입 가드로 좁힌다 |
| `enum` 금지 | `as const` 객체 또는 union type을 사용한다 |
| 비-null 단언(`!`) 금지 | optional chaining(`?.`) 또는 타입 가드를 사용한다 |
| `interface` for objects | 객체 형태의 타입 정의에는 `interface`를 사용한다 |
| `type` for unions | 유니온, 인터섹션, 매핑 타입에는 `type`을 사용한다 |

---

## 2. interface vs type

### 2-1. interface 사용 — 객체 형태

```typescript
// 객체 형태 → interface
interface Product {
  id: string;
  name: string;
  price: number;
  category: string;
  description: string;
}

// Props → interface
interface ProductCardProps {
  product: Product;
  onEdit: (id: string) => void;
  onDelete: (id: string) => void;
}

// API 응답 → interface
interface OrderListResponse {
  orders: Order[];
  totalCount: number;
  currentPage: number;
}
```

### 2-2. type 사용 — 유니온, 인터섹션, 매핑

```typescript
// 유니온 → type
type PaymentMethod = 'card' | 'bank-transfer' | 'cash';

type UserRole = 'admin' | 'manager' | 'member';

type OrderStatus = 'pending' | 'confirmed' | 'shipped' | 'delivered' | 'cancelled';

// 인터섹션 → type
type ProductWithMetrics = Product & {
  salesCount: number;
  averageRating: number;
};

// 매핑 타입 → type
type PartialProduct = Partial<Product>;
type ReadonlyProduct = Readonly<Product>;

// 함수 타입 → type
type EventHandler = (event: React.MouseEvent) => void;
type ApiCall<T> = (params: Record<string, string>) => Promise<T>;
```

### 2-3. 잘못된 사용 예시

```typescript
// 금지: 객체 형태인데 type 사용
type ProductProps = {
  name: string;
  price: number;
};

// 금지: enum 사용
enum PaymentMethod {
  Card = 'card',
  BankTransfer = 'bank-transfer',
}

// 올바른 대안: as const 객체
const PAYMENT_METHODS = {
  CARD: 'card',
  BANK_TRANSFER: 'bank-transfer',
  CASH: 'cash',
} as const;

type PaymentMethod = typeof PAYMENT_METHODS[keyof typeof PAYMENT_METHODS];
```

---

## 3. 타입 정의 위치

| 타입 종류 | 위치 | 예시 |
|---|---|---|
| 도메인 모델 타입 | `features/{feature-name}/model/` | `features/order-management/model/order-types.ts` |
| 도메인 스키마 | `features/{feature-name}/schema/` | `features/order-management/schema/order-schema.ts` |
| API 요청/응답 타입 | `features/{feature-name}/model/` | `features/product-catalog/model/types.ts` |
| 공유 타입 | `shared/types/` | `shared/types/env.d.ts` |
| Props 타입 | 해당 컴포넌트 파일 내 | 컴포넌트 바로 위에 정의 |
| 스토어 상태 타입 | `features/{feature-name}/store/` | 스토어 파일 내 정의 |

### 도메인 모델 타입 예시

```typescript
// features/order-management/model/order-types.ts

export interface Order {
  id: string;
  customerId: string;
  title: string;
  status: OrderStatus;
  totalAmount: number;
  createdAt: string;
  completedAt: string | null;
}

export type OrderStatus = 'pending' | 'confirmed' | 'shipped' | 'delivered' | 'cancelled';

export interface OrderSummary {
  totalOrders: number;
  pendingCount: number;
  completedCount: number;
  totalRevenue: number;
}
```

```typescript
// features/order-management/model/order-status.ts

export const ORDER_STATUSES = [
  'pending',
  'confirmed',
  'shipped',
  'delivered',
  'cancelled',
] as const;

export type OrderStatus = typeof ORDER_STATUSES[number];

export const STATUS_LABELS: Record<OrderStatus, string> = {
  pending: '대기',
  confirmed: '확인',
  shipped: '배송',
  delivered: '완료',
  cancelled: '취소',
};
```

---

## 4. Zod 스키마 (런타임 검증)

`features/{feature-name}/schema/`에 위치한다. React Hook Form과 연동하거나 API 응답을 검증한다.

### 4-1. 폼 스키마

```typescript
// features/product-catalog/schema/product-form-schema.ts

import { z } from 'zod';

export const productFormSchema = z.object({
  name: z
    .string()
    .min(1, '이름은 필수입니다')
    .max(100, '이름은 100자 이내여야 합니다'),
  price: z
    .number()
    .min(0, '가격은 0 이상이어야 합니다'),
  category: z.enum(['electronics', 'clothing', 'food'], {
    required_error: '카테고리를 선택하세요',
  }),
  description: z
    .string()
    .min(10, '설명은 최소 10자 이상이어야 합니다')
    .max(500, '설명은 500자 이내여야 합니다'),
  tags: z.array(z.string()).optional(),
});

// Zod 스키마에서 타입 추론
export type ProductFormData = z.infer<typeof productFormSchema>;
```

### 4-2. API 응답 스키마

```typescript
// features/order-management/schema/order-schema.ts

import { z } from 'zod';

export const orderSchema = z.object({
  id: z.string(),
  customerId: z.string(),
  title: z.string(),
  status: z.enum(['pending', 'confirmed', 'shipped', 'delivered', 'cancelled']),
  totalAmount: z.number(),
  createdAt: z.string(),
  completedAt: z.string().nullable(),
});

export const orderListSchema = z.object({
  orders: z.array(orderSchema),
  totalCount: z.number(),
  currentPage: z.number(),
});

export type Order = z.infer<typeof orderSchema>;
export type OrderList = z.infer<typeof orderListSchema>;
```

### 4-3. Zod <-> TypeScript 타입 관계

| 용도 | 방법 |
|---|---|
| 폼 검증 | Zod 스키마 정의 → `z.infer<>` 타입 추론 |
| API 응답 검증 | Zod 스키마 정의 → `schema.parse(data)` 런타임 검증 |
| 순수 타입 정의 | `interface` 또는 `type` 직접 정의 (런타임 검증 불필요 시) |

---

## 5. 제네릭 패턴

### 5-1. API 응답 제네릭

```typescript
// shared/api/http-client.ts

interface ApiResponse<T> {
  data: T;
  status: number;
  message: string;
}

async function get<T>(url: string): Promise<ApiResponse<T>> {
  const response = await fetch(url);
  const data = await response.json();
  return data as ApiResponse<T>;
}
```

### 5-2. 스토어 팩토리 제네릭

```typescript
// shared/state/create-store.ts

import { create, type StateCreator } from 'zustand';

export function createStore<T>(initializer: StateCreator<T>) {
  return create<T>(initializer);
}
```

---

## 6. 타입 가드

### 6-1. 커스텀 타입 가드

```typescript
function isOrder(value: unknown): value is Order {
  return (
    typeof value === 'object' &&
    value !== null &&
    'id' in value &&
    'status' in value
  );
}

// 사용
function processMessage(data: unknown) {
  if (isOrder(data)) {
    // data는 Order 타입으로 좁혀짐
    console.log(data.status);
  }
}
```

### 6-2. discriminated union

```typescript
type WebSocketMessage =
  | { type: 'data:snapshot'; payload: DataSnapshot }
  | { type: 'data:update'; payload: DataUpdatePayload }
  | { type: 'data:error'; payload: ErrorPayload };

function handleMessage(msg: WebSocketMessage) {
  switch (msg.type) {
    case 'data:snapshot':
      // msg.payload는 DataSnapshot
      updateSnapshot(msg.payload);
      break;
    case 'data:update':
      // msg.payload는 DataUpdatePayload
      applyUpdate(msg.payload);
      break;
    case 'data:error':
      // msg.payload는 ErrorPayload
      handleError(msg.payload);
      break;
  }
}
```

---

## 7. 환경변수 타입

```typescript
// shared/types/env.d.ts

/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_API_BASE_URL: string;
  readonly VITE_WS_URL: string;
  readonly VITE_SENTRY_DSN: string;
  readonly VITE_ENVIRONMENT: 'development' | 'staging' | 'production';
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
```

---

## 8. 타입 작성 체크리스트

- [ ] 객체 형태에 `interface`를 사용했는가?
- [ ] 유니온/인터섹션에 `type`을 사용했는가?
- [ ] `any`를 사용하지 않았는가?
- [ ] `enum`을 사용하지 않았는가?
- [ ] 비-null 단언(`!`)을 사용하지 않았는가?
- [ ] 타입이 적절한 위치에 정의되었는가? (model/ or schema/)
- [ ] Zod 스키마가 필요한 경우 정의되었는가?
- [ ] `z.infer<>`로 타입 추론을 활용했는가?
- [ ] 환경변수가 `env.d.ts`에 선언되었는가?
- [ ] 제네릭이 적절히 사용되었는가?
