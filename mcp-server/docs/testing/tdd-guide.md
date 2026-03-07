# TDD (Test-Driven Development) 가이드

> **적용 범위**: 전체 -- 모든 새 기능은 TDD로 개발한다.

---

## 1. 개요

TDD는 **실패하는 테스트 -> 최소 구현 -> 리팩토링** 사이클을 반복하여 코드를 작성하는 개발 방법론이다.

---

## 2. TDD 사이클

### Red -> Green -> Refactor

| 단계 | 이름 | 행위 | 결과 |
|---|---|---|---|
| 1 | **RED** | 실패하는 테스트를 먼저 작성한다 | `cargo test` 실패 |
| 2 | **GREEN** | 테스트를 통과하는 최소 코드를 작성한다 | `cargo test` 통과 |
| 3 | **REFACTOR** | 테스트가 통과하는 상태를 유지하며 코드를 개선한다 | `cargo test` 통과 유지 |

3단계 완료 후 1단계로 돌아간다.

### 2-1. Red (실패하는 테스트 작성)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_shipping_fee_domestic() {
        // 아직 calculate_shipping_fee 함수가 없으므로 컴파일 실패
        let items = vec![sample_item_with_weight(2000.0)];
        let address = Address::domestic("서울");
        let fee = calculate_shipping_fee(&items, &address);
        assert_eq!(fee.amount(), 4000.0);  // base(3000) + weight(1000)
    }
}
```

### 2-2. Green (최소 구현)

```rust
pub fn calculate_shipping_fee(items: &[OrderItem], destination: &Address) -> Money {
    let weight: f64 = items.iter().map(|i| i.weight()).sum();
    let base_fee = if destination.is_domestic() { 3000.0 } else { 15000.0 };
    let weight_fee = (weight / 1000.0).ceil() * 500.0;
    Money::new(base_fee + weight_fee, Currency::KRW).unwrap()
}
```

### 2-3. Refactor (코드 개선)

```rust
pub fn calculate_shipping_fee(items: &[OrderItem], destination: &Address) -> Money {
    let total_weight = items.iter().map(|i| i.weight()).sum::<f64>();
    let base = base_fee_for(destination);
    let surcharge = weight_surcharge(total_weight);
    Money::krw(base + surcharge)
}

fn base_fee_for(destination: &Address) -> f64 {
    if destination.is_domestic() { 3000.0 } else { 15000.0 }
}

fn weight_surcharge(weight_grams: f64) -> f64 {
    (weight_grams / 1000.0).ceil() * 500.0
}
```

---

## 3. Rust 테스트 기본 구조

### 3-1. 인라인 테스트 모듈

```rust
pub fn discount_rate(tier: &MemberTier) -> f64 {
    match tier {
        MemberTier::Bronze => 0.0,
        MemberTier::Silver => 0.03,
        MemberTier::Gold => 0.05,
        MemberTier::Platinum => 0.10,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discount_rate_bronze_returns_zero() {
        assert_eq!(discount_rate(&MemberTier::Bronze), 0.0);
    }

    #[test]
    fn test_discount_rate_platinum_returns_ten_percent() {
        assert_eq!(discount_rate(&MemberTier::Platinum), 0.10);
    }
}
```

### 3-2. 비동기 테스트

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_find_order_returns_none_when_missing() {
        let repo = MockOrderRepo::empty();
        let result = repo.find_by_id(&OrderId::new("x").unwrap()).await;
        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }
}
```

---

## 4. 테스트 피라미드

| 레벨 | 비율 | 대상 | 도구 |
|---|---|---|---|
| **Unit** | 70% | Domain 엔티티, 서비스, 정책, UseCase | `#[test]`, `#[tokio::test]` |
| **Integration** | 25% | HTTP 핸들러, WebSocket, Persistence | `axum::test`, `tempdir` |
| **E2E** | 5% | 전체 시스템 통합 | 통합 테스트 스크립트 |

---

## 5. 레이어별 TDD 전략

### 5-1. Domain 레이어

| 항목 | 방법 |
|---|---|
| 위치 | `domain/<context>/*.rs` 파일 내 `#[cfg(test)] mod tests` |
| 의존성 | 없음 (순수 Rust 코드) |
| 테스트 유형 | 동기 `#[test]` |
| 집중 | 비즈니스 규칙, 불변식, 상태 전환 |

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_order_create_with_empty_items_returns_error() {
        let result = Order::create(CustomerId::new("c1").unwrap(), vec![]);
        assert!(result.is_err());
    }

    #[test]
    fn test_order_confirm_pending_succeeds() {
        let mut order = sample_order();
        let result = order.confirm();
        assert!(result.is_ok());
        assert_eq!(order.status(), &OrderStatus::Confirmed);
    }

    #[test]
    fn test_order_confirm_already_confirmed_fails() {
        let mut order = sample_order();
        order.confirm().unwrap();
        let result = order.confirm();
        assert!(result.is_err());
    }
}
```

### 5-2. Application 레이어

| 항목 | 방법 |
|---|---|
| 위치 | UseCase 파일 내 `#[cfg(test)] mod tests` |
| 의존성 | Mock Port 구현 |
| 테스트 유형 | 비동기 `#[tokio::test]` |
| 집중 | 워크플로우 조율, Port 연동, 에러 전파 |

