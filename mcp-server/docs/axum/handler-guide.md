# Axum 핸들러 가이드

> **적용 범위**: `adapters/inbound/http/`, `adapters/inbound/websocket/`, `application/dto/`

---

## 1. 개요

**Axum**을 HTTP/WebSocket 프레임워크로 사용한다. 핸들러는 Inbound Adapter 역할을 하며, 비즈니스 로직은 UseCase에 위임한다.

---

## 2. 핸들러 기본 구조

### 2-1. 핸들러 함수 시그니처

Axum 핸들러는 **추출기(Extractor)**를 파라미터로 받고, **`impl IntoResponse`**를 반환하는 일반 `async fn`이다.

```rust
use axum::{
    extract::{State, Path, Query, Json},
    response::IntoResponse,
    http::StatusCode,
};

/// GET /api/health
pub async fn health_check() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}
```

### 2-2. 핵심 원칙

| 원칙 | 설명 |
|---|---|
| 핸들러는 얇게 | DTO 변환 + UseCase 호출 + 응답 변환만 |
| 비즈니스 로직 금지 | 모든 로직은 `application/usecases/`에 위임 |
| 에러는 `AppError` | UseCase가 반환한 에러를 HTTP 응답으로 변환 |
| 비동기 필수 | `async fn` + `tokio` 런타임 |

---

## 3. 추출기(Extractor) 패턴

### 3-1. `State` -- 애플리케이션 상태

```rust
use std::sync::Arc;

pub struct AppState {
    pub order_repo: Arc<dyn OrderRepository>,
    pub payment: Arc<dyn PaymentGateway>,
    pub event_bus: broadcast::Sender<AppEvent>,
    pub config: AppConfig,
}

pub async fn list_orders(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<OrderSummary>>, AppError> {
    let orders = usecases::list_recent_orders(&*state.order_repo).await?;
    Ok(Json(orders))
}
```

### 3-2. `Json` -- 요청/응답 본문

```rust
use axum::extract::Json;

/// POST /api/orders
pub async fn create_order(
    State(state): State<Arc<AppState>>,
    Json(request): Json<PlaceOrderRequest>,
) -> Result<(StatusCode, Json<PlaceOrderResponse>), AppError> {
    let response = usecases::place_order(
        &*state.order_repo,
        &*state.payment,
        request,
    ).await?;

    Ok((StatusCode::CREATED, Json(response)))
}
```

### 3-3. `Path` -- 경로 파라미터

```rust
use axum::extract::Path;

/// GET /api/orders/:order_id
pub async fn get_order(
    State(state): State<Arc<AppState>>,
    Path(order_id): Path<String>,
) -> Result<Json<OrderDetailResponse>, AppError> {
    let response = usecases::get_order_detail(
        &*state.order_repo,
        &order_id,
    ).await?;

    Ok(Json(response))
}
```

### 3-4. `Query` -- 쿼리 파라미터

```rust
use axum::extract::Query;

#[derive(Deserialize)]
pub struct OrderListQuery {
    pub customer_id: Option<String>,
    pub status: Option<String>,
    pub page: Option<u32>,
}

/// GET /api/orders?customerId=c1&status=pending&page=1
pub async fn list_orders(
    State(state): State<Arc<AppState>>,
    Query(query): Query<OrderListQuery>,
) -> Result<Json<OrderListResponse>, AppError> {
    let response = usecases::list_orders(
        &*state.order_repo,
        query.customer_id.as_deref(),
        query.status.as_deref(),
        query.page.unwrap_or(1),
    ).await?;

    Ok(Json(response))
}
```

### 3-5. 여러 추출기 조합

```rust
/// 여러 추출기를 순서대로 나열한다
/// 주의: `Json`이나 `Body`처럼 본문을 소비하는 추출기는 마지막에 위치해야 한다
pub async fn update_order(
    State(state): State<Arc<AppState>>,
    Path(order_id): Path<String>,
    Json(request): Json<UpdateOrderRequest>,  // 본문 소비 -> 마지막
) -> Result<Json<OrderResponse>, AppError> {
    // ...
}
```

---

## 4. 라우터 구성

### 4-1. 기본 라우터

```rust
use axum::{Router, routing::{get, post, put, delete}};

pub fn create_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/health", get(health_check))
        .route("/api/orders", get(list_orders))
        .route("/api/orders", post(create_order))
        .route("/api/orders/{order_id}", get(get_order))
        .route("/api/orders/{order_id}", put(update_order))
        .route("/api/orders/{order_id}/cancel", post(cancel_order))
        .route("/ws/events", get(ws_handler))
        .with_state(state)
}
```

### 4-2. 라우터 분리 (모듈화)

```rust
pub fn create_router(state: Arc<AppState>) -> Router {
    Router::new()
        .merge(order_routes(state.clone()))
        .merge(product_routes(state.clone()))
        .merge(ws_routes(state))
}

fn order_routes(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/orders", get(list_orders))
        .route("/api/orders", post(create_order))
        .route("/api/orders/{order_id}", get(get_order))
        .with_state(state)
}

fn product_routes(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/products", get(list_products))
        .route("/api/products/{product_id}", get(get_product))
        .with_state(state)
}
```

---

## 5. WebSocket 핸들러

