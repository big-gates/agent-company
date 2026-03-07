# 통합 테스트 가이드

> **적용 범위**: `tests/` 디렉토리, Adapter 레이어 통합 테스트

---

## 1. 개요

통합 테스트는 여러 모듈이 함께 동작하는지 검증한다. HTTP 핸들러, WebSocket 연결, 파일 기반 영속성 등 외부 경계 근처의 동작을 테스트한다.

---

## 2. 디렉토리 구조

```
project/
├── src/           # 소스 코드
├── tests/         # 통합 테스트 (각 파일이 독립 바이너리)
│   ├── api_health_test.rs
│   ├── api_orders_test.rs
│   ├── ws_events_test.rs
│   ├── persistence_test.rs
│   └── common/
│       └── mod.rs              # 공유 테스트 유틸리티
└── Cargo.toml
```

---

## 3. HTTP 핸들러 통합 테스트

### 3-1. 테스트 서버 설정

```rust
// tests/common/mod.rs

use axum::Router;
use axum::body::Body;
use http::{Request, StatusCode};
use tower::ServiceExt;  // oneshot()

/// 테스트용 앱 인스턴스 생성
pub async fn create_test_app() -> Router {
    let config = test_config();
    let app_state = create_test_state(config).await;
    create_router(app_state)
}

/// 테스트용 설정
pub fn test_config() -> AppConfig {
    AppConfig {
        api_host: "127.0.0.1".into(),
        api_port: 0,  // 랜덤 포트
        ..Default::default()
    }
}
```

### 3-2. GET 엔드포인트 테스트

```rust
// tests/api_health_test.rs

mod common;

#[tokio::test]
async fn test_health_check_returns_200() {
    let app = common::create_test_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_health_check_response_body() {
    let app = common::create_test_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
}
```

### 3-3. POST 엔드포인트 테스트

```rust
// tests/api_orders_test.rs

mod common;

#[tokio::test]
async fn test_create_order_returns_201() {
    let app = common::create_test_app().await;

    let body = serde_json::json!({
        "customerId": "customer-1",
        "items": [
            { "productId": "p1", "quantity": 2, "price": 15000.0 }
        ]
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/orders")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn test_create_order_invalid_body_returns_400() {
    let app = common::create_test_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/orders")
                .header("content-type", "application/json")
                .body(Body::from("invalid json"))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
```

### 3-4. Path 파라미터 테스트

```rust
#[tokio::test]
async fn test_get_order_nonexistent_returns_404() {
    let app = common::create_test_app().await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/orders/nonexistent-id")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
```

---

## 4. WebSocket 통합 테스트

### 4-1. WebSocket 연결 테스트

```rust
// tests/ws_events_test.rs

use tokio_tungstenite::connect_async;
use futures::{SinkExt, StreamExt};

#[tokio::test]
async fn test_websocket_connection() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let app = common::create_test_app().await;
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let url = format!("ws://{}/ws/events", addr);
    let (ws_stream, response) = connect_async(&url).await.unwrap();

    assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);

    let (mut write, _read) = ws_stream.split();
    write.close().await.unwrap();
}
```

### 4-2. WebSocket 이벤트 수신 테스트

```rust
#[tokio::test]
async fn test_websocket_receives_event() {
    let (addr, _handle) = common::start_test_server().await;

    let url = format!("ws://{}/ws/events", addr);
    let (ws_stream, _) = connect_async(&url).await.unwrap();
    let (_write, mut read) = ws_stream.split();

    let event = tokio::time::timeout(
        Duration::from_secs(5),
        read.next(),
    ).await;

    assert!(event.is_ok(), "5초 내에 이벤트를 수신해야 한다");

    if let Ok(Some(Ok(msg))) = event {
        let text = msg.to_text().unwrap();
        let json: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(json["type"].is_string());
    }
}
```

---

## 5. 파일 기반 영속성 통합 테스트

### 5-1. 저장/로드 사이클

```rust
// tests/persistence_test.rs

use tempfile::tempdir;

#[tokio::test]
async fn test_persistence_save_and_load_order() {
    let temp = tempdir().unwrap();
    let repo = FileOrderRepository::new(temp.path().to_path_buf());

    // 저장
    let order = sample_order();
    let order_id = order.id().clone();
    repo.save(&order).await.unwrap();

    // 로드
    let loaded = repo.find_by_id(&order_id).await.unwrap();
    assert!(loaded.is_some());
    assert_eq!(loaded.unwrap().id(), &order_id);
}
```

