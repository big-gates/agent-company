# 테스팅 가이드

## 1. 기본 구성

| 도구 | 역할 |
|---|---|
| Vitest | 테스트 러너 + 어설션 (Vite 통합) |
| React Testing Library | 컴포넌트 렌더링/쿼리 (`@testing-library/react`) |
| user-event | 사용자 인터랙션 시뮬레이션 (`@testing-library/user-event`) |
| jest-dom | DOM 매처 확장 (`@testing-library/jest-dom`) |
| MSW | API 모킹 (선택) (`msw`) |

---

## 2. 테스트 파일 위치

### 2-1. 원본 파일과 같은 디렉토리 (co-located)

```
features/{feature-name}/
├── ui/
│   ├── {feature-name}-panel.tsx
│   └── {feature-name}-panel.test.tsx       ← 같은 디렉토리
├── api/
│   ├── {feature-name}-api.ts
│   └── {feature-name}-api.test.ts          ← 같은 디렉토리
├── store/
│   ├── {feature-name}-store.ts
│   └── {feature-name}-store.test.ts        ← 같은 디렉토리
└── model/
    ├── {feature-name}-types.ts
    └── {feature-name}-types.test.ts        ← (필요 시)
```

### 2-2. 파일명 규칙

| 원본 파일 | 테스트 파일 |
|---|---|
| `order-list-panel.tsx` | `order-list-panel.test.tsx` |
| `order-api.ts` | `order-api.test.ts` |
| `order-filter-store.ts` | `order-filter-store.test.ts` |
| `cn.ts` | `cn.test.ts` |

**규칙**: `{원본파일명}.test.{tsx|ts}`

---

## 3. Vitest 설정

### 3-1. vite.config.ts 내 테스트 설정

```typescript
// vite.config.ts

import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    coverage: {
      provider: 'v8',
      include: ['src/**/*.{ts,tsx}'],
      exclude: ['src/**/*.test.{ts,tsx}', 'src/**/*.d.ts', 'src/test/**'],
    },
  },
});
```

### 3-2. 테스트 셋업 파일

```typescript
// src/test/setup.ts

import '@testing-library/jest-dom/vitest';
import { cleanup } from '@testing-library/react';
import { afterEach } from 'vitest';

// 각 테스트 후 자동 cleanup
afterEach(() => {
  cleanup();
});
```

---

## 4. 컴포넌트 테스트

### 4-1. 기본 렌더링 테스트

```typescript
// features/product-catalog/ui/product-card.test.tsx

import { render, screen } from '@testing-library/react';
import { describe, it, expect, vi } from 'vitest';
import { ProductCard } from './product-card';

describe('ProductCard', () => {
  const defaultProps = {
    name: '무선 키보드',
    price: 59000,
    category: 'electronics',
    imageUrl: '/images/keyboard.png',
    isAvailable: true,
    onEdit: vi.fn(),
    onDelete: vi.fn(),
  };

  it('상품 이름을 렌더링한다', () => {
    render(<ProductCard {...defaultProps} />);
    expect(screen.getByText('무선 키보드')).toBeInTheDocument();
  });

  it('카테고리와 가격을 표시한다', () => {
    render(<ProductCard {...defaultProps} />);
    expect(screen.getByText('electronics')).toBeInTheDocument();
    expect(screen.getByText('59,000원')).toBeInTheDocument();
  });
});
```

### 4-2. 사용자 인터랙션 테스트

```typescript
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, it, expect, vi } from 'vitest';
import { ProductCard } from './product-card';

describe('ProductCard 인터랙션', () => {
  it('편집 버튼 클릭 시 onEdit 콜백을 호출한다', async () => {
    const user = userEvent.setup();
    const onEdit = vi.fn();

    render(
      <ProductCard
        name="테스트 상품"
        price={10000}
        category="general"
        imageUrl="/test.png"
        isAvailable={true}
        onEdit={onEdit}
        onDelete={vi.fn()}
      />
    );

    await user.click(screen.getByRole('button', { name: /편집/ }));
    expect(onEdit).toHaveBeenCalledOnce();
  });

  it('삭제 버튼 클릭 시 onDelete 콜백을 호출한다', async () => {
    const user = userEvent.setup();
    const onDelete = vi.fn();

    render(
      <ProductCard
        name="테스트 상품"
        price={10000}
        category="general"
        imageUrl="/test.png"
        isAvailable={true}
        onEdit={vi.fn()}
        onDelete={onDelete}
      />
    );

    await user.click(screen.getByRole('button', { name: /삭제/ }));
    expect(onDelete).toHaveBeenCalledOnce();
  });
});
```

