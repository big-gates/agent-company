# 훅 가이드

## 1. 기본 원칙

- 커스텀 훅 이름은 반드시 `use` 접두사를 사용한다.
- 파일명은 `use-kebab-case.ts` 형식을 따른다.
- 훅은 React 컴포넌트 또는 다른 훅의 최상위에서만 호출한다.
- 조건문, 반복문, 콜백 내부에서 훅을 호출하지 않는다.

---

## 2. 훅 배치 위치

| 훅 유형 | 위치 | 예시 |
|---|---|---|
| Feature 전용 스토어 훅 | `features/{feature-name}/store/` | `features/order-management/store/order-filter-store.ts` |
| Feature 전용 UI 훅 | `features/{feature-name}/ui/` (컴포넌트와 같은 디렉토리) | 해당 컴포넌트에서만 사용하는 로직 분리 |
| App composition 전용 훅 | `app/composition/{screen-name}/` | route/layout 조립 화면에서만 사용하는 WebSocket, UI 오케스트레이션 훅 |
| 공유 훅 | `shared/ui/hooks/` | `shared/ui/hooks/use-page-title.ts` |
| TanStack Query 훅 | `features/{feature-name}/api/` (API 함수와 함께) | API 함수 파일 내 커스텀 query 훅 |

### 배치 결정 기준

```
해당 훅이 2개 이상 feature에서 사용되는가?
├── 예 → shared/ui/hooks/
└── 아니오 → features/{feature-name}/ 내부
    ├── 스토어 관련 → features/{feature-name}/store/
    ├── API 관련 → features/{feature-name}/api/
    └── UI 로직 → features/{feature-name}/ui/
```

---

## 3. 공유 훅 패턴

### 3-1. usePageTitle

```typescript
// shared/ui/hooks/use-page-title.ts

import { useEffect } from 'react';

export function usePageTitle(title: string) {
  useEffect(() => {
    const previousTitle = document.title;
    document.title = `${title} | My App`;

    return () => {
      document.title = previousTitle;
    };
  }, [title]);
}
```

### 3-2. 범용 유틸리티 훅

```typescript
// shared/ui/hooks/use-debounce.ts

import { useState, useEffect } from 'react';

export function useDebounce<T>(value: T, delay: number): T {
  const [debouncedValue, setDebouncedValue] = useState<T>(value);

  useEffect(() => {
    const timer = setTimeout(() => {
      setDebouncedValue(value);
    }, delay);

    return () => clearTimeout(timer);
  }, [value, delay]);

  return debouncedValue;
}
```

---

## 4. Zustand 스토어 훅

Zustand 스토어 자체가 훅으로 동작한다. `features/{feature-name}/store/`에 위치한다.

### 4-1. 기본 스토어 훅

```typescript
// features/order-management/store/order-filter-store.ts

import { create } from 'zustand';

interface OrderFilterState {
  selectedStatus: string | null;
  searchQuery: string;
  sortBy: string;
  setSelectedStatus: (status: string | null) => void;
  setSearchQuery: (query: string) => void;
  setSortBy: (sort: string) => void;
  resetFilters: () => void;
}

export const useOrderFilterStore = create<OrderFilterState>((set) => ({
  selectedStatus: null,
  searchQuery: '',
  sortBy: 'createdAt',
  setSelectedStatus: (status) => set({ selectedStatus: status }),
  setSearchQuery: (query) => set({ searchQuery: query }),
  setSortBy: (sort) => set({ sortBy: sort }),
  resetFilters: () => set({ selectedStatus: null, searchQuery: '', sortBy: 'createdAt' }),
}));
```

### 4-2. 셀렉터를 활용한 성능 최적화

```typescript
// 컴포넌트에서 사용 시 — 필요한 상태만 선택

// 올바름: 셀렉터로 필요한 값만 구독
const selectedStatus = useOrderFilterStore((s) => s.selectedStatus);
const searchQuery = useOrderFilterStore((s) => s.searchQuery);

// 잘못됨: 전체 상태 구독 (불필요한 리렌더링 유발)
const state = useOrderFilterStore();
```

### 4-3. 액션 추출 패턴

```typescript
// 액션만 사용할 때는 별도 셀렉터로 추출 (리렌더링 방지)
const setSearchQuery = useOrderFilterStore((s) => s.setSearchQuery);
const resetFilters = useOrderFilterStore((s) => s.resetFilters);
```

---

## 5. TanStack Query 훅

`features/{feature-name}/api/` 파일 내에서 API 함수와 함께 정의하거나, 별도 훅 파일로 분리한다.