```rust
#[cfg(test)]
mod tests {
    use super::*;

    struct MockRepo {
        orders: Vec<Order>,
        saved: std::sync::Mutex<Vec<Order>>,
    }

    #[async_trait]
    impl OrderRepository for MockRepo {
        async fn find_by_id(&self, id: &OrderId) -> Result<Option<Order>, AppError> {
            Ok(self.orders.iter().find(|o| o.id() == id).cloned())
        }
        async fn save(&self, order: &Order) -> Result<(), AppError> {
            self.saved.lock().unwrap().push(order.clone());
            Ok(())
        }
        // ...
    }

    #[tokio::test]
    async fn test_confirm_order_saves_updated_order() {
        let order = sample_order();
        let order_id = order.id().as_str().to_string();
        let repo = MockRepo {
            orders: vec![order],
            saved: std::sync::Mutex::new(vec![]),
        };

        let result = confirm_order(&repo, &order_id).await;
        assert!(result.is_ok());
        let saved = repo.saved.lock().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].status(), &OrderStatus::Confirmed);
    }
}
```

### 5-3. Adapter 레이어

| 항목 | 방법 |
|---|---|
| 위치 | `tests/` 디렉토리 (통합 테스트) |
| 의존성 | 실제 Axum 서버, 임시 파일 시스템 |
| 테스트 유형 | 비동기 `#[tokio::test]` |
| 집중 | HTTP 핸들러 응답, WebSocket 이벤트, 파일 저장 |

(상세 내용은 [integration-test-guide.md](./integration-test-guide.md) 참조)

---

## 6. 테스트 실행

```bash
# 전체 테스트
cargo test

# 특정 모듈 테스트
cargo test domain::

# 특정 함수 테스트
cargo test test_calculate_shipping_fee

# 출력 포함 실행
cargo test -- --nocapture

# 품질 게이트 (커밋 전 필수)
cargo fmt
cargo clippy -D warnings
cargo test
```

---

## 7. 판단 규칙

### 7-1. 테스트 작성 시기

| 상황 | 행동 |
|---|---|
| 새 함수 추가 | **반드시** 테스트 먼저 작성 (TDD) |
| 기존 함수 수정 | 기존 테스트 확인 -> 필요 시 테스트 추가 |
| 버그 수정 | 버그를 재현하는 테스트 먼저 작성 -> 수정 -> 테스트 통과 |
| 리팩토링 | 기존 테스트가 모두 통과하는지 확인 |

### 7-2. 테스트 스킵 조건 (예외)