### 5-1. WebSocket 업그레이드

```rust
use axum::{
    extract::{State, WebSocketUpgrade},
    extract::ws::{Message, WebSocket},
    response::IntoResponse,
};

/// WS /ws/events
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: Arc<AppState>) {
    let mut rx = state.event_bus.subscribe();

    loop {
        tokio::select! {
            result = rx.recv() => {
                match result {
                    Ok(event) => {
                        let json = serde_json::to_string(&event).unwrap_or_default();
                        if socket.send(Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}
```

### 5-2. WebSocket 이벤트 형식

```rust
// application/dto/envelope.rs

#[derive(Serialize)]
pub struct WsEnvelope {
    #[serde(rename = "type")]
    pub event_type: String,
    pub data: serde_json::Value,
}

impl WsEnvelope {
    pub fn new(event_type: &str, data: impl Serialize) -> Self {
        Self {
            event_type: event_type.into(),
            data: serde_json::to_value(data).unwrap_or_default(),
        }
    }
}
```

---

## 6. 응답 패턴

### 6-1. 성공 응답

```rust
// 200 OK (기본)
pub async fn get_order(...) -> Result<Json<OrderResponse>, AppError> {
    let response = usecases::get_order(&state, &id).await?;
    Ok(Json(response))
}

// 201 Created
pub async fn create_order(...) -> Result<(StatusCode, Json<OrderResponse>), AppError> {
    let response = usecases::place_order(&state, req).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

// 204 No Content
pub async fn cancel_order(...) -> Result<StatusCode, AppError> {
    usecases::cancel_order(&state, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
```

---

## 7. DTO 설계

### 7-1. 요청 DTO

```rust
// application/dto/order.rs

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceOrderRequest {
    pub customer_id: String,
    pub items: Vec<OrderItemRequest>,
    #[serde(default)]
    pub coupon_code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderItemRequest {
    pub product_id: String,
    pub quantity: u32,
    pub price: f64,
}
```

### 7-2. 응답 DTO

```rust
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceOrderResponse {
    pub order_id: String,
    pub status: String,
    pub total: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount_applied: Option<f64>,
}
```

### 7-3. camelCase 변환

> 프론트엔드(TypeScript)는 camelCase를 사용하므로, `#[serde(rename_all = "camelCase")]`를 적용한다.

```rust
pub struct MyResponse {
    pub order_id: String,         // JSON: "orderId"
    pub total_amount: f64,        // JSON: "totalAmount"
    pub is_confirmed: bool,       // JSON: "isConfirmed"
}
```

---

## 8. 미들웨어

### 8-1. CORS 설정

```rust
use tower_http::cors::{CorsLayer, Any};

let cors = CorsLayer::new()
    .allow_origin(Any)
    .allow_methods(Any)
    .allow_headers(Any);

let app = Router::new()
    .merge(create_router(state))
    .layer(cors);
```

### 8-2. 요청 로깅

```rust
use tower_http::trace::TraceLayer;

let app = Router::new()
    .merge(create_router(state))
    .layer(TraceLayer::new_for_http());
```

---

## 9. DO / DON'T

### DO

```rust
// DO: 핸들러는 얇게 -- UseCase에 위임
pub async fn create_order(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PlaceOrderRequest>,
) -> Result<(StatusCode, Json<PlaceOrderResponse>), AppError> {
    let response = usecases::place_order(&*state.order_repo, &*state.payment, req).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

// DO: 응답 DTO에 camelCase 적용
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyResponse { pub order_id: String }

// DO: 본문 소비 추출기는 마지막
pub async fn handler(
    State(s): State<Arc<AppState>>,  // 먼저
    Path(id): Path<String>,          // 중간
    Json(body): Json<MyRequest>,     // 마지막
) -> Result<Json<MyResponse>, AppError> { ... }
```

### DON'T

```rust
// DON'T: 핸들러에 비즈니스 로직
pub async fn create_order(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PlaceOrderRequest>,
) -> Result<Json<PlaceOrderResponse>, AppError> {
    // 금지! 비즈니스 로직이 핸들러에 있음
    let total = req.items.iter().map(|i| i.price * i.quantity as f64).sum::<f64>();
    if total > 100000.0 {
        apply_bulk_discount(&req);
    }
    // ... UseCase로 이동해야 함
}

// DON'T: unwrap() 사용
pub async fn handler(Json(req): Json<serde_json::Value>) -> String {
    req["field"].as_str().unwrap().to_string()  // 금지! ? 또는 에러 처리 사용
}
```

---

## 10. 체크리스트

- [ ] 핸들러에 비즈니스 로직이 없는가? (UseCase에 위임)
- [ ] 본문 소비 추출기(`Json`, `Body`)가 파라미터 마지막에 위치하는가?
- [ ] 응답 DTO에 `#[serde(rename_all = "camelCase")]`가 적용되어 있는가?
- [ ] `Result<T, AppError>`를 반환하는가?
- [ ] 라우터에 새 엔드포인트가 등록되어 있는가?
- [ ] WebSocket 핸들러에 연결 종료 처리가 있는가?
- [ ] `unwrap()` / `expect()` 없이 에러를 처리하는가?
- [ ] CORS 미들웨어가 적용되어 있는가?