### 5-1. useQuery 래핑

```typescript
// features/order-management/api/order-api.ts

import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { httpClient } from '@/shared/api/http-client';
import { queryKeys } from '@/shared/api/query-keys';

interface Order {
  id: string;
  title: string;
  status: string;
  totalAmount: number;
}

// API 함수
async function fetchOrders(categoryId: string): Promise<Order[]> {
  const response = await httpClient.get(`/api/orders?categoryId=${categoryId}`);
  return response.data;
}

// Query 훅
export function useOrders(categoryId: string) {
  return useQuery({
    queryKey: queryKeys.orders.list(categoryId),
    queryFn: () => fetchOrders(categoryId),
    enabled: Boolean(categoryId),
  });
}
```

### 5-2. useMutation 래핑

```typescript
// features/order-management/api/order-api.ts (계속)

async function createOrder(data: CreateOrderRequest): Promise<Order> {
  const response = await httpClient.post('/api/orders', data);
  return response.data;
}

export function useCreateOrder() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: createOrder,
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.orders.all });
    },
  });
}
```

---

## 6. WebSocket 훅

WebSocket 연결 상태는 Zustand 스토어에서 관리하고, 연결/해제는 훅에서 처리한다.

```typescript
// features/{feature-name}/store/{feature-name}-ws-store.ts

import { create } from 'zustand';

interface WsState {
  ws: WebSocket | null;
  isConnected: boolean;
  connect: (url: string) => void;
  disconnect: () => void;
  onMessage: (handler: (data: unknown) => void) => void;
}

export const useWsStore = create<WsState>((set, get) => ({
  ws: null,
  isConnected: false,

  connect: (url) => {
    const ws = new WebSocket(url);
    ws.onopen = () => set({ isConnected: true });
    ws.onclose = () => set({ isConnected: false, ws: null });
    set({ ws });
  },

  disconnect: () => {
    const { ws } = get();
    ws?.close();
    set({ ws: null, isConnected: false });
  },

  onMessage: (handler) => {
    const { ws } = get();
    if (ws) {
      ws.onmessage = (event) => {
        const data = JSON.parse(event.data);
        handler(data);
      };
    }
  },
}));
```

### 컴포넌트에서 사용

```typescript
import { useEffect } from 'react';
import { useWsStore } from '../store/{feature-name}-ws-store';

export function LiveDataTerminal() {
  const connect = useWsStore((s) => s.connect);
  const disconnect = useWsStore((s) => s.disconnect);
  const isConnected = useWsStore((s) => s.isConnected);

  useEffect(() => {
    connect('ws://localhost:8080/ws/data');

    return () => {
      disconnect();
    };
  }, [connect, disconnect]);

  return (
    <div className="terminal">
      <span>{isConnected ? '연결됨' : '연결 끊김'}</span>
      {/* 데이터 출력 */}
    </div>
  );
}
```

---

## 7. React Hook Form 훅

폼 관련 훅은 `features/{feature-name}/ui/` 컴포넌트 내부에서 직접 사용한다.

```typescript
import { useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { orderFormSchema, type OrderFormData } from '../schema/order-form-schema';

export function OrderCreateForm({ onSubmit }: { onSubmit: (data: OrderFormData) => void }) {
  const {
    register,
    handleSubmit,
    formState: { errors, isSubmitting },
  } = useForm<OrderFormData>({
    resolver: zodResolver(orderFormSchema),
    defaultValues: {
      title: '',
      quantity: 1,
      category: 'general',
    },
  });

  return (
    <form onSubmit={handleSubmit(onSubmit)}>
      <label>
        제목
        <input {...register('title')} />
        {errors.title && <span>{errors.title.message}</span>}
      </label>
      <button type="submit" disabled={isSubmitting}>
        생성
      </button>
    </form>
  );
}
```

---

## 8. 훅 작성 체크리스트

- [ ] 훅 이름이 `use`로 시작하는가?
- [ ] 파일명이 `use-kebab-case.ts`인가? (스토어 파일 제외)
- [ ] 적절한 위치에 배치했는가? (공유 vs feature 전용)
- [ ] 컴포넌트 최상위에서만 호출하는가?
- [ ] 의존성 배열(`deps`)이 정확한가?
- [ ] cleanup 함수가 필요한 경우 반환하는가? (useEffect)
- [ ] Zustand 셀렉터로 필요한 상태만 구독하는가?
- [ ] 다른 feature 모듈의 훅을 직접 import하지 않았는가?