### 5-2. 존재하지 않는 파일 처리

```rust
#[tokio::test]
async fn test_persistence_load_nonexistent_returns_none() {
    let temp = tempdir().unwrap();
    let repo = FileOrderRepository::new(temp.path().to_path_buf());

    let result = repo.find_by_id(&OrderId::new("nonexistent").unwrap()).await.unwrap();
    assert!(result.is_none());
}
```

---

## 6. 공유 테스트 유틸리티

```rust
// tests/common/mod.rs

use std::sync::Arc;
use tokio::net::TcpListener;

/// 테스트 서버를 시작하고 (주소, 핸들)을 반환한다
pub async fn start_test_server() -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let app = create_test_app().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    tokio::time::sleep(Duration::from_millis(100)).await;
    (addr, handle)
}

/// POST 요청 헬퍼
pub async fn post_json(
    app: &Router,
    uri: &str,
    body: &serde_json::Value,
) -> http::Response<Body> {
    app.clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap()
}

/// 응답 본문을 JSON으로 파싱
pub async fn response_json(response: http::Response<Body>) -> serde_json::Value {
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}
```

---

## 7. 테스트 격리

### 7-1. 파일 시스템 격리

```rust
// 각 테스트는 독립된 임시 디렉토리를 사용한다
#[tokio::test]
async fn test_isolated_workspace() {
    let temp = tempdir().unwrap();  // 테스트 종료 시 자동 삭제
    // 이 temp 디렉토리 안에서만 작업
}
```

### 7-2. 포트 격리

```rust
// 포트 0을 사용하여 OS가 랜덤 포트를 할당한다
let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
let addr = listener.local_addr().unwrap();
```

### 7-3. 상태 격리

```rust
// 각 테스트는 독립된 AppState를 생성한다
#[tokio::test]
async fn test_independent_state() {
    let state = Arc::new(AppState::new_for_test());
    // 다른 테스트와 상태를 공유하지 않는다
}
```

---

## 8. 실행 방법

```bash
# 전체 통합 테스트
cargo test --test '*'

# 특정 통합 테스트 파일
cargo test --test api_health_test
cargo test --test persistence_test

# 특정 테스트 함수
cargo test --test api_orders_test test_create_order_returns_201

# 출력 포함
cargo test --test ws_events_test -- --nocapture
```

---

## 9. DO / DON'T

### DO

| 패턴 | 설명 |
|---|---|
| `tempdir()` 사용 | 파일 시스템 테스트는 임시 디렉토리에서 |
| 포트 0 사용 | 포트 충돌 방지 |
| 타임아웃 설정 | WebSocket 테스트에 `tokio::time::timeout` 사용 |
| 공유 유틸리티 | `tests/common/mod.rs`에 헬퍼 함수 집중 |
| 독립 상태 | 각 테스트가 독립된 AppState 사용 |

### DON'T

| 패턴 | 이유 |
|---|---|
| 고정 포트 사용 | 동시 테스트 실행 시 충돌 |
| 실제 파일 경로 사용 | 환경 의존성 -- 임시 디렉토리 사용 |
| 테스트 간 상태 공유 | 실행 순서에 따라 결과 변경 |
| 타임아웃 없는 `await` | 무한 대기 가능 |
| 외부 서비스 직접 호출 | 네트워크 의존 -- Mock 사용 |

---

## 10. 체크리스트

- [ ] 통합 테스트가 `tests/` 디렉토리에 위치하는가?
- [ ] 파일 시스템 테스트가 `tempdir()`를 사용하는가?
- [ ] 서버 테스트가 포트 0을 사용하는가?
- [ ] WebSocket 테스트에 타임아웃이 설정되어 있는가?
- [ ] 각 테스트가 독립적으로 실행 가능한가?
- [ ] 공유 유틸리티가 `tests/common/mod.rs`에 있는가?
- [ ] 정상/비정상 케이스를 모두 테스트하는가?
- [ ] `cargo test --test '*'`이 통과하는가?
