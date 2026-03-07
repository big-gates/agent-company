# 네이밍 컨벤션 가이드

> **적용 범위**: 전체 -- 파일명, 모듈명, 타입명, 함수명, 상수명

---

## 1. 개요

Rust의 공식 네이밍 규칙(RFC 430)을 기본으로 하며, 프로젝트에 맞는 접미사 규칙과 도메인 용어를 추가로 정의한다.

---

## 2. 기본 네이밍 규칙

| 대상 | 규칙 | 예시 |
|---|---|---|
| 함수/메서드 | `snake_case` | `calculate_shipping_fee` |
| 변수 | `snake_case` | `order_id`, `total_amount` |
| 모듈 | `snake_case` | `order_management`, `payment_gateway` |
| 파일 | `snake_case` | `order_lifecycle.rs`, `pricing_policy.rs` |
| 구조체 | `PascalCase` | `Order`, `PaymentReceipt` |
| 열거형 | `PascalCase` | `OrderStatus`, `PaymentMethod` |
| 열거형 변수 | `PascalCase` | `OrderStatus::Confirmed`, `Currency::KRW` |
| 트레잇 | `PascalCase` | `OrderRepository`, `PaymentGateway` |
| 타입 별칭 | `PascalCase` | `SharedState`, `EventSender` |
| 상수 | `SCREAMING_SNAKE_CASE` | `MAX_RETRY_COUNT`, `DEFAULT_TIMEOUT_SECS` |
| 정적 변수 | `SCREAMING_SNAKE_CASE` | `DEFAULT_CURRENCY` |
| 생명주기 | `lowercase` 짧은 이름 | `'a`, `'ctx` |
| 제네릭 타입 | 대문자 1~2글자 | `T`, `E`, `Fut` |
| 매크로 | `snake_case!` | `define_error!` |
| 피처 플래그 | `kebab-case` | `with-web`, `enable-cache` |
| Cargo.toml crate | `kebab-case` | `my-service` |

---

## 3. 접미사 규칙

### 3-1. 타입 접미사

| 접미사 | 의미 | 위치 | 예시 |
|---|---|---|---|
| `*Handler` | HTTP/WS 요청 핸들러 | `adapters/inbound/` | `OrderHandler` |
| `*Service` | 도메인/애플리케이션 서비스 | `domain/`, `application/` | `PricingService` |
| `*Repository` | 데이터 접근 추상화 | `application/ports/` | `OrderRepository` |
| `*Port` | 아웃바운드 포트 trait | `application/ports/` | `PersistencePort`, `PaymentPort` |
| `*Adapter` | 포트 구현체 | `adapters/outbound/` | `PostgresAdapter` |
| `*Policy` | 도메인 정책 | `domain/` | `PricingPolicy`, `DiscountPolicy` |
| `*Engine` | 복합 처리 엔진 | `application/usecases/` | `RecommendationEngine` |
| `*Store` | 데이터 저장소 | `application/usecases/` | `EventStore` |
| `*Executor` | 실행기 | `application/usecases/` | `TaskExecutor` |
| `*Builder` | 빌더 패턴 | 어디서나 | `QueryBuilder`, `ReportBuilder` |
| `*Config` | 설정 구조체 | `infrastructure/` | `AppConfig` |
| `*State` | 런타임 상태 | `application/` | `AppState` |
| `*Request` | HTTP 요청 DTO | `application/dto/` | `PlaceOrderRequest` |
| `*Response` | HTTP 응답 DTO | `application/dto/` | `OrderDetailResponse` |
| `*Error` | 에러 타입 | `domain/`, `application/` | `DomainError`, `AppError` |
| `*Event` | 도메인 이벤트 | `domain/` | `OrderEvent` |
| `*Result` | 작업 결과 | `application/` | `CheckoutResult` |

### 3-2. 함수 접미사/접두사

| 패턴 | 의미 | 예시 |
|---|---|---|
| `new()` | 생성자 | `Order::new()` |
| `create_*()` | 생성 + 부수효과 | `create_order()` |
| `build_*()` | 빌더 패턴 완성 | `build_report()` |
| `from_*()` | 변환 생성 | `OrderStatus::from_str()` |
| `into_*()` | 소유권 이전 변환 | `order.into_response()` |
| `as_*()` | 참조 변환 | `status.as_str()` |
| `to_*()` | 복사 변환 | `event.to_json()` |
| `is_*()` | 불리언 검사 | `order.is_confirmed()` |
| `has_*()` | 존재 여부 | `cart.has_items()` |
| `can_*()` | 가능 여부 | `order.can_cancel()` |
| `should_*()` | 조건부 판단 | `should_apply_discount()` |
| `try_*()` | 실패 가능 | `try_parse_amount()` |
| `validate_*()` | 유효성 검증 | `validate_order()` |
| `compute_*()` | 계산 | `compute_total()` |
| `estimate_*()` | 추정 | `estimate_delivery_time()` |
| `detect_*()` | 감지 | `detect_fraud()` |
| `load_*()` | 불러오기 | `load_orders()` |
| `save_*()` | 저장 | `save_order()` |
| `find_*()` | 검색 | `find_by_customer()` |
| `resolve_*()` | 해결/결정 | `resolve_shipping_method()` |
| `parse_*()` | 파싱 | `parse_address()` |
| `format_*()` | 포맷팅 | `format_receipt()` |
| `trigger_*()` | 비동기 시작 | `trigger_notification()` |
| `maybe_*()` | 조건부 실행 | `maybe_apply_coupon()` |

