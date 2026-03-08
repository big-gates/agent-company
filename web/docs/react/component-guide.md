# 컴포넌트 가이드

## 1. 기본 원칙

- **함수 컴포넌트만 사용**한다. 클래스 컴포넌트는 금지.
- 파일명은 `kebab-case.tsx`를 사용한다.
- 컴포넌트 함수명은 `PascalCase`를 사용한다.
- Props는 `interface`로 정의한다.
- `export default`보다 **named export**를 우선한다.

---

## 2. 컴포넌트 파일 구조

모든 컴포넌트 파일은 아래 순서를 따른다.

```typescript
// 1. 외부 라이브러리 import
import { useState, useCallback } from 'react';

// 2. 내부 모듈 import (@/ 별칭 사용)
import { httpClient } from '@/shared/api/http-client';
import { cn } from '@/shared/utils/cn';

// 3. 같은 feature 내부 import
import { OrderStatus } from '../model/order-status';

// 4. Props interface 정의
interface OrderListPanelProps {
  categoryId: string;
  isLoading: boolean;
  onRefresh: () => void;
  onSelect: (orderId: string) => void;
}

// 5. 컴포넌트 함수
export function OrderListPanel({
  categoryId,
  isLoading,
  onRefresh,
  onSelect,
}: OrderListPanelProps) {
  // 5-1. 훅 호출 (최상위)
  const [isExpanded, setIsExpanded] = useState(false);

  // 5-2. 이벤트 핸들러
  const handleToggle = useCallback(() => {
    setIsExpanded((prev) => !prev);
  }, []);

  // 5-3. 파생 값 계산
  const statusLabel = isLoading ? '로딩 중' : '준비됨';

  // 5-4. 조건부 early return
  if (!categoryId) {
    return <div>카테고리를 선택하세요.</div>;
  }

  // 5-5. JSX 반환
  return (
    <section className={cn('panel', isExpanded && 'panel--expanded')}>
      <h2>{statusLabel}</h2>
      <button onClick={handleToggle}>
        {isExpanded ? '접기' : '펼치기'}
      </button>
      <div>
        <button onClick={onRefresh} disabled={isLoading}>새로고침</button>
      </div>
    </section>
  );
}
```

---

## 3. Feature UI 컴포넌트

`features/{feature-name}/ui/` 디렉토리에 위치한다.

### 3-1. 위치와 명명

| 패턴 | 예시 |
|---|---|
| 도메인 주요 패널 | `features/order-management/ui/order-list-panel.tsx` |
| 도메인 리스트 | `features/product-catalog/ui/product-list.tsx` |
| 도메인 카드 | `features/user-profile/ui/user-profile-card.tsx` |
| 도메인 폼 | `features/order-management/ui/order-create-form.tsx` |
| 도메인 모달 | `features/order-management/ui/order-detail-modal.tsx` |

### 3-2. 패턴: Container + Presentational

복잡한 컴포넌트는 Container(데이터 로직)와 Presentational(순수 렌더링)로 분리할 수 있다.

```typescript
// features/product-catalog/ui/product-card.tsx
// Presentational: Props만으로 렌더링

interface ProductCardProps {
  name: string;
  price: number;
  category: string;
  imageUrl: string;
  isAvailable: boolean;
  onEdit: () => void;
  onDelete: () => void;
}

export function ProductCard({
  name,
  price,
  category,
  imageUrl,
  isAvailable,
  onEdit,
  onDelete,
}: ProductCardProps) {
  return (
    <article className="product-card">
      <header>
        <h3>{name}</h3>
        <span className={cn('badge', isAvailable && 'badge--active')}>
          {category}
        </span>
      </header>
      <p>{price.toLocaleString()}원</p>
      <footer>
        <div>
          <button onClick={onEdit}>편집</button>
          <button onClick={onDelete}>삭제</button>
        </div>
      </footer>
    </article>
  );
}
```

### 3-3. 패턴: 모달 컴포넌트

```typescript
// features/order-management/ui/order-detail-modal.tsx

interface OrderDetailModalProps {
  isOpen: boolean;
  onClose: () => void;
  orderId: string;
  content: string | null;
}

export function OrderDetailModal({
  isOpen,
  onClose,
  orderId,
  content,
}: OrderDetailModalProps) {
  if (!isOpen) return null;

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal-content" onClick={(e) => e.stopPropagation()}>
        <header className="modal-header">
          <h2>주문 상세 - {orderId}</h2>
          <button onClick={onClose} aria-label="닫기">
            &times;
          </button>
        </header>
        <div className="modal-body">
          {content ? (
            <pre>{content}</pre>
          ) : (
            <p>데이터를 불러오는 중...</p>
          )}
        </div>
      </div>
    </div>
  );
}
```

---

## 4. 공유 컴포넌트

`shared/ui/components/` 디렉토리에 위치한다. 도메인 비종속적이어야 한다.

### 4-1. PageShell 패턴

