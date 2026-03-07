# UseCase (Application Service) 가이드

> **적용 범위**: `src/application/usecases/` 전체

---

## 1. 개요

UseCase(Application Service)는 도메인 로직을 조율하여 하나의 비즈니스 기능을 완수하는 함수/모듈이다. UseCase 자체에는 비즈니스 규칙이 없으며, Domain 객체에 위임한다.

---

## 2. UseCase 패턴

### 2-1. 기본 구조

UseCase는 다음 단계를 따른다:

1. **입력 검증** -- DTO 또는 파라미터 유효성 확인
2. **상태 조회** -- Outbound Port를 통해 현재 상태 로드
3. **도메인 로직 실행** -- Domain Entity/Service에 위임
4. **결과 저장** -- Outbound Port를 통해 저장
5. **응답 반환** -- 결과를 DTO로 변환하여 반환

```rust
use crate::domain::order::entities::{Order, OrderId, OrderStatus};
use crate::domain::order::services;
use crate::application::ports::outbound::OrderRepository;
use crate::application::dto::order::{ConfirmOrderRequest, ConfirmOrderResponse};
use crate::application::errors::AppError;

/// 주문 확정 UseCase
pub async fn confirm_order(
    repo: &dyn OrderRepository,
    order_id: &str,
) -> Result<ConfirmOrderResponse, AppError> {
    // 1. 입력 검증
    let id = OrderId::new(order_id)
        .map_err(|e| AppError::Validation(e.to_string()))?;

    // 2. 현재 상태 로드
    let mut order = repo.find_by_id(&id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("주문 {}을 찾을 수 없습니다", order_id)))?;

    // 3. 도메인 로직 -- Domain Entity에 위임
    let event = order.confirm()
        .map_err(|e| AppError::DomainError(e.to_string()))?;

    // 4. 결과 저장
    repo.save(&order).await?;

    // 5. 응답 반환
    Ok(ConfirmOrderResponse {
        order_id: order.id().as_str().to_string(),
        status: order.status().as_str().to_string(),
    })
}
```

### 2-2. 비동기 UseCase (tokio 패턴)

```rust
/// 주문 생성 UseCase -- 여러 비동기 작업을 조율한다
pub async fn place_order(
    repo: &dyn OrderRepository,
    payment: &dyn PaymentGateway,
    event_bus: &broadcast::Sender<OrderEvent>,
    request: PlaceOrderRequest,
) -> Result<PlaceOrderResponse, AppError> {
    // 1. 도메인 객체 생성
    let items = request.items.into_iter()
        .map(|i| OrderItem::new(i.product_id.into(), i.quantity, Money::new(i.price, Currency::KRW).unwrap()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let order = Order::create(request.customer_id.into(), items)
        .map_err(|e| AppError::DomainError(e.to_string()))?;

    // 2. 결제 (Outbound Port 사용)
    let receipt = payment.charge(order.total(), request.payment_method).await?;

    // 3. 저장 (Outbound Port 사용)
    repo.save(&order).await?;

    // 4. 이벤트 발행
    let _ = event_bus.send(OrderEvent::OrderCreated {
        order_id: order.id().clone(),
        customer_id: order.customer_id().clone(),
        total: order.total(),
    });

    Ok(PlaceOrderResponse {
        order_id: order.id().as_str().to_string(),
        status: "created".to_string(),
    })
}
```

---

## 3. Command / Query 분리

### 3-1. Command (상태 변경)

```rust
/// Command: 주문을 취소한다
pub async fn cancel_order(
    repo: &dyn OrderRepository,
    order_id: &str,
    reason: &str,
) -> Result<(), AppError> {
    let id = OrderId::new(order_id)
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let mut order = repo.find_by_id(&id).await?
        .ok_or(AppError::NotFound("주문 없음".into()))?;

    order.cancel(reason.to_string())
        .map_err(|e| AppError::DomainError(e.to_string()))?;

    repo.save(&order).await?;
    Ok(())
}
```

### 3-2. Query (읽기 전용)

```rust
/// Query: 주문 상세를 조회한다
pub async fn get_order_detail(
    repo: &dyn OrderRepository,
    order_id: &str,
) -> Result<OrderDetailResponse, AppError> {
    let id = OrderId::new(order_id)
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let order = repo.find_by_id(&id).await?
        .ok_or(AppError::NotFound("주문 없음".into()))?;

    Ok(OrderDetailResponse {
        order_id: order.id().as_str().to_string(),
        status: order.status().as_str().to_string(),
        items: order.items().iter().map(|i| ItemDto::from(i)).collect(),
        total: order.total().amount(),
    })
}

/// Query: 고객의 주문 목록을 조회한다
pub async fn list_orders_by_customer(
    repo: &dyn OrderRepository,
    customer_id: &str,
) -> Result<Vec<OrderSummaryResponse>, AppError> {
    let cid = CustomerId::new(customer_id)
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let orders = repo.find_by_customer(&cid).await?;
    Ok(orders.into_iter().map(OrderSummaryResponse::from).collect())
}
```

---

## 4. Port 사용 패턴

### 4-1. Outbound Port 주입

```rust
// UseCase 함수는 Port trait을 파라미터로 받는다
pub async fn ship_order(
    repo: &dyn OrderRepository,           // 포트 trait 참조
    shipping: &dyn ShippingService,       // 포트 trait 참조
    order_id: &OrderId,
) -> Result<ShipmentInfo, AppError> {
    let mut order = repo.find_by_id(order_id).await?
        .ok_or(AppError::NotFound("주문 없음".into()))?;

    let tracking = shipping.create_shipment(&order).await?;
    order.mark_shipped(tracking.clone())?;
    repo.save(&order).await?;

    Ok(ShipmentInfo { tracking_number: tracking })
}
```

