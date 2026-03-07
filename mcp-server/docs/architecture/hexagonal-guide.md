# Hexagonal Architecture (Ports & Adapters) 가이드

> **적용 범위**: Rust/Axum 백엔드 전체 (`src/` 하위 모든 모듈)

---

## 1. 개요

Hexagonal Architecture(= Ports & Adapters)는 비즈니스 로직을 외부 세계와 분리하여, 기술 변경이 도메인에 영향을 주지 않도록 한다.

---

## 2. 레이어 매핑

| 레이어 | 위치 | 역할 | 의존 방향 |
|---|---|---|---|
| Domain | `domain/` | 핵심 비즈니스 모델 (Entity, Service, Policy) | 없음 (최내부) |
| Application | `application/` | UseCase, DTO, Port trait 정의 | Domain만 의존 |
| Inbound Adapter | `adapters/inbound/` | HTTP/WS 핸들러 -- 외부 요청을 UseCase로 전달 | Application, Domain 의존 |
| Outbound Adapter | `adapters/outbound/` | DB, 외부 API -- Port trait 구현체 | Application, Domain 의존 |
| Infrastructure | `infrastructure/` | 설정, 부트스트랩, 관찰성 | 모든 레이어 접근 가능 |

---

## 3. Port & Adapter 패턴

### 3-1. Inbound (Driving) Side

| 구성 요소 | 위치 | 설명 |
|---|---|---|
| Inbound Adapter | `adapters/inbound/http/` | REST API 핸들러 함수 |
| Inbound Adapter | `adapters/inbound/websocket/` | 실시간 이벤트 스트림 |
| Inbound Port | `application/usecases/` | UseCase 함수 (trait 없이 직접 호출) |

> **참고**: Inbound Port를 명시적 trait으로 정의하지 않고, UseCase 함수를 Adapter가 직접 호출하는 구조를 사용한다. Rust에서는 모듈 가시성(`pub`)으로 경계를 관리할 수 있다.

### 3-2. Outbound (Driven) Side

| 구성 요소 | 위치 | 설명 |
|---|---|---|
| Outbound Port | `application/ports/outbound.rs` | trait 정의 |
| Persistence Adapter | `adapters/outbound/persistence/` | DB/파일 저장 구현 |
| External Service Adapter | `adapters/outbound/<service>/` | 외부 API 클라이언트 구현 |

---

## 4. Outbound Port 패턴 (trait 기반)

### 4-1. Port 정의 (application 레이어)

```rust
// application/ports/outbound.rs

#[async_trait]
pub trait OrderRepository: Send + Sync {
    async fn find_by_id(&self, id: &OrderId) -> Result<Option<Order>, AppError>;
    async fn save(&self, order: &Order) -> Result<(), AppError>;
}

#[async_trait]
pub trait PaymentGateway: Send + Sync {
    async fn charge(&self, amount: Money, method: PaymentMethod) -> Result<PaymentReceipt, AppError>;
}
```

### 4-2. Adapter 구현 (adapters 레이어)

```rust
// adapters/outbound/persistence/mod.rs

pub struct PostgresOrderRepository {
    pool: PgPool,
}

#[async_trait]
impl OrderRepository for PostgresOrderRepository {
    async fn find_by_id(&self, id: &OrderId) -> Result<Option<Order>, AppError> {
        let row = sqlx::query("SELECT * FROM orders WHERE id = $1")
            .bind(id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| AppError::Io(e.to_string()))?;
        Ok(row.map(|r| Order::from_row(r)))
    }

    async fn save(&self, order: &Order) -> Result<(), AppError> {
        // 구현...
        Ok(())
    }
}
```

### 4-3. UseCase에서 Port 사용

```rust
// application/usecases/checkout.rs

pub async fn place_order(
    repo: &dyn OrderRepository,
    payment: &dyn PaymentGateway,
    request: PlaceOrderRequest,
) -> Result<OrderResponse, AppError> {
    // 1. 도메인 객체 생성
    let order = Order::create(request.items)?;

    // 2. 결제 (Outbound Port 사용)
    let receipt = payment.charge(order.total(), request.payment_method).await?;

    // 3. 저장 (Outbound Port 사용)
    repo.save(&order).await?;

    Ok(OrderResponse::from(order, receipt))
}
```

---

## 5. Inbound Adapter 패턴

### 5-1. HTTP Handler (Axum)

```rust
// adapters/inbound/http/mod.rs

/// POST /api/orders
pub async fn create_order(
    State(app_state): State<Arc<AppState>>,
    Json(request): Json<PlaceOrderRequest>,
) -> Result<(StatusCode, Json<OrderResponse>), AppError> {
    // UseCase 직접 호출 (Inbound Port trait 없이)
    let response = checkout::place_order(
        &*app_state.order_repo,
        &*app_state.payment_gateway,
        request,
    ).await?;

    Ok((StatusCode::CREATED, Json(response)))
}
```

### 5-2. WebSocket Handler

