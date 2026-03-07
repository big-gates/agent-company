# TanStack Query 가이드

## 1. 개요

이 프로젝트는 TanStack Query를 사용하여 서버 상태를 관리한다.

| 역할 | 도구 | 위치 |
|---|---|---|
| QueryClient 설정 | `QueryClientProvider` | `src/app/providers/query-client.tsx` |
| API 함수 | fetch 래퍼 | `src/features/*/api/*-api.ts` |
| 쿼리 키 관리 | 키 팩토리 | `src/shared/api/query-keys.ts` |
| HTTP 클라이언트 | 공용 인스턴스 | `src/shared/api/http-client.ts` |

---

## 2. QueryClient 설정

### 2-1. 프로바이더

```typescript
// src/app/providers/query-client.tsx

import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { ReactQueryDevtools } from '@tanstack/react-query-devtools';

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 1000 * 60,      // 1분
      gcTime: 1000 * 60 * 5,     // 5분 (v5: gcTime = 구 cacheTime)
      retry: 1,
      refetchOnWindowFocus: false,
    },
    mutations: {
      retry: 0,
    },
  },
});

interface QueryProviderProps {
  children: React.ReactNode;
}

export function QueryProvider({ children }: QueryProviderProps) {
  return (
    <QueryClientProvider client={queryClient}>
      {children}
      <ReactQueryDevtools initialIsOpen={false} />
    </QueryClientProvider>
  );
}
```

### 2-2. 기본 옵션 설명

| 옵션 | 값 | 설명 |
|---|---|---|
| `staleTime` | 60,000ms | 데이터가 "fresh"로 간주되는 시간 |
| `gcTime` | 300,000ms | 미사용 캐시 가비지 컬렉션 시간 |
| `retry` | 1 | 실패 시 재시도 횟수 |
| `refetchOnWindowFocus` | false | 윈도우 포커스 시 자동 재요청 비활성 |

---

## 3. 쿼리 키 관리

### 3-1. 키 팩토리 패턴

```typescript
// src/shared/api/query-keys.ts

export const queryKeys = {
  orders: {
    all: ['orders'] as const,
    list: (categoryId: string) => ['orders', 'list', categoryId] as const,
    detail: (id: string) => ['orders', 'detail', id] as const,
  },

  products: {
    all: ['products'] as const,
    list: (filters?: Record<string, string>) =>
      ['products', 'list', filters] as const,
    detail: (id: string) => ['products', 'detail', id] as const,
  },

  users: {
    all: ['users'] as const,
    detail: (id: string) => ['users', 'detail', id] as const,
  },
} as const;
```

### 3-2. 키 사용 규칙

```typescript
// 올바름: 키 팩토리 사용
useQuery({ queryKey: queryKeys.orders.list(categoryId), ... });

// 금지: 인라인 키
useQuery({ queryKey: ['orders', 'list', categoryId], ... });
```

### 3-3. 무효화 시 계층적 매칭

```typescript
const queryClient = useQueryClient();

// 특정 주문 목록만 무효화
queryClient.invalidateQueries({ queryKey: queryKeys.orders.list(categoryId) });

// 모든 주문 관련 쿼리 무효화
queryClient.invalidateQueries({ queryKey: queryKeys.orders.all });
```

---

## 4. API 함수 작성

### 4-1. 기본 구조

```typescript
// features/order-management/api/order-api.ts

import { httpClient } from '@/shared/api/http-client';
import type { Order, OrderDetail } from '../model/order-types';

// === API 함수 (순수 async 함수) ===

export async function fetchOrders(categoryId: string): Promise<Order[]> {
  const response = await httpClient.get(`/api/orders?categoryId=${encodeURIComponent(categoryId)}`);
  return response.data;
}

export async function fetchOrderDetail(orderId: string): Promise<OrderDetail> {
  const response = await httpClient.get(`/api/orders/${encodeURIComponent(orderId)}`);
  return response.data;
}

export async function createOrder(data: CreateOrderRequest): Promise<Order> {
  const response = await httpClient.post('/api/orders', data);
  return response.data;
}

export async function updateOrderStatus(orderId: string, status: string): Promise<void> {
  await httpClient.put(`/api/orders/${orderId}/status`, { status });
}

export async function deleteOrder(orderId: string): Promise<void> {
  await httpClient.delete(`/api/orders/${orderId}`);
}
```

### 4-2. HTTP 클라이언트

```typescript
// shared/api/http-client.ts

const API_BASE_URL = import.meta.env.VITE_API_BASE_URL ?? '';

interface HttpResponse<T> {
  data: T;
  status: number;
}

async function request<T>(url: string, options?: RequestInit): Promise<HttpResponse<T>> {
  const response = await fetch(`${API_BASE_URL}${url}`, {
    headers: {
      'Content-Type': 'application/json',
    },
    ...options,
  });

  if (!response.ok) {
    throw new Error(`HTTP ${response.status}: ${response.statusText}`);
  }

  const data = await response.json();
  return { data, status: response.status };
}

export const httpClient = {
  get: <T>(url: string) => request<T>(url),
  post: <T>(url: string, body?: unknown) =>
    request<T>(url, {
      method: 'POST',
      body: body ? JSON.stringify(body) : undefined,
    }),
  put: <T>(url: string, body?: unknown) =>
    request<T>(url, {
      method: 'PUT',
      body: body ? JSON.stringify(body) : undefined,
    }),
  delete: <T>(url: string) =>
    request<T>(url, { method: 'DELETE' }),
};
```

---

## 5. useQuery 패턴

### 5-1. 기본 사용

