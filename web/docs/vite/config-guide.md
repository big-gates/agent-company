# Vite 설정 가이드

## 1. 개요

이 프로젝트는 Vite를 빌드 도구로 사용한다.

| 파일 | 역할 |
|---|---|
| `vite.config.ts` | Vite 빌드/개발 서버 설정 |
| `tsconfig.json` | TypeScript 컴파일러 옵션 |
| `tsconfig.app.json` | 앱 소스 전용 TS 설정 |
| `tsconfig.node.json` | Node.js 환경 TS 설정 (vite.config 등) |
| `package.json` | 의존성 및 스크립트 |
| `.env` / `.env.local` | 환경변수 |

---

## 2. Vite 설정

### 2-1. 기본 구조

```typescript
// vite.config.ts

import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'path';

export default defineConfig({
  plugins: [react()],

  resolve: {
    alias: {
      '@/': `${path.resolve(__dirname, 'src')}/`,
    },
  },

  server: {
    port: 5173,
    proxy: {
      '/api': {
        target: 'http://localhost:8080',
        changeOrigin: true,
      },
      '/ws': {
        target: 'ws://localhost:8080',
        ws: true,
      },
    },
  },

  build: {
    outDir: 'dist',
    sourcemap: true,
    rollupOptions: {
      output: {
        manualChunks: {
          vendor: ['react', 'react-dom'],
          router: ['react-router-dom'],
          query: ['@tanstack/react-query'],
          zustand: ['zustand'],
        },
      },
    },
  },

  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: ['./src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
  },
});
```

---

## 3. React 플러그인

### 3-1. @vitejs/plugin-react

```typescript
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [
    react({
      // Babel 기반 Fast Refresh
    }),
  ],
});
```

### 3-2. 대안: @vitejs/plugin-react-swc

SWC 기반으로 더 빠른 트랜스파일을 원하면 교체할 수 있다.

```typescript
import react from '@vitejs/plugin-react-swc';

export default defineConfig({
  plugins: [react()],
});
```

---

## 4. 경로 별칭 (@/)

### 4-1. Vite 설정

```typescript
// vite.config.ts
resolve: {
  alias: {
    '@/': `${path.resolve(__dirname, 'src')}/`,
  },
},
```

### 4-2. TypeScript 설정

```json
// tsconfig.json 또는 tsconfig.app.json
{
  "compilerOptions": {
    "baseUrl": ".",
    "paths": {
      "@/*": ["./src/*"]
    }
  }
}
```

### 4-3. 사용 예시

```typescript
// 별칭 사용
import { httpClient } from '@/shared/api/http-client';
import { OrderListPanel } from '@/features/order-management/ui/order-list-panel';
import { queryKeys } from '@/shared/api/query-keys';

// 상대 경로 (features 간 횡단 시 혼란 유발) — 금지
import { httpClient } from '../../../shared/api/http-client';
```

**규칙**: 같은 feature 모듈 내부에서는 상대 경로(`../model/types`)를 사용하고, 모듈 경계를 넘을 때는 `@/` 별칭을 사용한다.

---

## 5. 프록시 설정

### 5-1. REST API 프록시

개발 서버에서 `/api` 요청을 백엔드로 프록시한다.

```typescript
server: {
  proxy: {
    '/api': {
      target: 'http://localhost:8080',
      changeOrigin: true,
    },
  },
},
```

이 설정으로 프론트엔드 코드에서 상대 경로로 API를 호출할 수 있다:

```typescript
// 개발 시 http://localhost:5173/api/orders
// → http://localhost:8080/api/orders 으로 프록시
const response = await fetch('/api/orders?categoryId=...');
```

### 5-2. WebSocket 프록시

```typescript
server: {
  proxy: {
    '/ws': {
      target: 'ws://localhost:8080',
      ws: true,
    },
  },
},
```

### 5-3. 프로덕션 환경

프로덕션에서는 프록시가 없으므로, 환경변수로 API 기본 URL을 설정한다.

```typescript
const API_BASE = import.meta.env.VITE_API_BASE_URL ?? '';
```

---

## 6. 환경변수

### 6-1. VITE_ 접두사 규칙

Vite에서 클라이언트 코드에 노출되는 환경변수는 반드시 `VITE_` 접두사를 사용해야 한다.

```bash
# .env
VITE_API_BASE_URL=http://localhost:8080
VITE_WS_URL=ws://localhost:8080/ws/data
VITE_SENTRY_DSN=https://...
VITE_ENVIRONMENT=development
```

### 6-2. 환경변수 파일 우선순위

| 파일 | 우선순위 | Git 추적 |
|---|---|---|
| `.env` | 낮음 | O |
| `.env.local` | 높음 | X (.gitignore) |
| `.env.development` | 개발 환경 | O |
| `.env.production` | 프로덕션 환경 | O |
| `.env.development.local` | 개발 환경 (로컬) | X |

