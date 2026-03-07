# API 설계 가이드

> **적용 범위**: `adapters/inbound/http/`, `adapters/inbound/websocket/`, `application/dto/`

---

## 1. 개요

REST API와 WebSocket을 통해 프론트엔드와 통신한다. 이 가이드는 일관된 API 설계 규칙을 정의한다.

---

## 2. REST API 설계 원칙

### 2-1. URL 패턴

```
/api/{resource}
/api/{resource}/{id}
/api/{resource}/{id}/{action}
```

| 패턴 | 예시 | 설명 |
|---|---|---|
| 리소스 목록/생성 | `GET/POST /api/orders` | 주문 목록 조회 / 생성 |
| 리소스 조회 | `GET /api/orders/{id}` | 단일 주문 조회 |
| 리소스 행위 | `POST /api/orders/{id}/cancel` | 주문 취소 |
| 리소스 업데이트 | `PUT /api/orders/{id}` | 주문 전체 업데이트 |

### 2-2. HTTP 메서드 사용

| 메서드 | 용도 | 예시 |
|---|---|---|
| `GET` | 조회 (부수효과 없음) | `GET /api/products` |
| `POST` | 생성 또는 행위 실행 | `POST /api/orders` |
| `PUT` | 전체 업데이트 | `PUT /api/orders/{id}` |
| `PATCH` | 부분 업데이트 | `PATCH /api/orders/{id}` |
| `DELETE` | 삭제 | `DELETE /api/orders/{id}` |

---

## 3. 요청 형식

### 3-1. JSON 요청 본문

```json
// POST /api/orders
{
    "customerId": "customer-123",
    "items": [
        { "productId": "p1", "quantity": 2, "price": 15000.0 }
    ],
    "couponCode": "WELCOME10"
}
```

### 3-2. 쿼리 파라미터

```
GET /api/orders?customerId=customer-123&status=pending&page=1
```

### 3-3. 경로 파라미터

```
POST /api/orders/order-456/cancel
                 ^^^^^^^^^
                 orderId
```

### 3-4. 필드 네이밍

| 규칙 | 설명 |
|---|---|
| JSON 필드 | **camelCase** (프론트엔드 TypeScript 호환) |
| URL 경로 | **kebab-case** |
| 쿼리 파라미터 | **camelCase** |

```rust
// Rust DTO에서 serde rename 적용
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceOrderRequest {
    pub customer_id: String,          // JSON: "customerId"
    pub items: Vec<OrderItemRequest>, // JSON: "items"
    pub coupon_code: Option<String>,  // JSON: "couponCode"
}
```

---

## 4. 응답 형식

### 4-1. 성공 응답

```json
// 200 OK -- 조회
{
    "orderId": "order-456",
    "status": "pending",
    "items": [
        {
            "productId": "p1",
            "quantity": 2,
            "unitPrice": 15000.0,
            "subtotal": 30000.0
        }
    ],
    "total": 30000.0
}

// 201 Created -- 생성
{
    "orderId": "order-789",
    "status": "created"
}

// 204 No Content -- 행위 (본문 없음)
```

### 4-2. 에러 응답

```json
// 4xx / 5xx
{
    "error": {
        "type": "VALIDATION_ERROR",
        "message": "customerId 필드가 누락되었습니다"
    }
}
```

### 4-3. 에러 타입 코드

| type | HTTP 코드 | 설명 |
|---|---|---|
| `VALIDATION_ERROR` | 400 | 입력 유효성 실패 |
| `DESERIALIZATION_ERROR` | 400 | JSON 파싱 실패 |
| `FORBIDDEN` | 403 | 권한 부족 |
| `NOT_FOUND` | 404 | 리소스 없음 |
| `CONFLICT` | 409 | 상태 충돌 |
| `DOMAIN_ERROR` | 422 | 도메인 규칙 위반 |
| `BUSINESS_RULE` | 422 | 비즈니스 규칙 위반 |
| `IO_ERROR` | 500 | 서버 I/O 실패 |
| `SERIALIZATION_ERROR` | 500 | 직렬화 실패 |
| `INTERNAL_ERROR` | 500 | 기타 내부 에러 |
| `EXTERNAL_SERVICE_ERROR` | 502 | 외부 서비스 실패 |
| `TIMEOUT` | 504 | 타임아웃 |

### 4-4. 선택적 필드

```rust
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderResponse {
    pub order_id: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_applied: Option<f64>,  // null이면 JSON에서 생략
}
```

---

## 5. WebSocket 메시지 형식

### 5-1. 이벤트 엔벨로프

```json
{
    "type": "order:updated",
    "data": { ... }
}
```

### 5-2. 이벤트 유형 예시

| type | 설명 | data 내용 |
|---|---|---|
| `order:created` | 주문 생성됨 | `{ orderId, customerId, total }` |
| `order:updated` | 주문 상태 변경 | `{ orderId, status }` |
| `notification` | 알림 메시지 | `{ level, message }` |

### 5-3. 이벤트 예시

