# 에러 핸들링 가이드

> **적용 범위**: `application/errors.rs`, 모든 핸들러 및 UseCase

---

## 1. 개요

계층화된 에러 타입을 사용한다. Domain 에러 -> Application 에러 -> HTTP 응답으로 변환되며, `?` 연산자를 통해 자연스럽게 전파된다.

---

## 2. 에러 계층 구조

| 레이어 | 에러 타입 | 변환 방향 | 최종 형태 |
|---|---|---|---|
| Domain | `DomainError` | `From<DomainError> for AppError` | -- |
| Application | `AppError` | `IntoResponse for AppError` | HTTP 응답 |
| Adapter (HTTP) | HTTP Response | -- | `StatusCode + JSON body` |

---

## 3. 에러 타입 정의

### 3-1. Domain 에러

```rust
// domain/order/entities.rs

#[derive(Debug, Clone)]
pub enum DomainError {
    /// 유효하지 않은 상태 전환
    InvalidTransition { from: OrderStatus, to: OrderStatus },
    /// 유효하지 않은 ID
    InvalidId(String),
    /// 비즈니스 불변식 위반
    InvariantViolation(String),
    /// 빈 주문
    EmptyOrder,
    /// 음수 금액
    NegativeAmount,
}

impl std::fmt::Display for DomainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidTransition { from, to } => {
                write!(f, "{}에서 {}로 전환할 수 없습니다", from.as_str(), to.as_str())
            }
            Self::InvalidId(id) => write!(f, "유효하지 않은 ID: {}", id),
            Self::InvariantViolation(msg) => write!(f, "불변식 위반: {}", msg),
            Self::EmptyOrder => write!(f, "주문에 상품이 없습니다"),
            Self::NegativeAmount => write!(f, "금액은 0 이상이어야 합니다"),
        }
    }
}

impl std::error::Error for DomainError {}
```

### 3-2. Application 에러

```rust
// application/errors.rs

#[derive(Debug)]
pub enum AppError {
    // --- 클라이언트 에러 (4xx) ---
    /// 입력 유효성 검증 실패 -> 400
    Validation(String),
    /// 리소스를 찾을 수 없음 -> 404
    NotFound(String),
    /// 권한 부족 -> 403
    Forbidden(String),
    /// 충돌 (동시 수정 등) -> 409
    Conflict(String),

    // --- 도메인 에러 -> 적절한 상태 코드로 매핑 ---
    /// 도메인 규칙 위반 -> 422
    DomainError(String),
    /// 비즈니스 규칙 위반 -> 422
    BusinessRule(String),

    // --- 서버 에러 (5xx) ---
    /// I/O 에러 -> 500
    Io(String),
    /// 직렬화 에러 -> 500
    Serialization(String),
    /// 역직렬화 에러 -> 400 또는 500
    Deserialization(String),
    /// 외부 서비스 에러 -> 502
    ExternalService(String),
    /// 타임아웃 -> 504
    Timeout(String),
    /// 내부 에러 -> 500
    Internal(String),
}
```

---

## 4. HTTP 응답 변환 (IntoResponse)

### 4-1. AppError -> HTTP Response

```rust
use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, error_type, message) = match &self {
            // 4xx
            AppError::Validation(msg) => (StatusCode::BAD_REQUEST, "VALIDATION_ERROR", msg.clone()),
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, "NOT_FOUND", msg.clone()),
            AppError::Forbidden(msg) => (StatusCode::FORBIDDEN, "FORBIDDEN", msg.clone()),
            AppError::Conflict(msg) => (StatusCode::CONFLICT, "CONFLICT", msg.clone()),
            AppError::DomainError(msg) => (StatusCode::UNPROCESSABLE_ENTITY, "DOMAIN_ERROR", msg.clone()),
            AppError::BusinessRule(msg) => (StatusCode::UNPROCESSABLE_ENTITY, "BUSINESS_RULE", msg.clone()),
            AppError::Deserialization(msg) => (StatusCode::BAD_REQUEST, "DESERIALIZATION_ERROR", msg.clone()),

            // 5xx
            AppError::Io(msg) => {
                tracing::error!("I/O 에러: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, "IO_ERROR", "내부 서버 에러".into())
            }
            AppError::Serialization(msg) => {
                tracing::error!("직렬화 에러: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, "SERIALIZATION_ERROR", "내부 서버 에러".into())
            }
            AppError::ExternalService(msg) => {
                tracing::error!("외부 서비스 에러: {}", msg);
                (StatusCode::BAD_GATEWAY, "EXTERNAL_SERVICE_ERROR", msg.clone())
            }
            AppError::Timeout(msg) => {
                tracing::warn!("타임아웃: {}", msg);
                (StatusCode::GATEWAY_TIMEOUT, "TIMEOUT", msg.clone())
            }
            AppError::Internal(msg) => {
                tracing::error!("내부 에러: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR", "내부 서버 에러".into())
            }
        };

        let body = serde_json::json!({
            "error": {
                "type": error_type,
                "message": message,
            }
        });

        (status, Json(body)).into_response()
    }
}
```

