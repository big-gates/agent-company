# Zustand 스토어 가이드

## 1. 개요

이 프로젝트는 Zustand를 사용하여 클라이언트 전역 상태를 관리한다. React Context는 사용하지 않는다.

| 역할 | 위치 |
|---|---|
| 스토어 팩토리 | `src/shared/state/create-store.ts` |
| Feature 스토어 | `src/features/*/store/*-store.ts` |
| Cross-feature 전역 스토어 | `src/shared/state/*-store.ts` |
| 스토어 프로바이더 (필요 시) | `src/app/providers/store-provider.tsx` |

### 사용 범위

| 상태 유형 | Zustand 사용 여부 |
|---|---|
| UI 전역 상태 (사이드바, 선택 상태) | O |
| WebSocket 연결 및 메시지 상태 | O |
| 에디터/터미널 상태 | O |
| 여러 feature가 공유하는 워크스페이스/앱 셸 상태 | O (`shared/state/`) |
| 서버 데이터 캐시 | X (TanStack Query 사용) |
| 폼 입력 상태 | X (React Hook Form 사용) |
| 로컬 컴포넌트 상태 | X (useState 사용) |

---

## 2. 스토어 생성

### 2-1. 기본 스토어

```typescript
// features/product-catalog/store/product-editor-store.ts

import { create } from 'zustand';

interface ProductEditorState {
  // === 상태 ===
  selectedProductId: string | null;
  isEditing: boolean;
  isDirty: boolean;

  // === 액션 ===
  selectProduct: (id: string) => void;
  clearSelection: () => void;
  setEditing: (editing: boolean) => void;
  setDirty: (dirty: boolean) => void;
  reset: () => void;
}

const initialState = {
  selectedProductId: null,
  isEditing: false,
  isDirty: false,
};

export const useProductEditorStore = create<ProductEditorState>((set) => ({
  ...initialState,

  selectProduct: (id) => set({ selectedProductId: id, isEditing: false, isDirty: false }),
  clearSelection: () => set({ selectedProductId: null, isEditing: false, isDirty: false }),
  setEditing: (editing) => set({ isEditing: editing }),
  setDirty: (dirty) => set({ isDirty: dirty }),
  reset: () => set(initialState),
}));
```

### 2-2. 스토어 팩토리 유틸리티

```typescript
// shared/state/create-store.ts

import { create, type StateCreator } from 'zustand';
import { devtools } from 'zustand/middleware';

export function createStore<T>(
  name: string,
  initializer: StateCreator<T, [['zustand/devtools', never]]>
) {
  return create<T>()(
    devtools(initializer, { name })
  );
}
```

사용 예시:

```typescript
import { createStore } from '@/shared/state/create-store';

export const useCatalogStore = createStore<CatalogState>(
  'catalog',
  (set) => ({
    columns: {},
    items: {},
    moveItem: (itemId, from, to) => set((state) => {
      // ...
    }),
  })
);
```

---

## 3. Immer 미들웨어

중첩된 객체 상태를 안전하게 업데이트할 때 Immer 미들웨어를 사용한다.

### 3-1. 설정

```typescript
// features/product-catalog/store/catalog-board-store.ts

import { create } from 'zustand';
import { immer } from 'zustand/middleware/immer';

interface Column {
  id: string;
  title: string;
  itemIds: string[];
}

interface Item {
  id: string;
  title: string;
  description: string;
  status: string;
}

interface CatalogBoardState {
  columns: Record<string, Column>;
  items: Record<string, Item>;

  addItem: (columnId: string, item: Item) => void;
  moveItem: (itemId: string, fromColumn: string, toColumn: string, newIndex: number) => void;
  updateItem: (itemId: string, updates: Partial<Item>) => void;
  removeItem: (itemId: string, columnId: string) => void;
}

export const useCatalogBoardStore = create<CatalogBoardState>()(
  immer((set) => ({
    columns: {},
    items: {},

    addItem: (columnId, item) =>
      set((state) => {
        state.items[item.id] = item;
        state.columns[columnId].itemIds.push(item.id);
      }),

    moveItem: (itemId, fromColumn, toColumn, newIndex) =>
      set((state) => {
        // 원본 컬럼에서 제거
        const fromIds = state.columns[fromColumn].itemIds;
        const idx = fromIds.indexOf(itemId);
        if (idx !== -1) {
          fromIds.splice(idx, 1);
        }
        // 대상 컬럼에 삽입
        state.columns[toColumn].itemIds.splice(newIndex, 0, itemId);
      }),

    updateItem: (itemId, updates) =>
      set((state) => {
        Object.assign(state.items[itemId], updates);
      }),

    removeItem: (itemId, columnId) =>
      set((state) => {
        const ids = state.columns[columnId].itemIds;
        const idx = ids.indexOf(itemId);
        if (idx !== -1) ids.splice(idx, 1);
        delete state.items[itemId];
      }),
  }))
);
```