```typescript
import { useQuery } from '@tanstack/react-query';
import { queryKeys } from '@/shared/api/query-keys';
import { fetchOrders } from '../api/order-api';

export function useOrders(categoryId: string) {
  return useQuery({
    queryKey: queryKeys.orders.list(categoryId),
    queryFn: () => fetchOrders(categoryId),
    enabled: Boolean(categoryId),
  });
}
```

### 5-2. 폴링 (주기적 재요청)

```typescript
export function useOrders(categoryId: string) {
  return useQuery({
    queryKey: queryKeys.orders.list(categoryId),
    queryFn: () => fetchOrders(categoryId),
    enabled: Boolean(categoryId),
    refetchInterval: 5000,  // 5초마다 재요청
  });
}
```

### 5-3. 조건부 쿼리

```typescript
export function useOrderDetail(orderId: string | null) {
  return useQuery({
    queryKey: queryKeys.orders.detail(orderId ?? ''),
    queryFn: () => fetchOrderDetail(orderId!),
    enabled: Boolean(orderId),  // orderId가 있을 때만 실행
  });
}
```

### 5-4. 데이터 변환 (select)

```typescript
export function useProductNames(categoryId: string) {
  return useQuery({
    queryKey: queryKeys.products.list(categoryId),
    queryFn: () => fetchProducts(categoryId),
    select: (products) => products.map((p) => p.name),
  });
}
```

---

## 6. useMutation 패턴

### 6-1. 기본 사용

```typescript
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { queryKeys } from '@/shared/api/query-keys';
import { createOrder } from '../api/order-api';

export function useCreateOrder() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: (data: CreateOrderRequest) => createOrder(data),
    onSuccess: () => {
      // 성공 시 관련 쿼리 무효화
      queryClient.invalidateQueries({
        queryKey: queryKeys.orders.all,
      });
    },
  });
}
```

### 6-2. 낙관적 업데이트

```typescript
export function useUpdateOrderStatus() {
  const queryClient = useQueryClient();

  return useMutation({
    mutationFn: ({ orderId, status }: { orderId: string; status: string }) =>
      updateOrderStatus(orderId, status),

    onMutate: async ({ orderId, status }) => {
      // 진행 중인 쿼리 취소
      await queryClient.cancelQueries({ queryKey: queryKeys.orders.all });

      // 이전 데이터 스냅샷
      const previous = queryClient.getQueryData(queryKeys.orders.all);

      // 낙관적 업데이트
      queryClient.setQueryData(queryKeys.orders.all, (old: Order[] | undefined) =>
        old?.map((o) => (o.id === orderId ? { ...o, status } : o))
      );

      return { previous };
    },

    onError: (_err, _vars, context) => {
      // 에러 시 롤백
      if (context?.previous) {
        queryClient.setQueryData(queryKeys.orders.all, context.previous);
      }
    },

    onSettled: () => {
      queryClient.invalidateQueries({ queryKey: queryKeys.orders.all });
    },
  });
}
```

---

## 7. 로딩/에러 상태 처리

### 7-1. 컴포넌트에서 상태 처리

```typescript
import { useOrders } from '../api/order-api';

export function OrderOverview({ categoryId }: { categoryId: string }) {
  const { data, isLoading, isError, error, refetch } = useOrders(categoryId);

  if (isLoading) {
    return <div className="loading">로딩 중...</div>;
  }

  if (isError) {
    return (
      <div className="error">
        <p>데이터를 불러오지 못했습니다: {error.message}</p>
        <button onClick={() => refetch()}>다시 시도</button>
      </div>
    );
  }

  if (!data) {
    return <div className="empty">데이터가 없습니다.</div>;
  }

  return (
    <div>
      <h2>주문 현황</h2>
      <p>총 {data.length}건</p>
    </div>
  );
}
```

### 7-2. Mutation 상태 처리

```typescript
export function OrderCreateForm({ categoryId }: { categoryId: string }) {
  const { mutate, isPending, isError, error } = useCreateOrder();
  const [title, setTitle] = useState('');

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    mutate({ categoryId, title });
  };

  return (
    <form onSubmit={handleSubmit}>
      <input
        value={title}
        onChange={(e) => setTitle(e.target.value)}
        disabled={isPending}
      />
      <button type="submit" disabled={isPending}>
        {isPending ? '생성 중...' : '주문 생성'}
      </button>
      {isError && <p className="error">{error.message}</p>}
    </form>
  );
}
```

---

## 8. 금지 사항

| 금지 패턴 | 이유 | 올바른 방법 |
|---|---|---|
| TanStack Query 데이터를 Zustand에 복사 | 이중 상태 관리, 동기화 문제 | `useQuery` 직접 사용 |
| 인라인 쿼리 키 | 키 불일치로 캐시 미스 | `queryKeys` 팩토리 사용 |
| `queryClient`를 컴포넌트 외부에서 남용 | React 생명주기 외부 접근 위험 | 훅 내부에서 `useQueryClient()` 사용 |
| `refetchOnWindowFocus: true` | 불필요한 네트워크 요청 | 기본값 `false` 유지 |
| 여러 `useQuery`에서 동일 API 호출 | 중복 요청 | 같은 쿼리 키 사용 시 TanStack Query가 자동 중복 제거 |

---

## 9. 체크리스트

- [ ] 쿼리 키를 `queryKeys` 팩토리에서 가져오는가?
- [ ] API 함수가 `features/*/api/`에 위치하는가?
- [ ] `enabled` 옵션으로 불필요한 요청을 방지하는가?
- [ ] 로딩/에러 상태를 적절히 처리하는가?
- [ ] Mutation 성공 시 관련 쿼리를 무효화하는가?
- [ ] TanStack Query 데이터를 Zustand에 복사하지 않았는가?
- [ ] `staleTime`/`gcTime`이 적절한가?