### 4-2. 여러 Port 조합

```rust
pub async fn process_refund(
    repo: &dyn OrderRepository,
    payment: &dyn PaymentGateway,
    notification: &dyn NotificationService,
    order_id: &OrderId,
) -> Result<RefundResult, AppError> {
    // 1. 주문 로드 (repo)
    let mut order = repo.find_by_id(order_id).await?
        .ok_or(AppError::NotFound("주문 없음".into()))?;

    // 2. 환불 (payment)
    let refund = payment.refund(order.payment_id(), order.total()).await?;

    // 3. 상태 변경 (domain)
    order.mark_refunded()?;

    // 4. 저장 (repo)
    repo.save(&order).await?;

    // 5. 알림 (notification)
    let _ = notification.send_refund_notification(order.customer_id(), &refund).await;

    Ok(RefundResult::from(refund))
}
```

---

## 5. UseCase 분리 기준

| 기준 | 설명 |
|---|---|
| 단일 책임 | 하나의 UseCase가 여러 도메인 관심사를 다루면 분리 |
| 파일 크기 | 500줄 이상이면 분리 고려 |
| 재사용성 | 여러 UseCase에서 공유하는 로직이면 별도 모듈로 |
| Bounded Context | 서로 다른 Context의 로직이면 `bounded_contexts/`로 |

### 서브 모듈 생성 예시

```
# UseCase 파일이 너무 커지면:

# Before
application/usecases/order_management.rs  (3000줄)

# After -- 기능별 서브 모듈로 분리
application/usecases/
├── order_management.rs           # 메인 조율 + pub use 재수출
└── order_management/
    ├── checkout.rs               # 주문 생성/결제
    ├── shipping.rs               # 배송 관련
    ├── refund.rs                 # 환불 관련
    └── reporting.rs              # 보고서
```

---

## 6. UseCase에서 금지되는 것

| 금지 항목 | 이유 | 대안 |
|---|---|---|
| Adapter 직접 참조 | 의존성 방향 위반 | Port trait 사용 |
| 비즈니스 규칙 직접 구현 | Domain 레이어 역할 | Domain Entity/Service에 위임 |
| HTTP/WebSocket 관련 코드 | Adapter 레이어 역할 | Inbound Adapter에서 처리 |
| 파일 시스템 직접 접근 | Adapter 레이어 역할 | Persistence Port 사용 |
| `unwrap()` / `expect()` | 프로덕션 안정성 | `?` 연산자 + `Result` 반환 |
| 블로킹 I/O | 비동기 런타임 차단 | `tokio::fs`, `tokio::process` 사용 |

---

## 7. 에러 처리

```rust
use crate::application::errors::AppError;

pub async fn some_usecase(
    repo: &dyn OrderRepository,
    order_id: &str,
) -> Result<OrderResponse, AppError> {
    // Domain 에러 -> AppError로 변환
    let id = OrderId::new(order_id)
        .map_err(|e| AppError::Validation(e.to_string()))?;

    // Port 에러 -> 자동 전파 (`?`)
    let order = repo.find_by_id(&id).await?;

    // 비즈니스 조건 불충족
    let order = order.ok_or(AppError::NotFound("주문 없음".into()))?;

    Ok(OrderResponse::from(order))
}
```

---

## 8. 테스트 전략

```rust
#[cfg(test)]
mod tests {
    use super::*;

    /// Mock Repository
    struct MockOrderRepo {
        orders: Vec<Order>,
    }

    #[async_trait]
    impl OrderRepository for MockOrderRepo {
        async fn find_by_id(&self, id: &OrderId) -> Result<Option<Order>, AppError> {
            Ok(self.orders.iter().find(|o| o.id() == id).cloned())
        }
        async fn save(&self, _order: &Order) -> Result<(), AppError> {
            Ok(())
        }
        async fn find_by_customer(&self, _id: &CustomerId) -> Result<Vec<Order>, AppError> {
            Ok(vec![])
        }
    }

    #[tokio::test]
    async fn test_confirm_order_valid() {
        let order = Order::create(
            CustomerId::new("c1").unwrap(),
            vec![sample_item()],
        ).unwrap();
        let order_id = order.id().as_str().to_string();
        let repo = MockOrderRepo { orders: vec![order] };

        let result = confirm_order(&repo, &order_id).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().status, "CONFIRMED");
    }

    #[tokio::test]
    async fn test_confirm_order_not_found() {
        let repo = MockOrderRepo { orders: vec![] };
        let result = confirm_order(&repo, "nonexistent").await;
        assert!(matches!(result, Err(AppError::NotFound(_))));
    }
}
```

---

## 9. 체크리스트

- [ ] UseCase가 비즈니스 규칙을 직접 구현하지 않고 Domain에 위임하는가?
- [ ] 외부 시스템 접근이 Outbound Port trait을 통해 이루어지는가?
- [ ] `async fn`을 사용하고 블로킹 호출이 없는가?
- [ ] 에러를 `AppError`로 변환하여 반환하는가?
- [ ] `unwrap()` / `expect()` 없이 `?` 연산자를 사용하는가?
- [ ] Command와 Query가 분리되어 있는가?
- [ ] 파일이 500줄 이상이면 서브 모듈 분리를 고려했는가?
- [ ] 단위 테스트에서 Mock Port를 사용하는가?