### 4-3. 조건부 렌더링 테스트

```typescript
describe('OrderDetailModal', () => {
  it('isOpen이 false이면 아무것도 렌더링하지 않는다', () => {
    const { container } = render(
      <OrderDetailModal
        isOpen={false}
        onClose={vi.fn()}
        orderId="o-1"
        content={null}
      />
    );
    expect(container).toBeEmptyDOMElement();
  });

  it('isOpen이 true이면 모달을 렌더링한다', () => {
    render(
      <OrderDetailModal
        isOpen={true}
        onClose={vi.fn()}
        orderId="o-1"
        content="주문 상세 내용"
      />
    );
    expect(screen.getByText('주문 상세 내용')).toBeInTheDocument();
  });

  it('content가 null이면 로딩 메시지를 표시한다', () => {
    render(
      <OrderDetailModal
        isOpen={true}
        onClose={vi.fn()}
        orderId="o-1"
        content={null}
      />
    );
    expect(screen.getByText(/불러오는 중/)).toBeInTheDocument();
  });
});
```

---

## 5. 훅 테스트

### 5-1. renderHook 사용

```typescript
import { renderHook, act } from '@testing-library/react';
import { describe, it, expect } from 'vitest';
import { useDebounce } from './use-debounce';

describe('useDebounce', () => {
  it('지정된 딜레이 후 값을 반환한다', async () => {
    vi.useFakeTimers();

    const { result, rerender } = renderHook(
      ({ value, delay }) => useDebounce(value, delay),
      { initialProps: { value: 'hello', delay: 500 } }
    );

    // 초기값
    expect(result.current).toBe('hello');

    // 값 변경
    rerender({ value: 'world', delay: 500 });

    // 딜레이 전에는 이전 값
    expect(result.current).toBe('hello');

    // 딜레이 후
    act(() => {
      vi.advanceTimersByTime(500);
    });

    expect(result.current).toBe('world');

    vi.useRealTimers();
  });
});
```

### 5-2. TanStack Query 훅 테스트

```typescript
import { renderHook, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { describe, it, expect, vi } from 'vitest';
import { useOrders } from './order-api';

// 래퍼 생성 헬퍼
function createWrapper() {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
    },
  });

  return function Wrapper({ children }: { children: React.ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        {children}
      </QueryClientProvider>
    );
  };
}

describe('useOrders', () => {
  it('주문 목록을 반환한다', async () => {
    // API 모킹
    vi.spyOn(global, 'fetch').mockResolvedValueOnce({
      ok: true,
      json: async () => ({
        data: [
          { id: '1', title: '주문 A', status: 'pending', totalAmount: 50000 },
        ],
      }),
    } as Response);

    const { result } = renderHook(() => useOrders('all'), {
      wrapper: createWrapper(),
    });

    await waitFor(() => {
      expect(result.current.isSuccess).toBe(true);
    });

    expect(result.current.data).toHaveLength(1);
    expect(result.current.data?.[0].title).toBe('주문 A');
  });
});
```

---

## 6. 스토어 테스트

### 6-1. Zustand 스토어 직접 테스트