```json
{
    "type": "order:updated",
    "data": {
        "orderId": "order-456",
        "status": "confirmed",
        "updatedAt": "2026-03-07T10:30:00Z"
    }
}
```

---

## 6. 상태 코드 사용 규칙

### 6-1. 성공

| 코드 | 사용처 |
|---|---|
| `200 OK` | 조회 (GET), 업데이트 (PUT/PATCH) |
| `201 Created` | 생성 (POST) |
| `204 No Content` | 행위 실행 (POST /cancel 등) |

### 6-2. 클라이언트 에러

| 코드 | 사용처 |
|---|---|
| `400 Bad Request` | JSON 파싱 실패, 필수 필드 누락 |
| `403 Forbidden` | 권한 부족 |
| `404 Not Found` | 리소스 없음 |
| `409 Conflict` | 이미 처리된 요청 |
| `422 Unprocessable Entity` | 유효한 JSON이지만 비즈니스 규칙 불만족 |

### 6-3. 서버 에러

| 코드 | 사용처 |
|---|---|
| `500 Internal Server Error` | 파일 I/O, 직렬화 실패 |
| `502 Bad Gateway` | 외부 서비스 실패 |
| `504 Gateway Timeout` | 외부 호출 타임아웃 |

---

## 7. 프론트엔드 통합

### 7-1. TypeScript 타입 동기화

Rust DTO를 변경하면 프론트엔드의 TypeScript 타입도 함께 업데이트해야 한다.

```typescript
// types/order.ts

interface PlaceOrderRequest {
    customerId: string;
    items: OrderItemRequest[];
    couponCode?: string;
}

interface OrderResponse {
    orderId: string;
    status: string;
    total: number;
    discountApplied?: number;
}
```

### 7-2. API 호출 패턴

```typescript
const API_BASE = 'http://127.0.0.1:4070';

export async function createOrder(req: PlaceOrderRequest): Promise<OrderResponse> {
    const res = await fetch(`${API_BASE}/api/orders`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(req),
    });
    if (!res.ok) {
        const error = await res.json();
        throw new Error(error.error.message);
    }
    return res.json();
}
```

### 7-3. WebSocket 연결

```typescript
const ws = new WebSocket('ws://127.0.0.1:4070/ws/events');

ws.onmessage = (event) => {
    const envelope = JSON.parse(event.data);
    switch (envelope.type) {
        case 'order:created':
            handleOrderCreated(envelope.data);
            break;
        case 'order:updated':
            handleOrderUpdated(envelope.data);
            break;
    }
};
```

---

## 8. CORS 설정

```rust
use tower_http::cors::{CorsLayer, Any};

// 개발 환경: 모든 출처 허용
let cors = CorsLayer::new()
    .allow_origin(Any)
    .allow_methods(Any)
    .allow_headers(Any);

// 프로덕션: 특정 출처만 허용
let cors = CorsLayer::new()
    .allow_origin("http://127.0.0.1:5173".parse::<HeaderValue>().unwrap())
    .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
    .allow_headers([header::CONTENT_TYPE]);
```

---

## 9. 버전 관리

현재는 URL에 버전을 포함하지 않는다 (`/api/orders/...`). 향후 호환성이 깨지는 변경 시:

```
/api/v2/orders/...
```

---

## 10. DO / DON'T

### DO

```
# DO: RESTful URL 패턴
GET  /api/orders
POST /api/orders
GET  /api/orders/{orderId}
POST /api/orders/{orderId}/cancel

# DO: camelCase JSON 필드
{ "orderId": "abc", "customerId": "c1" }

# DO: 적절한 상태 코드
201 Created (생성), 204 No Content (행위), 404 Not Found (없음)

# DO: 일관된 에러 형식
{ "error": { "type": "NOT_FOUND", "message": "..." } }
```

### DON'T

```
# DON'T: 동사 기반 URL
POST /api/createOrder       # 금지 -- POST /api/orders
GET  /api/getOrderById      # 금지 -- GET /api/orders/{id}

# DON'T: snake_case JSON 필드 (프론트엔드 불일치)
{ "order_id": "abc" }       # camelCase 사용

# DON'T: 모든 응답을 200으로
200 + { "error": true }     # 금지 -- 적절한 4xx/5xx 사용

# DON'T: 에러 형식 불일치
{ "msg": "에러" }            # 금지 -- { "error": { "type": "", "message": "" } }
{ "error": "문자열" }        # 금지 -- error는 객체
```

---

## 11. 체크리스트

- [ ] URL이 RESTful 패턴을 따르는가?
- [ ] HTTP 메서드가 적절한가? (GET=조회, POST=생성/행위)
- [ ] JSON 필드가 camelCase인가?
- [ ] 응답 상태 코드가 적절한가?
- [ ] 에러 응답이 `{ error: { type, message } }` 형식인가?
- [ ] DTO 변경 시 TypeScript 타입도 함께 업데이트했는가?
- [ ] WebSocket 이벤트가 `{ type, data }` 엔벨로프 형식인가?
- [ ] `skip_serializing_if = "Option::is_none"`으로 null 필드를 생략하는가?
- [ ] CORS 설정이 적용되어 있는가?
