# 상태 관리 가이드

## 1. 상태 관리 전략 개요

이 프로젝트는 상태 유형에 따라 적절한 도구를 선택한다. React Context는 사용하지 않으며, 전역 클라이언트 상태는 Zustand로 관리한다.

| 상태 유형 | 도구 | 위치 | 용도 |
|---|---|---|---|
| 서버 상태 | TanStack Query | `features/*/api/` | API 데이터 캐싱, 동기화, 재시도 |
| 클라이언트 전역 상태 | Zustand | `features/*/store/`, `shared/state/` | UI 전역 상태, WebSocket 상태, cross-feature 워크스페이스 상태 |
| 로컬 UI 상태 | `useState` / `useReducer` | 컴포넌트 내부 | 토글, 폼 입력, 모달 열기/닫기 |
| URL 상태 | React Router `searchParams` | `features/*/routes/` | 필터, 페이지네이션, 탭 선택 |
| 폼 상태 | React Hook Form | `features/*/ui/` | 폼 입력값, 유효성 검증 상태 |
| WebSocket 상태 | Zustand + WebSocket API | `features/*/store/` | 실시간 데이터 스트림 |

---

## 2. 상태 유형 선택 가이드

### 판단 흐름도

```
데이터가 서버에서 오는가?
├── 예 → TanStack Query (features/*/api/)
└── 아니오 → 클라이언트 상태
    ├── URL에 반영해야 하는가?
    │   └── 예 → React Router searchParams
    ├── 여러 컴포넌트가 공유하는가?
    │   ├── 예 → Zustand 스토어 (features/*/store/)
    │   └── 아니오 → useState (컴포넌트 내부)
    └── 폼 입력인가?
        └── 예 → React Hook Form
```

---

## 3. 서버 상태 — TanStack Query

### 3-1. 사용 시점

- API에서 가져온 데이터
- 서버 동기화가 필요한 데이터 (캐시 무효화, 낙관적 업데이트)
- 폴링이 필요한 데이터

### 3-2. 위치

```
features/{feature-name}/api/{feature-name}-api.ts
```

### 3-3. 패턴

```typescript
// features/order-management/api/order-api.ts

import { useQuery } from '@tanstack/react-query';
import { httpClient } from '@/shared/api/http-client';
import { queryKeys } from '@/shared/api/query-keys';
import type { Order } from '../model/order-types';

async function fetchOrders(categoryId: string): Promise<Order[]> {
  const response = await httpClient.get(`/api/orders?categoryId=${categoryId}`);
  return response.data;
}

export function useOrders(categoryId: string) {
  return useQuery({
    queryKey: queryKeys.orders.list(categoryId),
    queryFn: () => fetchOrders(categoryId),
    enabled: Boolean(categoryId),
    refetchInterval: 5000,  // 5초 간격 폴링
  });
}
```

### 3-4. 금지 사항

- TanStack Query로 관리하는 데이터를 Zustand 스토어에 복사하지 않는다.
- `queryClient.getQueryData()`를 컴포넌트 외부에서 남용하지 않는다.

---

## 4. 클라이언트 전역 상태 — Zustand

### 4-1. 사용 시점

- 여러 컴포넌트가 공유하는 UI 상태 (사이드바 열림/닫힘, 선택된 항목 등)
- WebSocket 연결 상태 및 수신 데이터
- 서버와 무관한 순수 클라이언트 상태

### 4-2. 위치

```
features/{feature-name}/store/{feature-name}-store.ts
shared/state/create-store.ts                 # 스토어 팩토리
shared/state/runtime-*-store.ts             # 여러 feature가 함께 쓰는 앱 셸/워크스페이스 스토어
```

- 특정 feature 안에서만 쓰는 상태는 계속 `features/*/store/`에 둔다.
- 워킹 디렉터리 선택, 공용 터미널/캔버스 상태처럼 여러 feature가 직접 의존하는 상태만 `shared/state/`로 올린다.

### 4-3. 스토어 생성 패턴

```typescript
// features/product-catalog/store/product-editor-store.ts

import { create } from 'zustand';

interface ProductEditorState {
  // 상태
  selectedProductId: string | null;
  isEditing: boolean;

  // 액션
  selectProduct: (id: string) => void;
  clearSelection: () => void;
  setEditing: (editing: boolean) => void;
}

export const useProductEditorStore = create<ProductEditorState>((set) => ({
  selectedProductId: null,
  isEditing: false,

  selectProduct: (id) => set({ selectedProductId: id, isEditing: false }),
  clearSelection: () => set({ selectedProductId: null, isEditing: false }),
  setEditing: (editing) => set({ isEditing: editing }),
}));
```

### 4-4. Immer 미들웨어 (복잡한 중첩 상태)

```typescript
import { create } from 'zustand';
import { immer } from 'zustand/middleware/immer';

interface CatalogBoardState {
  columns: Record<string, { id: string; title: string; itemIds: string[] }>;
  items: Record<string, { id: string; title: string; status: string }>;
  moveItem: (itemId: string, fromColumn: string, toColumn: string) => void;
}

export const useCatalogBoardStore = create<CatalogBoardState>()(
  immer((set) => ({
    columns: {},
    items: {},

    moveItem: (itemId, fromColumn, toColumn) =>
      set((state) => {
        const fromIdx = state.columns[fromColumn].itemIds.indexOf(itemId);
        if (fromIdx !== -1) {
          state.columns[fromColumn].itemIds.splice(fromIdx, 1);
          state.columns[toColumn].itemIds.push(itemId);
        }
      }),
  }))
);
```

### 4-5. 셀렉터 사용 (성능 최적화)

