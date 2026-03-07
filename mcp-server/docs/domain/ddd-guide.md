# DDD (Domain-Driven Design) 가이드

> **적용 범위**: `src/domain/`, `src/application/usecases/**/bounded_contexts/`

---

## 1. 개요

DDD의 전술적 패턴(Tactical Patterns)을 Rust 언어에 맞게 적용한다. Rust의 소유권 시스템과 타입 시스템을 활용하여 도메인 불변식을 컴파일 타임에 보장한다.

---

## 2. 전술적 패턴 매핑

| DDD 패턴 | Rust 구현 | 위치 |
|---|---|---|
| **Aggregate Root** | `pub struct` + `impl` 메서드 | `domain/<context>/entities.rs` |
| **Entity** | `struct` with ID 필드 | `domain/<context>/entities.rs` |
| **Value Object** | Newtype 패턴 / `enum` | `domain/<context>/entities.rs` |
| **Domain Event** | `enum` variants | `domain/<context>/entities.rs` |
| **Domain Service** | 상태 없는 `fn` / `impl` 블록 | `domain/<context>/services.rs` |
| **Domain Policy** | 별도 파일 `*_policy.rs` | `domain/<context>/` |
| **Bounded Context** | 서브 모듈 | `bounded_contexts/` |
| **Repository** | Port trait (아웃바운드) | `application/ports/outbound.rs` |

---

## 3. Aggregate Root

### 3-1. 정의

Aggregate Root는 관련 Entity와 Value Object를 묶는 일관성 경계이다. 외부에서는 반드시 Aggregate Root를 통해서만 내부 상태에 접근한다.

### 3-2. Rust 구현

```rust
/// Order Aggregate Root
/// - 하위 Entity: OrderItem
/// - 하위 Value Object: OrderStatus, Money
pub struct Order {
    id: OrderId,
    customer_id: CustomerId,
    items: Vec<OrderItem>,
    status: OrderStatus,
    created_at: chrono::DateTime<chrono::Utc>,
}

impl Order {
    /// 팩토리 메서드 -- 새 주문을 생성한다
    pub fn create(customer_id: CustomerId, items: Vec<OrderItem>) -> Result<Self, DomainError> {
        if items.is_empty() {
            return Err(DomainError::EmptyOrder);
        }
        Ok(Self {
            id: OrderId::generate(),
            customer_id,
            items,
            status: OrderStatus::Pending,
            created_at: chrono::Utc::now(),
        })
    }

    /// 주문을 확정한다 -- 불변식 검증 포함
    pub fn confirm(&mut self) -> Result<OrderConfirmed, DomainError> {
        if self.status != OrderStatus::Pending {
            return Err(DomainError::InvalidTransition {
                from: self.status.clone(),
                to: OrderStatus::Confirmed,
            });
        }
        self.status = OrderStatus::Confirmed;
        Ok(OrderConfirmed { order_id: self.id.clone() })
    }

    /// 읽기 전용 접근자
    pub fn id(&self) -> &OrderId { &self.id }
    pub fn status(&self) -> &OrderStatus { &self.status }
    pub fn items(&self) -> &[OrderItem] { &self.items }
    pub fn total(&self) -> Money {
        self.items.iter().map(|i| i.subtotal()).sum()
    }
}
```

### 3-3. 규칙

| 규칙 | 설명 |
|---|---|
| 캡슐화 | 내부 필드는 `pub`이 아닌 `pub fn` 접근자를 통해 노출 |
| 불변식 | 상태 변경 메서드에서 반드시 검증 후 변경 |
| 팩토리 | `new()` 또는 `create()` 메서드로 생성 |
| 식별 | Aggregate Root는 반드시 고유 ID를 가짐 |

---

## 4. Entity

### 4-1. Rust 구현

```rust
/// OrderItem Entity
pub struct OrderItem {
    id: OrderItemId,
    product_id: ProductId,
    quantity: u32,
    unit_price: Money,
}

impl OrderItem {
    pub fn new(product_id: ProductId, quantity: u32, unit_price: Money) -> Result<Self, DomainError> {
        if quantity == 0 {
            return Err(DomainError::InvalidQuantity);
        }
        Ok(Self {
            id: OrderItemId::generate(),
            product_id,
            quantity,
            unit_price,
        })
    }

    pub fn subtotal(&self) -> Money {
        self.unit_price * self.quantity
    }

    pub fn id(&self) -> &OrderItemId { &self.id }
}

/// Entity 동등성은 ID로 판단한다
impl PartialEq for OrderItem {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for OrderItem {}
```