### 4-2. 에러 응답 JSON 형식

```json
{
    "error": {
        "type": "VALIDATION_ERROR",
        "message": "customerId 필드가 누락되었습니다"
    }
}
```

---

## 5. 에러 변환 (From 구현)

### 5-1. DomainError -> AppError

```rust
impl From<DomainError> for AppError {
    fn from(err: DomainError) -> Self {
        match err {
            DomainError::InvalidTransition { .. } => AppError::DomainError(err.to_string()),
            DomainError::InvalidId(_) => AppError::Validation(err.to_string()),
            DomainError::InvariantViolation(_) => AppError::DomainError(err.to_string()),
            DomainError::EmptyOrder => AppError::Validation(err.to_string()),
            DomainError::NegativeAmount => AppError::Validation(err.to_string()),
        }
    }
}
```

### 5-2. 표준 라이브러리 에러 -> AppError

```rust
impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        match err.kind() {
            std::io::ErrorKind::NotFound => AppError::NotFound(err.to_string()),
            std::io::ErrorKind::PermissionDenied => AppError::Forbidden(err.to_string()),
            _ => AppError::Io(err.to_string()),
        }
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        if err.is_data() || err.is_syntax() {
            AppError::Deserialization(err.to_string())
        } else {
            AppError::Serialization(err.to_string())
        }
    }
}
```

---

## 6. 에러 전파 패턴

### 6-1. `?` 연산자 체이닝

```rust
pub async fn load_and_process(path: &str) -> Result<ProcessResult, AppError> {
    // std::io::Error -> AppError (From 구현)
    let content = tokio::fs::read_to_string(path).await?;

    // serde_json::Error -> AppError (From 구현)
    let data: OrderData = serde_json::from_str(&content)?;

    // DomainError -> AppError (From 구현)
    let order = Order::create(data.customer_id, data.items)?;

    Ok(ProcessResult::from(order))
}
```

### 6-2. `map_err`로 컨텍스트 추가

```rust
pub async fn load_config(path: &str) -> Result<AppConfig, AppError> {
    let content = tokio::fs::read_to_string(path)
        .await
        .map_err(|e| AppError::Io(format!("설정 파일 읽기 실패 ({}): {}", path, e)))?;

    let config: AppConfig = serde_json::from_str(&content)
        .map_err(|e| AppError::Deserialization(format!("설정 파싱 실패: {}", e)))?;

    Ok(config)
}
```

### 6-3. 핸들러에서의 에러 전파

```rust
/// 핸들러는 UseCase의 에러를 그대로 전파한다
pub async fn create_order(
    State(state): State<Arc<AppState>>,
    Json(request): Json<PlaceOrderRequest>,
) -> Result<(StatusCode, Json<PlaceOrderResponse>), AppError> {
    // UseCase가 반환한 AppError가 자동으로 HTTP 응답으로 변환됨
    let response = usecases::place_order(&*state.order_repo, &*state.payment, request).await?;
    Ok((StatusCode::CREATED, Json(response)))
}
```

---

## 7. 상태 코드 매핑 요약