```typescript
// shared/ui/components/page-shell.tsx

interface PageShellProps {
  title: string;
  children: React.ReactNode;
  actions?: React.ReactNode;
}

export function PageShell({ title, children, actions }: PageShellProps) {
  return (
    <main className="page-shell">
      <header className="page-shell__header">
        <h1>{title}</h1>
        {actions && <div className="page-shell__actions">{actions}</div>}
      </header>
      <div className="page-shell__content">
        {children}
      </div>
    </main>
  );
}
```

### 4-2. 공유 컴포넌트 작성 기준

| 조건 | 판단 |
|---|---|
| 2개 이상 feature에서 사용 | `shared/ui/components/`에 배치 |
| 1개 feature에서만 사용 | 해당 `features/{feature-name}/ui/`에 유지 |
| 도메인 용어가 컴포넌트명에 포함 | `features/`에 유지 (예: `OrderCard`) |
| 범용 UI 요소 (Button, Modal 등) | `shared/ui/components/`에 배치 |

### 4-3. App Composition 컴포넌트

- 여러 feature를 조합하지만 어느 한 feature에도 속하지 않는 화면 조립 컴포넌트는 `app/composition/{screen-name}/`에 둔다.
- 예: 앱 레이아웃, 대시보드 조립 화면, route-level orchestration 컴포넌트
- 이 경우에도 파일명은 `kebab-case.tsx`, export는 named export를 유지한다.

---

## 5. Props 타이핑 규칙

### 5-1. interface 사용

```typescript
// 올바름: interface 사용
interface OrderCreateFormProps {
  onSubmit: (data: OrderFormData) => void;
  initialValues?: Partial<OrderFormData>;
  isLoading: boolean;
}

// 잘못됨: type alias 사용
type OrderCreateFormProps = {
  onSubmit: (data: OrderFormData) => void;
};
```

### 5-2. children 타이핑

```typescript
interface LayoutProps {
  children: React.ReactNode;
}
```

### 5-3. 이벤트 핸들러 Props

콜백 Props는 `on` 접두사를 사용한다.

```typescript
interface OrderItemProps {
  order: Order;
  onSelect: (orderId: string) => void;
  onDelete: (orderId: string) => void;
  onStatusChange: (orderId: string, status: OrderStatus) => void;
}
```

### 5-4. 선택적 Props

기본값이 있는 Props는 구조 분해에서 기본값을 설정한다.

```typescript
interface PaginationProps {
  currentPage: number;
  totalPages: number;
  pageSize?: number;
  onPageChange: (page: number) => void;
}

export function Pagination({
  currentPage,
  totalPages,
  pageSize = 20,
  onPageChange,
}: PaginationProps) {
  // ...
}
```

---

## 6. 이벤트 핸들러 네이밍

| 위치 | 접두사 | 예시 |
|---|---|---|
| 컴포넌트 내부 핸들러 | `handle` | `handleClick`, `handleSubmit`, `handleToggle` |
| Props 콜백 | `on` | `onClick`, `onSubmit`, `onToggle` |

```typescript
interface ButtonProps {
  onClick: () => void;  // Props: on 접두사
}

export function SubmitButton({ onClick }: ButtonProps) {
  const handleClick = () => {  // 내부: handle 접두사
    // 추가 로직
    onClick();
  };

  return <button onClick={handleClick}>제출</button>;
}
```

---

## 7. 조건부 렌더링

### 7-1. 삼항 연산자 (간단한 경우)

```typescript
return (
  <div>
    {isLoading ? <Spinner /> : <Content data={data} />}
  </div>
);
```

### 7-2. 논리 AND (렌더링 여부만)

```typescript
return (
  <div>
    {errorMessage && <ErrorBanner message={errorMessage} />}
  </div>
);
```

### 7-3. Early return (복잡한 조건)

```typescript
export function DataDisplay({ data, isLoading, error }: Props) {
  if (isLoading) {
    return <Spinner />;
  }

  if (error) {
    return <ErrorMessage error={error} />;
  }

  if (!data || data.length === 0) {
    return <EmptyState message="데이터가 없습니다." />;
  }

  return <DataTable data={data} />;
}
```

---

## 8. 컴포넌트 작성 체크리스트

- [ ] 파일명이 `kebab-case.tsx`인가?
- [ ] 컴포넌트 함수명이 `PascalCase`인가?
- [ ] Props를 `interface`로 정의했는가?
- [ ] named export를 사용했는가?
- [ ] 이벤트 핸들러가 `handle` 접두사를 사용하는가?
- [ ] 콜백 Props가 `on` 접두사를 사용하는가?
- [ ] 훅이 컴포넌트 최상위에서 호출되는가?
- [ ] `any` 타입을 사용하지 않았는가?
- [ ] 도메인 비종속 컴포넌트는 `shared/`에 있는가?
- [ ] 다른 feature 모듈을 직접 import하지 않았는가?