### 6-3. 타입 선언

```typescript
// src/shared/types/env.d.ts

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

### 6-4. 사용

```typescript
// 코드에서 환경변수 접근
const apiBase = import.meta.env.VITE_API_BASE_URL;
const wsUrl = import.meta.env.VITE_WS_URL;
const isDev = import.meta.env.DEV;      // Vite 내장 변수
const isProd = import.meta.env.PROD;     // Vite 내장 변수
const mode = import.meta.env.MODE;       // 'development' | 'production'
```

---

## 7. 빌드 최적화

### 7-1. 수동 청크 분리

```typescript
build: {
  rollupOptions: {
    output: {
      manualChunks: {
        vendor: ['react', 'react-dom'],
        router: ['react-router-dom'],
        query: ['@tanstack/react-query'],
        zustand: ['zustand'],
      },
    },
  },
},
```

### 7-2. 청크 분리 기준

| 청크 | 포함 라이브러리 | 이유 |
|---|---|---|
| `vendor` | react, react-dom | 거의 변경되지 않는 핵심 라이브러리 |
| `router` | react-router-dom | 라우팅 라이브러리 분리 |
| `query` | @tanstack/react-query | 서버 상태 관리 분리 |
| `zustand` | zustand | 클라이언트 상태 분리 |

### 7-3. 소스맵

```typescript
build: {
  sourcemap: true,  // 프로덕션 디버깅 및 Sentry 지원
},
```

---

## 8. 디자인 시스템 CSS

### 8-1. Material 3 토큰

`src/app/styles/material3.css`에 디자인 시스템 토큰이 CSS Custom Properties로 정의되어 있다.

```css
/* src/app/styles/material3.css */

:root {
  /* 색상 토큰 */
  --md-sys-color-primary: #6750a4;
  --md-sys-color-on-primary: #ffffff;
  --md-sys-color-surface: #fffbfe;
  --md-sys-color-on-surface: #1c1b1f;
  --md-sys-color-error: #b3261e;

  /* 타이포그래피 토큰 */
  --md-sys-typescale-body-large-size: 16px;
  --md-sys-typescale-body-large-line-height: 24px;
  --md-sys-typescale-title-large-size: 22px;

  /* 간격 토큰 */
  --md-sys-spacing-sm: 8px;
  --md-sys-spacing-md: 16px;
  --md-sys-spacing-lg: 24px;

  /* 라운딩 토큰 */
  --md-sys-shape-corner-sm: 8px;
  --md-sys-shape-corner-md: 12px;
  --md-sys-shape-corner-lg: 16px;
}
```

### 8-2. 사용

```css
.product-card {
  background: var(--md-sys-color-surface);
  color: var(--md-sys-color-on-surface);
  border-radius: var(--md-sys-shape-corner-md);
  padding: var(--md-sys-spacing-md);
}
```

---

## 9. 개발 서버 명령어

```bash
# 개발 서버 시작 (HMR 활성)
npm run dev

# 프로덕션 빌드
npm run build

# 빌드 결과물 미리보기
npm run preview

# 타입 체크
npx tsc --noEmit

# 린트
npm run lint

# 테스트
npm test
```

---

## 10. TypeScript 설정

### 10-1. tsconfig.json

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true,
    "isolatedModules": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    "baseUrl": ".",
    "paths": {
      "@/*": ["./src/*"]
    }
  },
  "include": ["src"],
  "references": [
    { "path": "./tsconfig.node.json" }
  ]
}
```

### 10-2. 핵심 옵션 설명

| 옵션 | 값 | 설명 |
|---|---|---|
| `strict` | `true` | 모든 strict 옵션 활성 |
| `moduleResolution` | `bundler` | Vite 번들러 호환 해석 |
| `jsx` | `react-jsx` | React 자동 JSX 변환 |
| `isolatedModules` | `true` | Vite의 esbuild 호환 |
| `noUnusedLocals` | `true` | 미사용 변수 에러 |
| `noUnusedParameters` | `true` | 미사용 파라미터 에러 |

---

## 11. 체크리스트

- [ ] `@/` 별칭이 Vite와 tsconfig 모두에 설정되었는가?
- [ ] 프록시가 `/api`와 `/ws` 모두 설정되었는가?
- [ ] 환경변수에 `VITE_` 접두사를 사용했는가?
- [ ] 환경변수 타입이 `env.d.ts`에 선언되었는가?
- [ ] 프로덕션 빌드 시 소스맵이 활성화되었는가?
- [ ] 수동 청크 분리가 설정되었는가?
- [ ] TypeScript strict 모드가 활성화되었는가?