| AppError 변형 | HTTP 상태 코드 | 설명 |
|---|---|---|
| `Validation` | 400 Bad Request | 입력 유효성 실패 |
| `Deserialization` | 400 Bad Request | JSON 파싱 실패 |
| `Forbidden` | 403 Forbidden | 권한 부족 |
| `NotFound` | 404 Not Found | 리소스 없음 |
| `Conflict` | 409 Conflict | 동시 수정 충돌 |
| `DomainError` | 422 Unprocessable Entity | 도메인 규칙 위반 |
| `BusinessRule` | 422 Unprocessable Entity | 비즈니스 규칙 위반 |
| `Io` | 500 Internal Server Error | 파일 I/O 실패 |
| `Serialization` | 500 Internal Server Error | 직렬화 실패 |
| `Internal` | 500 Internal Server Error | 기타 내부 에러 |
| `ExternalService` | 502 Bad Gateway | 외부 서비스 실패 |
| `Timeout` | 504 Gateway Timeout | 타임아웃 |

---

## 8. 로깅 규칙

```rust
// 5xx 에러: error! 레벨로 기록 (운영팀 알림 대상)
tracing::error!("I/O 에러: {}", msg);

// 4xx 에러: warn! 또는 로깅 안 함 (클라이언트 잘못)
tracing::warn!("타임아웃: {}", msg);
// Validation, NotFound 등은 별도 로깅 불필요

// DON'T: 내부 구현 세부사항을 클라이언트에 노출
// AppError::Internal(format!("DB URL: {}", db_url))  // 금지!

// DO: 일반적 메시지를 클라이언트에, 상세 로그는 서버에
tracing::error!("DB 연결 실패: {}", conn_str);
AppError::Internal("내부 서버 에러".into())
```

---

## 9. 테스트에서의 에러 검증

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_error_validation_returns_400() {
        let err = AppError::Validation("test".into());
        let response = err.into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[test]
    fn test_app_error_not_found_returns_404() {
        let err = AppError::NotFound("test".into());
        let response = err.into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn test_domain_error_converts_to_app_error() {
        let domain_err = DomainError::EmptyOrder;
        let app_err: AppError = domain_err.into();
        assert!(matches!(app_err, AppError::Validation(_)));
    }

    #[tokio::test]
    async fn test_handler_propagates_not_found() {
        let app = create_test_app().await;
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/orders/nonexistent")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body = response_json(response).await;
        assert_eq!(body["error"]["type"], "NOT_FOUND");
    }
}
```

---

## 10. DO / DON'T

### DO

```rust
// DO: 구체적 에러 메시지
AppError::Validation("customerId 필드는 비어 있을 수 없습니다".into())
AppError::NotFound(format!("주문 {}을(를) 찾을 수 없습니다", order_id))

// DO: map_err로 컨텍스트 추가
tokio::fs::read_to_string(path).await
    .map_err(|e| AppError::Io(format!("{} 읽기 실패: {}", path, e)))?;

// DO: From 구현으로 자동 변환
impl From<DomainError> for AppError { ... }

// DO: 5xx 에러는 서버 로그에 상세히, 클라이언트에는 일반적으로
tracing::error!("상세 에러: {:?}", internal_err);
return Err(AppError::Internal("내부 서버 에러".into()));
```

### DON'T

```rust
// DON'T: unwrap() 사용
let data = serde_json::from_str(&content).unwrap();  // 금지!

// DON'T: panic!() 사용
panic!("예상치 못한 상태");  // 금지!

// DON'T: 모든 에러를 500으로 처리
Err(AppError::Internal(err.to_string()))  // 구체적 타입 선택!

// DON'T: 에러 무시
let _ = save_order(order).await;  // 중요한 작업의 에러 무시 금지!

// DON'T: 민감 정보 노출
AppError::Internal(format!("API 키: {}", api_key));  // 금지!
```

---

## 11. 체크리스트

- [ ] `unwrap()` / `expect()` / `panic!()` 없이 에러를 처리하는가?
- [ ] `AppError`의 적절한 변형을 사용하는가?
- [ ] 5xx 에러는 `tracing::error!`로 기록하는가?
- [ ] 클라이언트에 민감 정보가 노출되지 않는가?
- [ ] `From` 트레잇 구현으로 `?` 연산자가 동작하는가?
- [ ] 에러 메시지가 구체적이고 디버깅에 도움이 되는가?
- [ ] 에러 응답 JSON 형식이 일관적인가?
- [ ] 테스트에서 에러 케이스를 검증하는가?