### 3-2. Immer 사용 기준

| 조건 | Immer 사용 |
|---|---|
| 단순 플랫 상태 (boolean, string) | 불필요 — 스프레드 연산자 충분 |
| 1단계 중첩 객체 | 선택적 |
| 2단계 이상 중첩 또는 배열 내 객체 수정 | 권장 |
| Record/Map 형태 + splice/delete | 강력 권장 |

---

## 4. 셀렉터 패턴

### 4-1. 단일 값 셀렉터

```typescript
// 단일 값 선택 — 해당 값 변경 시에만 리렌더링
const isLoading = useOrderFilterStore((s) => s.isLoading);
const selectedCategory = useOrderFilterStore((s) => s.selectedCategory);
```

### 4-2. 파생 값 셀렉터

```typescript
// 파생 값 선택
const hasSelection = useProductEditorStore((s) => s.selectedProductId !== null);
const itemCount = useCatalogStore((s) => Object.keys(s.items).length);
```

### 4-3. 다중 값 셀렉터 (useShallow)

```typescript
import { useShallow } from 'zustand/react/shallow';

// 여러 값을 한 번에 선택 (shallow 비교로 불필요한 리렌더링 방지)
const { selectedProductId, isEditing, isDirty } = useProductEditorStore(
  useShallow((s) => ({
    selectedProductId: s.selectedProductId,
    isEditing: s.isEditing,
    isDirty: s.isDirty,
  }))
);
```

### 4-4. 액션 전용 셀렉터

```typescript
// 액션만 선택 — 절대 리렌더링을 유발하지 않음 (함수 참조는 안정적)
const selectProduct = useProductEditorStore((s) => s.selectProduct);
const clearSelection = useProductEditorStore((s) => s.clearSelection);
```

### 4-5. 금지: 전체 상태 구독

```typescript
// 금지: 전체 상태 구독 — 어떤 상태든 변경되면 리렌더링
const state = useProductEditorStore();
```

---

## 5. 스토어 구성 패턴

### 5-1. 상태와 액션 분리 구조

```typescript
interface OrderFilterState {
  // --- 상태 (데이터) ---
  selectedCategory: string | null;
  searchQuery: string;
  sortBy: string;
  isLoading: boolean;

  // --- 액션 (상태 변경 함수) ---
  setCategory: (category: string | null) => void;
  setSearchQuery: (query: string) => void;
  setSortBy: (sort: string) => void;
  setLoading: (loading: boolean) => void;
  reset: () => void;
}
```

### 5-2. 초기 상태 상수 분리

```typescript
const INITIAL_STATE = {
  selectedCategory: null,
  searchQuery: '',
  sortBy: 'createdAt',
  isLoading: false,
} as const;

export const useOrderFilterStore = create<OrderFilterState>((set) => ({
  // 초기값 스프레드
  ...INITIAL_STATE,

  // 액션
  setCategory: (category) => set({ selectedCategory: category }),
  setSearchQuery: (query) => set({ searchQuery: query }),
  setSortBy: (sort) => set({ sortBy: sort }),
  setLoading: (loading) => set({ isLoading: loading }),
  reset: () => set(INITIAL_STATE),
}));
```

---

## 6. WebSocket 상태 관리

### 6-1. 패턴

WebSocket 연결과 메시지 처리를 Zustand 스토어에서 관리한다.

```typescript
// features/{feature-name}/store/{feature-name}-ws-store.ts

import { create } from 'zustand';

interface WsMessage {
  type: string;
  payload: unknown;
}

interface LiveDataState {
  // 연결 상태
  ws: WebSocket | null;
  isConnected: boolean;

  // 수신 데이터
  data: Record<string, unknown> | null;
  messages: string[];

  // 액션
  connect: (url: string) => void;
  disconnect: () => void;
  clearMessages: () => void;
}

const RECONNECT_DELAY = 3000;

export const useLiveDataStore = create<LiveDataState>((set, get) => ({
  ws: null,
  isConnected: false,
  data: null,
  messages: [],

  connect: (url) => {
    // 기존 연결이 있으면 닫기
    const existing = get().ws;
    if (existing) existing.close();

    const ws = new WebSocket(url);

    ws.onopen = () => set({ isConnected: true });

    ws.onmessage = (event) => {
      const msg: WsMessage = JSON.parse(event.data);

      switch (msg.type) {
        case 'data:snapshot':
          set({ data: msg.payload as Record<string, unknown> });
          break;
        case 'data:update':
          set((s) => ({
            messages: [
              ...s.messages,
              (msg.payload as { content: string }).content,
            ],
          }));
          break;
      }
    };

    ws.onclose = () => {
      set({ isConnected: false, ws: null });
      // 자동 재연결
      setTimeout(() => {
        if (!get().ws) get().connect(url);
      }, RECONNECT_DELAY);
    };

    ws.onerror = () => ws.close();

    set({ ws });
  },

  disconnect: () => {
    const { ws } = get();
    if (ws) {
      ws.close();
      set({ ws: null, isConnected: false });
    }
  },

  clearMessages: () => set({ messages: [] }),
}));
```