```rust
// adapters/inbound/websocket/mod.rs

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(app_state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, app_state))
}

async fn handle_socket(mut socket: WebSocket, app_state: Arc<AppState>) {
    let mut rx = app_state.event_bus.subscribe();
    while let Ok(event) = rx.recv().await {
        let msg = serde_json::to_string(&event).unwrap_or_default();
        if socket.send(Message::Text(msg)).await.is_err() {
            break;
        }
    }
}
```

---

## 6. 의존성 방향 규칙

### 6-1. 허용/금지 테이블

| From -> To | `domain` | `application` | `adapters` | `infrastructure` |
|---|---|---|---|---|
| **domain** | -- | 금지 | 금지 | 금지 |
| **application** | OK | -- | 금지 | 금지 |
| **adapters** | OK | OK | -- | 금지 |
| **infrastructure** | OK | OK | OK | -- |

### 6-2. Rust `use` 문 기준

```rust
// OK: application이 domain을 참조
use crate::domain::order::entities::Order;

// OK: adapters가 application을 참조
use crate::application::ports::outbound::OrderRepository;
use crate::application::dto::order::PlaceOrderRequest;

// 금지: domain이 application을 참조
// use crate::application::dto::order::OrderDto;

// 금지: application이 adapters를 참조
// use crate::adapters::outbound::persistence::PostgresOrderRepository;
```

### 6-3. 의존성 역전 (DIP) 적용

| 구성 요소 | 위치 | 의존 대상 |
|---|---|---|
| UseCase 함수 | `application/` | Port trait (추상) |
| Port trait | `application/ports/` | Domain 타입만 |
| Adapter | `adapters/` | Port trait 구현 + 외부 라이브러리 |

UseCase는 trait(추상)에만 의존하고, 구체 구현을 모른다.

---

## 7. DO / DON'T

### DO (올바른 패턴)

```rust
// DO: UseCase가 Port trait에 의존
pub async fn confirm_order(
    repo: &dyn OrderRepository,  // trait 참조
    order_id: &OrderId,
) -> Result<OrderConfirmed, AppError> {
    let mut order = repo.find_by_id(order_id).await?
        .ok_or(AppError::NotFound("주문을 찾을 수 없습니다".into()))?;
    let event = order.confirm()?;
    repo.save(&order).await?;
    Ok(event)
}

// DO: Domain 엔티티에 비즈니스 로직 포함
impl Order {
    pub fn confirm(&mut self) -> Result<OrderConfirmed, DomainError> {
        if self.status != OrderStatus::Pending {
            return Err(DomainError::InvalidTransition);
        }
        self.status = OrderStatus::Confirmed;
        Ok(OrderConfirmed { order_id: self.id.clone() })
    }
}
```

### DON'T (금지 패턴)

```rust
// DON'T: UseCase에서 구체 Adapter를 직접 참조
pub async fn confirm_order(
    repo: &PostgresOrderRepository,  // 구체 타입 -- 금지!
    order_id: &OrderId,
) -> Result<OrderConfirmed, AppError> { ... }

// DON'T: Domain에서 Application/Adapter 참조
// domain/order/entities.rs
use crate::application::dto::order::OrderDto;  // 금지!

// DON'T: Handler에서 비즈니스 로직 직접 구현
pub async fn handler(Json(req): Json<OrderRequest>) -> ... {
    // 금지! 비즈니스 로직이 Handler에 있음
    if req.items.iter().map(|i| i.price).sum::<f64>() > 1000.0 {
        apply_discount(&req);
    }
}
```

---

## 8. 새 기능 추가 시 절차

### 8-1. 새 Outbound Port 추가

1. `application/ports/outbound.rs`에 trait 정의
2. `adapters/outbound/`에 새 adapter 모듈 생성 및 trait impl
3. UseCase에서 `&dyn NewPort` 파라미터로 주입
4. `infrastructure/bootstrap/mod.rs`에서 adapter 인스턴스 생성 및 주입

### 8-2. 새 Inbound Adapter 추가

1. `adapters/inbound/`에 새 모듈 생성
2. Application UseCase 함수 호출
3. `infrastructure/bootstrap/mod.rs`에서 라우터에 등록

### 8-3. 새 UseCase 추가

1. `application/usecases/` 하위에 파일 생성
2. 필요한 Port trait을 파라미터로 받음
3. Domain 엔티티/서비스 사용
4. Inbound Adapter에서 호출

---

## 9. 체크리스트

- [ ] Domain 모듈이 Application/Adapter/Infrastructure를 `use`하지 않는가?
- [ ] Application이 Adapter를 직접 참조하지 않는가?
- [ ] 외부 시스템 연동은 Outbound Port trait을 통해 이루어지는가?
- [ ] HTTP Handler에 비즈니스 로직이 없는가? (UseCase에 위임)
- [ ] 새 Adapter 추가 시 기존 UseCase 코드를 수정하지 않았는가?
- [ ] DTO와 Domain Entity가 분리되어 있는가?
- [ ] `async fn`을 사용하고 블로킹 호출이 없는가?
