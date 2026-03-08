# 라우팅 가이드

## 1. 기본 구조

이 프로젝트는 React Router의 `createBrowserRouter`를 사용한다.

### 라우팅 관련 파일 위치

| 파일 | 역할 |
|---|---|
| `src/app/providers/router.tsx` | 라우터 인스턴스 생성 (`createBrowserRouter`) |
| `src/app/routes/*.tsx` | 라우트 정의 (레이아웃, 페이지 매핑) |
| `src/features/*/routes/*-page.tsx` | 기능별 페이지 컴포넌트 |

---

## 2. 라우터 설정

### 2-1. 라우터 프로바이더

```typescript
// src/app/providers/router.tsx

import { createBrowserRouter, RouterProvider } from 'react-router-dom';
import { RootLayout } from '../routes/root';
import { HomePage } from '../routes/home';
import { OrdersPage } from '../routes/orders';
import { ProductsPage } from '../routes/products';
import { UsersPage } from '../routes/users';

const router = createBrowserRouter([
  {
    path: '/',
    element: <RootLayout />,
    children: [
      {
        index: true,
        element: <HomePage />,
      },
      {
        path: 'home',
        element: <HomePage />,
      },
      {
        path: 'orders',
        element: <OrdersPage />,
      },
      {
        path: 'products',
        element: <ProductsPage />,
      },
      {
        path: 'users',
        element: <UsersPage />,
      },
    ],
  },
]);

export function AppRouter() {
  return <RouterProvider router={router} />;
}
```

---

## 3. 라우트 정의 패턴

### 3-1. 루트 레이아웃

`src/app/routes/root.tsx`는 모든 페이지에 공통으로 적용되는 레이아웃을 정의한다.

```typescript
// src/app/routes/root.tsx

import { Outlet } from 'react-router-dom';

export function RootLayout() {
  return (
    <div className="app-layout">
      <nav className="app-nav">
        {/* 네비게이션 */}
      </nav>
      <main className="app-main">
        <Outlet />
      </main>
    </div>
  );
}
```

### 3-2. 페이지 라우트

`src/app/routes/` 파일은 feature 페이지 컴포넌트 또는 app-layer composition 화면을 import하여 렌더링한다.

```typescript
// src/app/routes/orders.tsx

import { OrderListPage } from '@/features/order-management/routes/order-list-page';

export function OrdersPage() {
  return <OrderListPage />;
}
```

cross-feature 조합 화면은 `app/composition/`에서 조립하고 route 파일은 얇게 유지한다.

```typescript
// src/app/routes/dashboard.tsx
export {
  dashboardLoader,
  DashboardPage,
} from '@/app/composition/dashboard/dashboard-page';
```

### 3-3. Feature 페이지 컴포넌트

실제 페이지 로직은 `features/{feature-name}/routes/`에 위치한다.

```typescript
// src/features/order-management/routes/order-list-page.tsx

import { usePageTitle } from '@/shared/ui/hooks/use-page-title';
import { PageShell } from '@/shared/ui/components/page-shell';
import { OrderListPanel } from '../ui/order-list-panel';
import { useOrders } from '../api/order-api';

export function OrderListPage() {
  usePageTitle('주문 관리');

  const { data: orders, isLoading } = useOrders('all');

  if (isLoading) {
    return <PageShell title="주문 관리"><p>로딩 중...</p></PageShell>;
  }

  return (
    <PageShell title="주문 관리">
      <div className="order-grid">
        {orders?.map((order) => (
          <OrderListPanel key={order.id} {...order} />
        ))}
      </div>
    </PageShell>
  );
}
```

---

## 4. 라우트 맵 패턴

| 경로 | 라우트 파일 | Feature 페이지 | 설명 |
|---|---|---|---|
| `/` | `root.tsx` (index) | `home.tsx` | 메인 홈 페이지 |
| `/home` | `home.tsx` | 홈 페이지 | 개요 페이지 |
| `/{feature}` | `{feature}.tsx` | `{feature}-page.tsx` | 기능별 페이지 |
| `/{feature}/:id` | `{feature}.tsx` | `{feature}-detail-page.tsx` | 상세 페이지 |

---

## 5. 네비게이션

### 5-1. Link 컴포넌트