### 4-2. Entity vs Value Object 판단 기준

| 기준 | Entity | Value Object |
|---|---|---|
| 고유 식별자 | 있음 (`id` 필드) | 없음 |
| 동등성 | ID 기반 | 모든 필드 값 기반 |
| 가변성 | 상태 변경 가능 (`&mut self`) | 불변 (새 인스턴스 생성) |
| 생명주기 | 독립적 | Aggregate에 종속 |

---

## 5. Value Object

### 5-1. Newtype 패턴

```rust
/// OrderId Value Object -- Newtype 패턴
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OrderId(String);

impl OrderId {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        let v = value.into();
        if v.is_empty() {
            return Err(DomainError::InvalidId("빈 문자열은 허용되지 않음".into()));
        }
        Ok(Self(v))
    }

    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    pub fn as_str(&self) -> &str { &self.0 }
}
```

### 5-2. Enum 기반 Value Object

```rust
/// OrderStatus Value Object -- 유한한 상태 집합
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderStatus {
    Pending,
    Confirmed,
    Shipped,
    Delivered,
    Cancelled,
}

impl OrderStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Confirmed => "CONFIRMED",
            Self::Shipped => "SHIPPED",
            Self::Delivered => "DELIVERED",
            Self::Cancelled => "CANCELLED",
        }
    }
}
```

### 5-3. 복합 Value Object

```rust
/// Money Value Object
#[derive(Debug, Clone, PartialEq)]
pub struct Money {
    amount: f64,
    currency: Currency,
}

impl Money {
    pub fn new(amount: f64, currency: Currency) -> Result<Self, DomainError> {
        if amount < 0.0 {
            return Err(DomainError::NegativeAmount);
        }
        Ok(Self { amount, currency })
    }

    pub fn amount(&self) -> f64 { self.amount }
}
```

### 5-4. Value Object 규칙

| 규칙 | 설명 |
|---|---|
| 불변 | `#[derive(Clone)]`으로 복사, 수정은 새 인스턴스 생성 |
| 검증 | 생성 시 유효성 검증 (`new()` 에서 `Result` 반환) |
| 동등성 | `#[derive(PartialEq, Eq)]` -- 모든 필드 값 기반 비교 |
| 자기 서술적 | Newtype은 원시 타입에 도메인 의미를 부여 |

---

## 6. Domain Event

```rust
/// 도메인 이벤트
#[derive(Debug, Clone)]
pub enum OrderEvent {
    /// 주문이 생성됨
    OrderCreated {
        order_id: OrderId,
        customer_id: CustomerId,
        total: Money,
    },
    /// 주문이 확정됨
    OrderConfirmed {
        order_id: OrderId,
    },
    /// 주문이 취소됨
    OrderCancelled {
        order_id: OrderId,
        reason: String,
    },
}
```

---

## 7. Domain Service

### 7-1. 정의

도메인 서비스는 특정 Entity에 속하지 않는 비즈니스 규칙을 캡슐화한다. 상태가 없으며, 순수 함수로 구현한다.

### 7-2. Rust 구현

```rust
// domain/order/services.rs

/// 배송비를 계산한다
pub fn calculate_shipping_fee(items: &[OrderItem], destination: &Address) -> Money {
    let weight: f64 = items.iter().map(|i| i.weight()).sum();
    let base_fee = if destination.is_domestic() { 3000.0 } else { 15000.0 };
    let weight_fee = (weight / 1000.0).ceil() * 500.0;
    Money::new(base_fee + weight_fee, Currency::KRW).unwrap()
}

/// 할인 적용 가능 여부를 검증한다
pub fn can_apply_discount(order: &Order, coupon: &Coupon) -> bool {
    coupon.is_valid() && order.total().amount() >= coupon.min_order_amount()
}
```

### 7-3. Domain Service vs Application Service

| 기준 | Domain Service | Application Service (UseCase) |
|---|---|---|
| 위치 | `domain/<context>/services.rs` | `application/usecases/` |
| 상태 | 없음 (순수 함수) | 없음 (포트를 주입받음) |
| 의존성 | Domain 타입만 | Domain + Outbound Port trait |
| 역할 | 비즈니스 규칙 | 워크플로우 조율 |
| I/O | 없음 | Port를 통한 간접 I/O |

---

## 8. Domain Policy