```typescript
// 필요한 상태만 구독
const selectedProductId = useProductEditorStore((s) => s.selectedProductId);

// 파생 값 셀렉터
const hasSelection = useProductEditorStore((s) => s.selectedProductId !== null);

// 여러 값을 하나의 셀렉터로 (shallow 비교 필요)
import { useShallow } from 'zustand/react/shallow';

const { selectedProductId, isEditing } = useProductEditorStore(
  useShallow((s) => ({
    selectedProductId: s.selectedProductId,
    isEditing: s.isEditing,
  }))
);

// 전체 상태 구독 금지
const state = useProductEditorStore(); // 금지
```

### 4-6. Zustand vs React Context

| 기준 | Zustand | React Context |
|---|---|---|
| 프로젝트 사용 여부 | **사용** | 사용 안 함 |
| 리렌더링 최적화 | 셀렉터 기반 자동 최적화 | `useMemo`/`useCallback` 수동 최적화 필요 |
| 미들웨어 | Immer, persist, devtools 등 | 없음 |
| Provider 필요 여부 | 불필요 | 필수 |
| 테스트 용이성 | 스토어 직접 호출 가능 | Provider 래핑 필요 |

---

## 5. 로컬 UI 상태 — useState

### 5-1. 사용 시점

- 컴포넌트 내부에서만 사용하는 상태
- 다른 컴포넌트와 공유할 필요 없는 상태
- 모달 열림/닫힘, 토글, 입력값 등

### 5-2. 패턴

```typescript
export function OrderListPanel() {
  // 로컬 UI 상태
  const [isExpanded, setIsExpanded] = useState(false);
  const [activeTab, setActiveTab] = useState<'list' | 'grid'>('list');

  const handleTabChange = (tab: 'list' | 'grid') => {
    setActiveTab(tab);
  };

  return (
    <div>
      <button onClick={() => setIsExpanded(!isExpanded)}>
        {isExpanded ? '접기' : '펼치기'}
      </button>
      <nav>
        <button onClick={() => handleTabChange('list')}>목록</button>
        <button onClick={() => handleTabChange('grid')}>그리드</button>
      </nav>
    </div>
  );
}
```

### 5-3. useState -> Zustand 승격 기준

| 조건 | 결정 |
|---|---|
| 자식 컴포넌트에만 전달 (1~2단계) | `useState` 유지 |
| 3단계 이상 props drilling | Zustand로 승격 |
| 형제 컴포넌트가 같은 상태 필요 | Zustand로 승격 |
| 페이지 이동 후에도 상태 유지 | Zustand로 승격 |

---

## 6. URL 상태 — React Router searchParams

### 6-1. 사용 시점

- 필터 조건, 페이지 번호, 정렬 기준 등 공유 가능한 상태
- 브라우저 뒤로 가기로 복원해야 하는 상태
- URL로 공유 가능해야 하는 상태

### 6-2. 패턴

```typescript
import { useSearchParams } from 'react-router-dom';

export function ProductListPage() {
  const [searchParams, setSearchParams] = useSearchParams();

  const currentPage = Number(searchParams.get('page') ?? '1');
  const filterCategory = searchParams.get('category') ?? 'all';

  const handlePageChange = (page: number) => {
    setSearchParams((prev) => {
      prev.set('page', String(page));
      return prev;
    });
  };

  const handleCategoryFilter = (category: string) => {
    setSearchParams((prev) => {
      prev.set('category', category);
      prev.set('page', '1'); // 필터 변경 시 페이지 리셋
      return prev;
    });
  };

  return (
    <div>
      <CategoryFilter value={filterCategory} onChange={handleCategoryFilter} />
      <ProductList page={currentPage} category={filterCategory} />
      <Pagination currentPage={currentPage} onChange={handlePageChange} />
    </div>
  );
}
```

---

## 7. WebSocket 상태

### 7-1. 아키텍처

| 단계 | 구성 요소 | 역할 |
|---|---|---|
| 1 | WebSocket 서버 | 실시간 메시지 전송 |
| 2 | Zustand 스토어 | 연결 상태 관리, 메시지 파싱, 상태 업데이트 |
| 3 | 컴포넌트 | 셀렉터로 필요한 상태만 구독 |

### 7-2. 패턴

```typescript
// features/{feature-name}/store/{feature-name}-ws-store.ts

import { create } from 'zustand';

interface WsState {
  ws: WebSocket | null;
  isConnected: boolean;
  messages: string[];

  connect: (url: string) => void;
  disconnect: () => void;
}

export const useWsStore = create<WsState>((set, get) => ({
  ws: null,
  isConnected: false,
  messages: [],

  connect: (url) => {
    const ws = new WebSocket(url);

    ws.onopen = () => set({ isConnected: true });

    ws.onmessage = (event) => {
      const msg = JSON.parse(event.data);
      set((state) => ({
        messages: [...state.messages, msg.content],
      }));
    };

    ws.onclose = () => {
      set({ isConnected: false, ws: null });
      // 재연결 로직
      setTimeout(() => get().connect(url), 3000);
    };

    set({ ws });
  },

  disconnect: () => {
    get().ws?.close();
    set({ ws: null, isConnected: false });
  },
}));
```

---

## 8. 상태 관리 체크리스트

- [ ] 서버 데이터는 TanStack Query로 관리하는가?
- [ ] TanStack Query 데이터를 Zustand에 복사하지 않았는가?
- [ ] 전역 클라이언트 상태에 Zustand를 사용하는가? (React Context 아님)
- [ ] Zustand 셀렉터로 필요한 상태만 구독하는가?
- [ ] URL에 반영해야 할 상태는 `searchParams`를 사용하는가?
- [ ] 로컬 상태가 3단계 이상 drilling 되지 않는가?
- [ ] WebSocket 상태가 Zustand 스토어에서 관리되는가?
- [ ] 폼 상태는 React Hook Form으로 관리하는가?