```typescript
import { Link } from 'react-router-dom';

function Navigation() {
  return (
    <nav>
      <Link to="/home">홈</Link>
      <Link to="/orders">주문</Link>
      <Link to="/products">상품</Link>
      <Link to="/users">사용자</Link>
    </nav>
  );
}
```

### 5-2. 프로그래밍 방식 네비게이션

```typescript
import { useNavigate } from 'react-router-dom';

function OrderCreateForm() {
  const navigate = useNavigate();

  const handleSuccess = () => {
    navigate('/orders');
  };

  return <form>{/* ... */}</form>;
}
```

### 5-3. 활성 링크 스타일링

```typescript
import { NavLink } from 'react-router-dom';

function Navigation() {
  return (
    <nav>
      <NavLink
        to="/orders"
        className={({ isActive }) => isActive ? 'nav-link active' : 'nav-link'}
      >
        주문
      </NavLink>
    </nav>
  );
}
```

---

## 6. URL 파라미터와 검색 파라미터

### 6-1. URL 파라미터 (동적 세그먼트)

```typescript
// 라우트 정의
{
  path: 'orders/:orderId',
  element: <OrderDetailPage />,
}

// 컴포넌트에서 사용
import { useParams } from 'react-router-dom';

function OrderDetailPage() {
  const { orderId } = useParams<{ orderId: string }>();
  // ...
}
```

### 6-2. 검색 파라미터 (필터, 페이지네이션)

```typescript
import { useSearchParams } from 'react-router-dom';

function ProductListPage() {
  const [searchParams, setSearchParams] = useSearchParams();

  const page = Number(searchParams.get('page') ?? '1');
  const category = searchParams.get('category') ?? 'all';

  const handleFilterChange = (newCategory: string) => {
    setSearchParams({ category: newCategory, page: '1' });
  };

  // ...
}
```

---

## 7. 라우트 추가 절차

새 페이지를 추가할 때 아래 순서를 따른다.

### 체크리스트

1. [ ] `src/features/{feature-name}/routes/{feature-name}-page.tsx` 생성
2. [ ] `src/app/routes/{name}.tsx` 라우트 파일 생성
3. [ ] `src/app/providers/router.tsx`에 라우트 등록
4. [ ] 네비게이션에 링크 추가 (필요 시)
5. [ ] `usePageTitle` 훅으로 페이지 타이틀 설정

### 예시: 새 "설정" 페이지 추가

```typescript
// 1. Feature 페이지 컴포넌트
// src/features/settings/routes/settings-page.tsx
import { usePageTitle } from '@/shared/ui/hooks/use-page-title';
import { PageShell } from '@/shared/ui/components/page-shell';

export function SettingsPage() {
  usePageTitle('설정');
  return (
    <PageShell title="설정">
      <p>설정 내용</p>
    </PageShell>
  );
}

// 2. 라우트 파일
// src/app/routes/settings.tsx
import { SettingsPage } from '@/features/settings/routes/settings-page';
export function SettingsRoute() {
  return <SettingsPage />;
}

// 3. 라우터에 등록
// src/app/providers/router.tsx
{
  path: 'settings',
  element: <SettingsRoute />,
}
```

---

## 8. 에러 바운더리와 404 처리

### 8-1. 라우트 에러 바운더리

```typescript
// src/app/routes/root.tsx

import { useRouteError } from 'react-router-dom';

export function RootErrorBoundary() {
  const error = useRouteError();

  return (
    <div className="error-page">
      <h1>오류가 발생했습니다</h1>
      <p>{error instanceof Error ? error.message : '알 수 없는 오류'}</p>
    </div>
  );
}
```

### 8-2. 404 페이지

```typescript
// 라우터 설정에 catch-all 라우트 추가
{
  path: '*',
  element: <NotFoundPage />,
}
```

---

## 9. 라우트 상수 관리

라우트 경로를 상수로 관리하여 타이핑 오류를 방지한다.

```typescript
// src/shared/constants/routes.ts

export const ROUTES = {
  HOME: '/home',
  ORDERS: '/orders',
  PRODUCTS: '/products',
  USERS: '/users',
  SETTINGS: '/settings',
} as const;
```

```typescript
// 사용
import { ROUTES } from '@/shared/constants/routes';
import { Link } from 'react-router-dom';

<Link to={ROUTES.ORDERS}>주문</Link>
```