```rust
// domain/order/pricing_policy.rs

/// 가격 정책
pub struct PricingPolicy;

impl PricingPolicy {
    /// 회원 등급별 할인율을 반환한다
    pub fn discount_rate(tier: &MemberTier) -> f64 {
        match tier {
            MemberTier::Bronze => 0.0,
            MemberTier::Silver => 0.03,
            MemberTier::Gold => 0.05,
            MemberTier::Platinum => 0.10,
        }
    }

    /// 대량 주문 할인 적용 여부를 판단한다
    pub fn qualifies_for_bulk_discount(quantity: u32) -> bool {
        quantity >= 10
    }
}
```

---

## 9. Bounded Context

### 9-1. Rust 구현

```rust
// bounded_contexts/order_lifecycle.rs

use crate::domain::order::entities::{Order, OrderStatus};

/// 주문을 다음 상태로 진행시킨다
pub fn advance_order(order: &mut Order, to: OrderStatus) -> Result<(), String> {
    if !order.can_transition_to(&to) {
        return Err(format!(
            "{}에서 {}로 전환할 수 없습니다",
            order.status().as_str(),
            to.as_str()
        ));
    }
    order.set_status(to);
    Ok(())
}
```

### 9-2. Bounded Context 간 통신

```rust
// bounded_contexts 간에는 도메인 이벤트 또는
// 공유 Value Object를 통해 소통한다.
// 순환 의존은 금지한다.
```

---

## 10. Repository (Port 패턴)

DDD의 Repository는 Outbound Port trait으로 구현한다. Domain 레이어는 구체적인 저장 기술을 모른다.

```rust
// application/ports/outbound.rs (Port 정의)

#[async_trait]
pub trait OrderRepository: Send + Sync {
    async fn find_by_id(&self, id: &OrderId) -> Result<Option<Order>, AppError>;
    async fn find_by_customer(&self, customer_id: &CustomerId) -> Result<Vec<Order>, AppError>;
    async fn save(&self, order: &Order) -> Result<(), AppError>;
}

// adapters/outbound/persistence/mod.rs (구현)

pub struct FileOrderRepository {
    base_path: PathBuf,
}

#[async_trait]
impl OrderRepository for FileOrderRepository {
    async fn find_by_id(&self, id: &OrderId) -> Result<Option<Order>, AppError> {
        // 파일 시스템에서 조회
        todo!()
    }
    // ...
}
```

---

## 11. DO / DON'T

### DO

```rust
// DO: Domain Entity에 비즈니스 규칙을 넣는다
impl Order {
    pub fn can_cancel(&self) -> bool {
        matches!(self.status, OrderStatus::Pending | OrderStatus::Confirmed)
    }
}

// DO: Value Object로 원시 타입에 의미를 부여한다
pub struct OrderId(String);
pub struct Money { amount: f64, currency: Currency }

// DO: Domain Service는 순수 함수로 작성한다
pub fn calculate_shipping_fee(items: &[OrderItem], dest: &Address) -> Money { ... }
```

### DON'T

```rust
// DON'T: Domain Entity에 인프라 의존성을 넣는다
impl Order {
    pub async fn save_to_file(&self) -> Result<(), std::io::Error> {  // 금지!
        tokio::fs::write("order.json", serde_json::to_string(self)?).await?;
        Ok(())
    }
}

// DON'T: Anemic Domain -- Entity가 getter/setter만 가짐
pub struct Order {
    pub id: String,        // pub 필드 직접 노출 -- 금지!
    pub status: String,    // 캡슐화 없이 직접 변경 가능 -- 금지!
}

// DON'T: 모든 로직을 Service에 넣고 Entity를 데이터 주머니로 사용한다
pub fn complete_order(order: &mut Order) {
    order.status = "completed".into();  // Entity 메서드로 이동해야 함
}
```

---

## 12. 체크리스트

- [ ] Aggregate Root가 불변식을 보장하는가? (상태 변경 메서드에서 검증)
- [ ] Entity 동등성이 ID 기반인가? (`PartialEq` 구현)
- [ ] Value Object가 불변인가? (`Clone`으로 복사, 수정은 새 인스턴스)
- [ ] Value Object 생성 시 유효성을 검증하는가? (`Result` 반환)
- [ ] Domain Service가 상태 없는 순수 함수인가?
- [ ] Domain 레이어가 외부 레이어를 참조하지 않는가?
- [ ] Bounded Context 간 순환 의존이 없는가?
- [ ] 도메인 에러가 도메인 전용 타입인가? (`DomainError`)
- [ ] Anemic Domain이 아닌가? (Entity에 비즈니스 로직 포함)