| 상황 | 이유 |
|---|---|
| `main.rs` 부트스트랩 코드 | E2E로 커버 |
| 순수 DTO 구조체 (로직 없음) | 직렬화/역직렬화는 통합 테스트에서 커버 |
| `mod.rs` (재수출만) | 로직 없음 |

### 7-3. 테스트 네이밍

```
test_{대상함수}_{시나리오}_{기대결과}
```

```rust
#[test]
fn test_calculate_shipping_fee_domestic_returns_base_plus_weight() { }

#[test]
fn test_order_confirm_already_shipped_returns_error() { }

#[tokio::test]
async fn test_place_order_empty_items_returns_validation_error() { }
```

---

## 8. Mock 작성 규칙

### 8-1. 기본 Mock

```rust
struct MockRepo;

#[async_trait]
impl OrderRepository for MockRepo {
    async fn find_by_id(&self, _id: &OrderId) -> Result<Option<Order>, AppError> {
        Ok(None)
    }
    async fn save(&self, _order: &Order) -> Result<(), AppError> {
        Ok(())
    }
    // ...
}
```

### 8-2. Spy Mock (호출 추적)

```rust
struct SpyRepo {
    save_calls: std::sync::Mutex<Vec<String>>,
}

#[async_trait]
impl OrderRepository for SpyRepo {
    async fn save(&self, order: &Order) -> Result<(), AppError> {
        self.save_calls.lock().unwrap().push(order.id().as_str().to_string());
        Ok(())
    }
    // ...
}

#[tokio::test]
async fn test_save_is_called_once() {
    let spy = SpyRepo { save_calls: std::sync::Mutex::new(vec![]) };
    place_order(&spy, &mock_payment(), sample_request()).await.unwrap();
    assert_eq!(spy.save_calls.lock().unwrap().len(), 1);
}
```

### 8-3. 에러를 반환하는 Mock

```rust
struct FailingRepo;

#[async_trait]
impl OrderRepository for FailingRepo {
    async fn find_by_id(&self, _id: &OrderId) -> Result<Option<Order>, AppError> {
        Err(AppError::Io("디스크 오류".into()))
    }
    // ...
}

#[tokio::test]
async fn test_usecase_propagates_repo_error() {
    let repo = FailingRepo;
    let result = confirm_order(&repo, "some-id").await;
    assert!(matches!(result, Err(AppError::Io(_))));
}
```

---

## 9. DO / DON'T

### DO

| 패턴 | 설명 |
|---|---|
| 테스트 먼저 작성 | Red 단계에서 실패 확인 |
| 한 테스트 = 한 검증 | `assert` 하나에 집중 |
| 경계값 테스트 | 빈 입력, 최대값, 음수 등 |
| 에러 케이스 테스트 | 정상 흐름뿐 아니라 실패 경로도 |
| Mock은 최소로 | Port trait만 Mock, 나머지는 실제 구현 |

### DON'T

| 패턴 | 이유 |
|---|---|
| 테스트 없이 기능 추가 | TDD 원칙 위반 |
| 테스트에서 `unwrap()` 남발 | 실패 원인 파악 어려움 -- `assert_eq!` 사용 |
| 테스트 간 상태 공유 | 테스트 격리 위반 |
| 구현 세부사항 테스트 | 리팩토링 시 테스트도 깨짐 -- 동작/결과를 테스트 |
| 외부 시스템 직접 호출 | 테스트 불안정 -- Mock 사용 |

---

## 10. 체크리스트

- [ ] 새 기능에 대한 실패 테스트를 먼저 작성했는가?
- [ ] 최소 구현으로 테스트를 통과시켰는가?
- [ ] 테스트가 통과하는 상태에서 리팩토링했는가?
- [ ] 테스트 이름이 `test_{대상}_{시나리오}_{기대결과}` 형식인가?
- [ ] `cargo test`가 모든 테스트를 통과하는가?
- [ ] 경계값과 에러 케이스를 포함하는가?
- [ ] Mock이 Port trait만 대상으로 하는가?
- [ ] 테스트 간 상태가 격리되어 있는가?