```typescript
import { describe, it, expect, beforeEach } from 'vitest';
import { useProductEditorStore } from './product-editor-store';

describe('ProductEditorStore', () => {
  beforeEach(() => {
    // 매 테스트 전 스토어 리셋
    useProductEditorStore.getState().reset();
  });

  it('초기 상태가 올바르다', () => {
    const state = useProductEditorStore.getState();
    expect(state.selectedProductId).toBeNull();
    expect(state.isEditing).toBe(false);
    expect(state.isDirty).toBe(false);
  });

  it('selectProduct가 selectedProductId를 설정한다', () => {
    useProductEditorStore.getState().selectProduct('product-1');
    expect(useProductEditorStore.getState().selectedProductId).toBe('product-1');
  });

  it('selectProduct가 isEditing을 false로 리셋한다', () => {
    useProductEditorStore.getState().setEditing(true);
    useProductEditorStore.getState().selectProduct('product-1');
    expect(useProductEditorStore.getState().isEditing).toBe(false);
  });

  it('clearSelection이 모든 상태를 초기화한다', () => {
    useProductEditorStore.getState().selectProduct('product-1');
    useProductEditorStore.getState().setEditing(true);
    useProductEditorStore.getState().setDirty(true);

    useProductEditorStore.getState().clearSelection();

    const state = useProductEditorStore.getState();
    expect(state.selectedProductId).toBeNull();
    expect(state.isEditing).toBe(false);
    expect(state.isDirty).toBe(false);
  });
});
```

---

## 7. 테스트 네이밍 규칙

### 7-1. describe 블록

```typescript
// feature/도메인 단위
describe('ProductCard', () => { ... });
describe('OrderFilterStore', () => { ... });
describe('useOrders', () => { ... });
```

### 7-2. it/test 문구

한국어로 **기대 동작을 명확하게** 기술한다.

```typescript
// 명확한 기술
it('상품 이름을 렌더링한다', () => { ... });
it('편집 버튼 클릭 시 onEdit 콜백을 호출한다', () => { ... });
it('isOpen이 false이면 아무것도 렌더링하지 않는다', () => { ... });
it('초기 상태가 올바르다', () => { ... });

// 모호한 기술 (금지)
it('works correctly', () => { ... });
it('handles click', () => { ... });
it('renders', () => { ... });
```

---

## 8. 쿼리 우선순위

React Testing Library의 쿼리 우선순위를 따른다.

| 우선순위 | 쿼리 | 용도 |
|---|---|---|
| 1 (최우선) | `getByRole` | 접근성 역할 기반 |
| 2 | `getByLabelText` | 폼 요소 |
| 3 | `getByPlaceholderText` | 입력 필드 |
| 4 | `getByText` | 텍스트 콘텐츠 |
| 5 | `getByDisplayValue` | 입력 현재 값 |
| 6 | `getByAltText` | 이미지 |
| 7 | `getByTitle` | title 속성 |
| 8 (최후) | `getByTestId` | data-testid (최후 수단) |

```typescript
// 우선순위 높은 쿼리 사용
screen.getByRole('button', { name: /편집/ });
screen.getByRole('heading', { name: /주문 관리/ });
screen.getByLabelText('이름');

// 불필요한 testId 사용 (금지)
screen.getByTestId('edit-button');
```

---

## 9. 모킹 패턴

### 9-1. 함수 모킹

```typescript
import { vi } from 'vitest';

const mockCallback = vi.fn();
const mockFetch = vi.fn().mockResolvedValue({ ok: true, json: async () => ({}) });
```

### 9-2. 모듈 모킹

```typescript
vi.mock('@/shared/api/http-client', () => ({
  httpClient: {
    get: vi.fn(),
    post: vi.fn(),
  },
}));
```

### 9-3. 타이머 모킹

```typescript
vi.useFakeTimers();
// 테스트 실행
vi.advanceTimersByTime(3000);
vi.useRealTimers();
```

---

## 10. 실행 명령어

```bash
# 전체 테스트 실행
npm test

# 감시 모드
npm run test:watch

# 특정 파일만 실행
npx vitest run src/features/product-catalog/ui/product-card.test.tsx

# 커버리지
npm run test:coverage
```

---

## 11. 체크리스트

- [ ] 테스트 파일이 원본 파일과 같은 디렉토리에 있는가?
- [ ] 파일명이 `*.test.tsx` 또는 `*.test.ts`인가?
- [ ] `describe`가 테스트 대상을 명확히 기술하는가?
- [ ] `it` 문구가 한국어로 기대 동작을 기술하는가?
- [ ] React Testing Library 쿼리 우선순위를 따르는가?
- [ ] `userEvent`를 사용하여 인터랙션을 시뮬레이션하는가?
- [ ] 각 테스트 후 상태가 정리되는가? (cleanup, store reset)
- [ ] 불필요한 `data-testid`를 사용하지 않았는가?
