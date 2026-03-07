# 단위 테스트 가이드

> **적용 범위**: `src/` 내 모든 Rust 소스 파일의 인라인 테스트 모듈

---

## 1. 개요

단위 테스트는 함수/메서드 단위로 동작을 검증한다. Rust에서는 `#[cfg(test)] mod tests` 인라인 모듈을 사용하여 private 함수도 직접 테스트할 수 있다.

---

## 2. 기본 구조

### 2-1. 인라인 테스트 모듈

```rust
/// 배송비 계산
pub fn calculate_shipping_fee(weight_grams: f64, is_domestic: bool) -> f64 {
    let base = if is_domestic { 3000.0 } else { 15000.0 };
    let surcharge = (weight_grams / 1000.0).ceil() * 500.0;
    base + surcharge
}

/// private 헬퍼 함수
fn normalize_address(addr: &str) -> String {
    addr.trim().to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;  // 부모 모듈의 모든 항목 접근 (private 포함)

    #[test]
    fn test_calculate_shipping_fee_domestic_light_package() {
        assert_eq!(calculate_shipping_fee(500.0, true), 3500.0);
    }

    #[test]
    fn test_calculate_shipping_fee_international_heavy_package() {
        assert_eq!(calculate_shipping_fee(3500.0, false), 17000.0);
    }

    // private 함수도 테스트 가능
    #[test]
    fn test_normalize_address_trims_whitespace() {
        assert_eq!(normalize_address("  서울시  "), "서울시");
    }
}
```

### 2-2. 비동기 테스트

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_find_product_not_found_returns_none() {
        let repo = MockProductRepo::empty();
        let result = repo.find_by_id("nonexistent").await;
        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }

    #[tokio::test]
    async fn test_process_payment_timeout() {
        let gateway = MockPaymentGateway::with_delay(Duration::from_secs(10));
        let result = process_with_timeout(
            &gateway,
            Money::krw(10000.0),
            Duration::from_millis(100),
        ).await;

        assert!(result.is_err());
    }
}
```

---

## 3. 테스트 네이밍 규칙

### 3-1. 패턴

```
test_{대상함수}_{시나리오}_{기대결과}
```

### 3-2. 예시

| 테스트 이름 | 설명 |
|---|---|
| `test_calculate_shipping_fee_zero_weight_returns_base_only` | 무게 0일 때 기본료만 반환 |
| `test_order_confirm_pending_succeeds` | 대기 중인 주문 확정 성공 |
| `test_order_id_new_empty_string_returns_error` | 빈 문자열로 ID 생성 시 에러 |
| `test_discount_rate_platinum_returns_ten_percent` | 플래티넘 회원 할인율 10% |
| `test_find_order_not_found_returns_none` | 존재하지 않는 주문 조회 시 None |

### 3-3. 금지 패턴

```rust
// DON'T: 의미 없는 이름
#[test]
fn test1() { }

// DON'T: 너무 긴 이름
#[test]
fn test_calculate_shipping_fee_for_domestic_order_with_weight_less_than_one_kg_when_member_is_gold_returns_discounted_fee() { }

// DON'T: 시나리오 없는 이름
#[test]
fn test_calculate() { }
```

---

## 4. 단언(Assertion) 패턴

### 4-1. `assert_eq!` -- 값 비교

```rust
#[test]
fn test_order_status_as_str() {
    assert_eq!(OrderStatus::Pending.as_str(), "PENDING");
    assert_eq!(OrderStatus::Confirmed.as_str(), "CONFIRMED");
}
```

### 4-2. `assert!` -- 불리언 검증

```rust
#[test]
fn test_order_can_cancel_when_pending() {
    let order = sample_order();  // status: Pending
    assert!(order.can_cancel());
}
```

### 4-3. `assert_ne!` -- 불일치 검증

```rust
#[test]
fn test_order_id_generate_produces_unique_ids() {
    let id1 = OrderId::generate();
    let id2 = OrderId::generate();
    assert_ne!(id1, id2);
}
```

### 4-4. `matches!` -- 패턴 매칭 검증

```rust
#[test]
fn test_cancel_reason_is_preserved() {
    let status = OrderStatus::Cancelled { reason: "고객 요청".into() };
    assert!(matches!(status, OrderStatus::Cancelled { reason } if reason == "고객 요청"));
}
```

### 4-5. Result / Option 검증

```rust
#[test]
fn test_order_id_from_valid_string() {
    let result = OrderId::new("order-123");
    assert!(result.is_ok());
    assert_eq!(result.unwrap().as_str(), "order-123");
}

#[test]
fn test_order_id_from_empty_string_fails() {
    let result = OrderId::new("");
    assert!(result.is_err());
}
```

### 4-6. `#[should_panic]`

```rust
#[test]
#[should_panic(expected = "인덱스 범위 초과")]
fn test_get_item_at_invalid_index_panics() {
    let order = Order::create(sample_customer(), vec![]).unwrap();
    order.item_at(0);  // 빈 목록에서 인덱스 접근 -> panic
}
```

---

## 5. Mock 패턴

### 5-1. 수동 Mock (trait 기반)

```rust
/// 기본 Mock -- 모든 메서드가 기본값 반환
struct MockOrderRepo;

#[async_trait]
impl OrderRepository for MockOrderRepo {
    async fn find_by_id(&self, _id: &OrderId) -> Result<Option<Order>, AppError> {
        Ok(None)
    }
    async fn save(&self, _order: &Order) -> Result<(), AppError> {
        Ok(())
    }
    async fn find_by_customer(&self, _id: &CustomerId) -> Result<Vec<Order>, AppError> {
        Ok(vec![])
    }
}
```

### 5-2. 설정 가능한 Mock