---

## 4. 파일명 규칙

### 4-1. 기본 규칙

```
snake_case.rs
```

### 4-2. 예시

| 파일명 | 내용 |
|---|---|
| `entities.rs` | 도메인 엔티티 모음 |
| `services.rs` | 도메인 서비스 |
| `outbound.rs` | 아웃바운드 포트 |
| `pricing_policy.rs` | 가격 정책 |
| `order_lifecycle.rs` | 주문 생명주기 |

### 4-3. 금지 패턴

```
# DON'T
OrderService.rs        # PascalCase 금지
order-service.rs       # kebab-case 금지
orderservice.rs        # 구분자 없는 이름 금지
utils.rs               # 너무 일반적 -- 구체적 이름 사용
helpers.rs             # 너무 일반적
misc.rs                # 너무 일반적
```

---

## 5. 모듈 구조 네이밍

### 5-1. 단일 파일 모듈

```
domain/order/services.rs
```

### 5-2. 디렉토리 모듈

```
domain/order/pricing_policy/
├── mod.rs       # pub mod + pub use 재수출
├── model.rs     # 내부 모듈
└── catalog.rs   # 내부 모듈
```

### 5-3. `mod.rs` 패턴

```rust
// domain/order/pricing_policy/mod.rs

pub mod model;
pub mod catalog;

// 주요 타입을 재수출
pub use model::PricingRule;
pub use catalog::PriceCatalog;
```

---

## 6. 약어 규칙

| 약어 | 전체 | 사용 여부 |
|---|---|---|
| `ctx` | context | OK -- 변수명에서 |
| `config` | configuration | OK -- 타입명/변수명 |
| `args` | arguments | OK -- 변수명 |
| `cmd` | command | OK -- 변수명 |
| `msg` | message | OK -- 변수명 |
| `req` | request | OK -- 변수명 |
| `res` | response | OK -- 변수명 |
| `tx` / `rx` | transmitter/receiver | OK -- 채널 변수 |
| `ws` | websocket | OK -- 변수명 |
| `db` | database | OK -- 변수명 |
| `pct` | percent | OK -- 변수명 |

```rust
// OK: 변수에서 약어 사용
let ctx = build_context().await;
let config = AppConfig::from_env();
let (tx, rx) = mpsc::channel(100);

// DON'T: 타입명에서 약어 남용
struct Cfg { }      // 금지 -- Config 사용
struct Ctx { }      // 금지 -- Context 사용
struct Mgr { }      // 금지 -- Manager 사용
```

---

## 7. 상수/정적 변수 네이밍

```rust
/// 최대 재시도 횟수
const MAX_RETRY_COUNT: u32 = 3;

/// 기본 타임아웃 (초)
const DEFAULT_TIMEOUT_SECS: u64 = 300;

/// 기본 페이지 크기
const DEFAULT_PAGE_SIZE: usize = 20;

/// 환경 변수 키
const ENV_API_HOST: &str = "APP_API_HOST";
const ENV_API_PORT: &str = "APP_API_PORT";
const ENV_DB_URL: &str = "APP_DATABASE_URL";
```

---

## 8. DO / DON'T

### DO

```rust
// DO: 의미 있는 이름
fn calculate_shipping_fee(items: &[OrderItem], dest: &Address) -> Money { ... }
fn compute_discount_by_tier(tier: &MemberTier) -> f64 { ... }

// DO: 불리언 반환은 is/has/can/should 접두사
fn is_confirmed(&self) -> bool { ... }
fn can_cancel(&self) -> bool { ... }
fn should_apply_free_shipping(total: &Money) -> bool { ... }

// DO: 팩토리 메서드는 new/from/create
impl Order {
    pub fn new(customer_id: CustomerId, items: Vec<OrderItem>) -> Self { ... }
    pub fn from_dto(dto: &OrderDto) -> Result<Self, DomainError> { ... }
}
```

### DON'T

```rust
// DON'T: 의미 없는 이름
fn process(data: &str) -> bool { ... }    // 무엇을 처리?
fn check(x: i32) -> bool { ... }          // 무엇을 체크?
fn do_stuff() { ... }                     // 구체적 행동 명시

// DON'T: 일관성 없는 접미사
struct OrderDTO { ... }        // DTO 대신 Request/Response 사용
struct ProductModel { ... }    // Model 대신 Entity, Record 등 사용
struct CartManager { ... }     // Manager 대신 Service, Engine, Store 사용

// DON'T: 타입에 불필요한 접두사
struct IRepository { ... }       // I 접두사 금지 -- Rust는 trait 사용
struct AbstractService { ... }   // Abstract 접두사 금지
```

---

## 9. 체크리스트

- [ ] 파일명이 `snake_case.rs`인가?
- [ ] 구조체/열거형이 `PascalCase`인가?
- [ ] 함수/변수가 `snake_case`인가?
- [ ] 상수가 `SCREAMING_SNAKE_CASE`인가?
- [ ] 타입 접미사가 규칙에 맞는가? (`*Port`, `*Adapter`, `*Policy` 등)
- [ ] 함수 접두사가 규칙에 맞는가? (`is_*`, `can_*`, `build_*` 등)
- [ ] 약어가 허용 목록에 있는가?
- [ ] `utils.rs`, `helpers.rs` 같은 일반적 이름을 사용하지 않는가?