### 6-2. 컴포넌트 연동

```typescript
import { useEffect } from 'react';
import { useLiveDataStore } from '../store/{feature-name}-ws-store';

export function LiveDataTerminal() {
  const connect = useLiveDataStore((s) => s.connect);
  const disconnect = useLiveDataStore((s) => s.disconnect);
  const isConnected = useLiveDataStore((s) => s.isConnected);
  const messages = useLiveDataStore((s) => s.messages);

  useEffect(() => {
    connect('ws://localhost:8080/ws/data');
    return () => disconnect();
  }, [connect, disconnect]);

  return (
    <div className="terminal">
      <div className="terminal-header">
        <span className={isConnected ? 'status-connected' : 'status-disconnected'}>
          {isConnected ? '연결됨' : '연결 끊김'}
        </span>
      </div>
      <div className="terminal-body">
        {messages.map((msg, i) => (
          <pre key={i}>{msg}</pre>
        ))}
      </div>
    </div>
  );
}
```

---

## 7. 스토어 간 통신

### 7-1. subscribe를 이용한 반응형 동기화

서로 다른 feature의 스토어 간 데이터 동기화가 필요한 경우, `subscribe()`를 사용한다.

```typescript
// 앱 초기화 시 (예: store-provider.tsx)

import { useOrderFilterStore } from '@/features/order-management/store/order-filter-store';
import { useProductEditorStore } from '@/features/product-catalog/store/product-editor-store';

// 카테고리 필터가 변경되면 상품 에디터 선택 초기화
useOrderFilterStore.subscribe(
  (state) => state.selectedCategory,
  (selectedCategory) => {
    if (selectedCategory) {
      useProductEditorStore.getState().clearSelection();
    }
  }
);
```

### 7-2. getState()로 외부 접근

```typescript
// 비-React 코드 (유틸리티, API 인터셉터 등)에서 스토어 접근
const currentData = useLiveDataStore.getState().data;
```

---

## 8. Devtools 미들웨어

개발 환경에서 스토어 상태를 Redux DevTools로 확인할 수 있다.

```typescript
import { create } from 'zustand';
import { devtools } from 'zustand/middleware';

export const useOrderFilterStore = create<OrderFilterState>()(
  devtools(
    (set) => ({
      // 스토어 정의
    }),
    { name: 'OrderFilter' }  // DevTools에 표시될 이름
  )
);
```

---

## 9. 테스트

### 9-1. 스토어 직접 테스트

```typescript
import { useProductEditorStore } from './product-editor-store';

describe('ProductEditorStore', () => {
  beforeEach(() => {
    useProductEditorStore.getState().reset();
  });

  it('상품 선택 시 selectedProductId가 설정된다', () => {
    useProductEditorStore.getState().selectProduct('product-1');
    expect(useProductEditorStore.getState().selectedProductId).toBe('product-1');
  });

  it('선택 초기화 시 모든 상태가 리셋된다', () => {
    useProductEditorStore.getState().selectProduct('product-1');
    useProductEditorStore.getState().setEditing(true);
    useProductEditorStore.getState().clearSelection();

    const state = useProductEditorStore.getState();
    expect(state.selectedProductId).toBeNull();
    expect(state.isEditing).toBe(false);
  });
});
```

---

## 10. 체크리스트

- [ ] 스토어가 `features/*/store/`에 위치하는가?
- [ ] 상태와 액션이 명확히 구분되는가?
- [ ] 초기 상태가 상수로 분리되어 reset에 재사용되는가?
- [ ] 셀렉터로 필요한 상태만 구독하는가?
- [ ] 전체 상태를 구독하지 않는가?
- [ ] 중첩 상태에 Immer를 사용하는가?
- [ ] WebSocket 스토어에 재연결 로직이 있는가?
- [ ] Devtools 미들웨어가 설정되었는가?
- [ ] 서버 데이터를 Zustand에 복사하지 않았는가? (TanStack Query 사용)