```rust
struct ConfigurableMock {
    orders: Vec<Order>,
    should_fail: bool,
}

impl ConfigurableMock {
    fn empty() -> Self {
        Self { orders: vec![], should_fail: false }
    }

    fn with_orders(orders: Vec<Order>) -> Self {
        Self { orders, should_fail: false }
    }

    fn failing() -> Self {
        Self { orders: vec![], should_fail: true }
    }
}

#[async_trait]
impl OrderRepository for ConfigurableMock {
    async fn find_by_id(&self, id: &OrderId) -> Result<Option<Order>, AppError> {
        if self.should_fail {
            return Err(AppError::Io("mock error".into()));
        }
        Ok(self.orders.iter().find(|o| o.id() == id).cloned())
    }
    // ...
}
```

### 5-3. Spy Mock (호출 추적)

```rust
use std::sync::Mutex;

struct SpyMock {
    calls: Mutex<Vec<String>>,
}

impl SpyMock {
    fn new() -> Self { Self { calls: Mutex::new(vec![]) } }
    fn call_count(&self) -> usize { self.calls.lock().unwrap().len() }
    fn was_called_with(&self, arg: &str) -> bool {
        self.calls.lock().unwrap().iter().any(|c| c == arg)
    }
}

#[async_trait]
impl OrderRepository for SpyMock {
    async fn save(&self, order: &Order) -> Result<(), AppError> {
        self.calls.lock().unwrap().push(order.id().as_str().to_string());
        Ok(())
    }
    // ...
}

#[tokio::test]
async fn test_place_order_saves_once() {
    let spy = SpyMock::new();
    place_order(&spy, &mock_payment(), sample_request()).await.unwrap();
    assert_eq!(spy.call_count(), 1);
}
```

---

## 6. 테스트 헬퍼 / 픽스처

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn sample_order() -> Order {
        Order::create(
            CustomerId::new("customer-1").unwrap(),
            vec![sample_item()],
        ).unwrap()
    }

    fn sample_item() -> OrderItem {
        OrderItem::new(
            ProductId::new("product-1").unwrap(),
            2,
            Money::krw(15000.0),
        ).unwrap()
    }

    fn sample_customer() -> CustomerId {
        CustomerId::new("customer-1").unwrap()
    }
}
```

---

## 7. 레이어별 단위 테스트 패턴

### 7-1. Domain 레이어

```rust
// domain/order/entities.rs
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_order_total_sums_all_items() {
        let items = vec![
            OrderItem::new(pid("p1"), 2, Money::krw(10000.0)).unwrap(),
            OrderItem::new(pid("p2"), 1, Money::krw(5000.0)).unwrap(),
        ];
        let order = Order::create(cid("c1"), items).unwrap();
        assert_eq!(order.total().amount(), 25000.0);
    }

    #[test]
    fn test_order_cancel_after_shipping_fails() {
        let mut order = sample_order();
        order.confirm().unwrap();
        order.ship().unwrap();
        let result = order.cancel("변심".into());
        assert!(result.is_err());
    }
}
```

### 7-2. Application 레이어

```rust
// application/usecases/checkout.rs
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_place_order_with_valid_items_succeeds() {
        let repo = ConfigurableMock::empty();
        let payment = MockPayment::always_success();
        let result = place_order(&repo, &payment, sample_request()).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_place_order_payment_failure_returns_error() {
        let repo = ConfigurableMock::empty();
        let payment = MockPayment::always_fail();
        let result = place_order(&repo, &payment, sample_request()).await;
        assert!(matches!(result, Err(AppError::ExternalService(_))));
    }
}
```

---

## 8. DO / DON'T

### DO

```rust
// DO: 한 테스트에서 한 가지만 검증
#[test]
fn test_money_new_negative_returns_error() {
    assert!(Money::new(-100.0, Currency::KRW).is_err());
}

// DO: 경계값 테스트
#[test]
fn test_shipping_fee_zero_weight() {
    assert_eq!(calculate_shipping_fee(0.0, true), 3500.0);
}

// DO: 에러 메시지 검증
#[test]
fn test_invalid_order_id_error_message() {
    let err = OrderId::new("").unwrap_err();
    assert!(err.to_string().contains("빈 문자열"));
}
```

### DON'T

```rust
// DON'T: 여러 행동을 한 테스트에서 검증
#[test]
fn test_everything() {
    let mut order = sample_order();
    assert!(order.can_cancel());
    order.confirm().unwrap();
    assert!(!order.can_cancel());
    // 분리: test_can_cancel_when_pending, test_cannot_cancel_when_confirmed
}

// DON'T: 구현 세부사항에 의존
#[test]
fn test_internal_field() {
    let order = sample_order();
    assert_eq!(order.items.len(), 1);  // private 필드 직접 접근 -- 금지!
}

// DON'T: 테스트에서 외부 파일 시스템에 의존
#[test]
fn test_load_config() {
    let config = load_config("/absolute/path/to/config.json");  // 환경 의존
}
```

---

## 9. 체크리스트

- [ ] 모든 `pub fn`에 대한 테스트가 있는가?
- [ ] 테스트 이름이 `test_{대상}_{시나리오}_{기대결과}` 형식인가?
- [ ] 한 테스트에서 한 가지만 검증하는가?
- [ ] 경계값(빈 입력, 최대값, 0, 음수)을 테스트하는가?
- [ ] 에러 케이스를 테스트하는가?
- [ ] Mock이 최소한으로 작성되어 있는가?
- [ ] 테스트 간 상태 격리가 보장되는가?
- [ ] `#[tokio::test]`를 비동기 테스트에 사용하는가?
- [ ] 테스트 헬퍼/팩토리 함수가 재사용 가능하게 작성되어 있는가?
