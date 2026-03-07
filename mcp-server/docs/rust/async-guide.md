# 비동기 프로그래밍 (Tokio) 가이드

> **적용 범위**: 전체 -- 특히 `infrastructure/`, `adapters/`, `application/usecases/`

---

## 1. 개요

**Tokio**를 비동기 런타임으로 사용한다. 모든 I/O 작업은 `async fn`으로 선언하며, 블로킹 호출은 금지한다.

---

## 2. 기본 규칙

| 규칙 | 설명 |
|---|---|
| 런타임 | `#[tokio::main]` (main.rs) |
| I/O 함수 | 반드시 `async fn` |
| 파일 I/O | `tokio::fs` 사용 (`std::fs` 금지) |
| 프로세스 실행 | `tokio::process::Command` 사용 |
| 네트워크 | `tokio::net` 사용 |
| 슬립 | `tokio::time::sleep` 사용 (`std::thread::sleep` 금지) |
| 테스트 | `#[tokio::test]` |

---

## 3. `async fn` 패턴

### 3-1. 기본 비동기 함수

```rust
use tokio::fs;

/// 파일에서 설정을 읽는다
pub async fn load_config(path: &str) -> Result<AppConfig, AppError> {
    let content = fs::read_to_string(path)
        .await
        .map_err(|e| AppError::Io(e.to_string()))?;

    let config: AppConfig = serde_json::from_str(&content)
        .map_err(|e| AppError::Deserialization(e.to_string()))?;

    Ok(config)
}
```

### 3-2. 비동기 함수 체이닝

```rust
pub async fn initialize_workspace(workdir: &str) -> Result<InitResult, AppError> {
    ensure_directory(workdir).await?;
    let config = load_config(&format!("{}/config.json", workdir)).await?;
    let resources = extract_resources(workdir).await?;
    Ok(InitResult { config, resources })
}
```

---

## 4. `tokio::spawn` -- 백그라운드 작업

### 4-1. Fire-and-Forget

```rust
/// 비동기 작업을 백그라운드에서 실행 (결과를 기다리지 않음)
pub fn trigger_background_sync(workdir: String) {
    tokio::spawn(async move {
        if let Err(e) = sync_data(&workdir).await {
            tracing::warn!("동기화 실패: {}", e);
        }
    });
}
```

### 4-2. 핸들 관리

```rust
/// 백그라운드 작업의 결과를 나중에 확인한다
pub async fn start_analysis(data: String) -> tokio::task::JoinHandle<Result<Report, AppError>> {
    tokio::spawn(async move {
        analyze(&data).await
    })
}

// 나중에 결과 확인
match handle.await {
    Ok(Ok(report)) => use_report(report),
    Ok(Err(e)) => tracing::warn!("분석 실패: {}", e),
    Err(e) => tracing::error!("작업 패닉: {}", e),
}
```

### 4-3. 주의사항

```rust
// DO: 소유권을 move로 이전
let data = data.clone();  // clone 후 move
tokio::spawn(async move {
    process(&data).await;
});

// DON'T: 참조를 spawn에 전달 (컴파일 에러)
// tokio::spawn(async {
//     process(&data).await;  // 'static 수명 불만족
// });
```

---

## 5. `tokio::join!` -- 병렬 실행

### 5-1. 두 작업 병렬 실행

```rust
use tokio::join;

/// 주문 정보와 결제 내역을 동시에 조회한다
pub async fn load_order_detail(order_id: &OrderId) -> OrderDetail {
    let (order_result, payment_result) = join!(
        load_order(order_id),
        load_payment_history(order_id),
    );

    OrderDetail {
        order: order_result.ok(),
        payments: payment_result.ok(),
    }
}
```

### 5-2. 여러 작업 병렬 실행 (`join_all`)

```rust
use futures::future::join_all;

/// 여러 상품의 재고를 동시에 확인한다
pub async fn check_all_stock(
    product_ids: Vec<ProductId>,
) -> Vec<Result<StockInfo, AppError>> {
    let futures: Vec<_> = product_ids
        .into_iter()
        .map(|pid| check_stock(pid))
        .collect();

    join_all(futures).await
}
```

---

## 6. `tokio::select!` -- 경쟁 실행

### 6-1. 타임아웃 패턴

```rust
use tokio::time::{sleep, Duration};

/// 외부 API 호출에 타임아웃을 적용한다
pub async fn fetch_with_timeout(
    url: &str,
    timeout: Duration,
) -> Result<Response, AppError> {
    tokio::select! {
        result = fetch(url) => {
            result
        }
        _ = sleep(timeout) => {
            Err(AppError::Timeout(format!("{}초 타임아웃 초과", timeout.as_secs())))
        }
    }
}
```

### 6-2. 취소 가능한 루프

```rust
use tokio::sync::watch;

/// 정지 신호를 받으면 종료하는 루프
pub async fn processing_loop(
    mut shutdown_rx: watch::Receiver<bool>,
    interval_ms: u64,
) {
    loop {
        tokio::select! {
            _ = sleep(Duration::from_millis(interval_ms)) => {
                process_pending().await;
            }
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    tracing::info!("루프 정지");
                    break;
                }
            }
        }
    }
}
```

---

## 7. 채널 패턴

### 7-1. `broadcast` -- 이벤트 버스

```rust
use tokio::sync::broadcast;

pub struct EventBus<E: Clone + Send + 'static> {
    sender: broadcast::Sender<E>,
}

impl<E: Clone + Send + 'static> EventBus<E> {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self { sender }
    }

    pub fn publish(&self, event: E) {
        let _ = self.sender.send(event);  // 수신자 없으면 무시
    }

    pub fn subscribe(&self) -> broadcast::Receiver<E> {
        self.sender.subscribe()
    }
}
```

### 7-2. `mpsc` -- 작업 큐

```rust
use tokio::sync::mpsc;

pub async fn start_worker<T: Send + 'static>(
    handler: impl Fn(T) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + 'static,
) -> mpsc::Sender<T> {
    let (tx, mut rx) = mpsc::channel::<T>(100);

    tokio::spawn(async move {
        while let Some(item) = rx.recv().await {
            handler(item).await;
        }
    });

    tx
}
```

### 7-3. `watch` -- 상태 공유

```rust
use tokio::sync::watch;

pub struct StatusWatch {
    sender: watch::Sender<ServiceStatus>,
}

impl StatusWatch {
    pub fn new() -> (Self, watch::Receiver<ServiceStatus>) {
        let (sender, receiver) = watch::channel(ServiceStatus::Starting);
        (Self { sender }, receiver)
    }

    pub fn update(&self, status: ServiceStatus) {
        let _ = self.sender.send(status);
    }
}
```

---

## 8. `RwLock` -- 공유 상태

### 8-1. `tokio::sync::RwLock`

```rust
use std::sync::Arc;
use tokio::sync::RwLock;

pub type SharedState<T> = Arc<RwLock<T>>;

/// 읽기 -- 여러 태스크가 동시에 읽을 수 있다
pub async fn get_count(state: &SharedState<AppState>) -> usize {
    let guard = state.read().await;
    guard.items.len()
}

/// 쓰기 -- 한 태스크만 쓸 수 있다
pub async fn add_item(state: &SharedState<AppState>, item: Item) {
    let mut guard = state.write().await;
    guard.items.push(item);
}
```

### 8-2. 락 범위 최소화

```rust
// DO: 락을 짧게 잡는다
pub async fn get_item_count(state: &SharedState<AppState>) -> usize {
    let guard = state.read().await;
    guard.items.len()
    // guard가 여기서 drop됨
}

// DON'T: 락을 잡은 채 await
pub async fn bad_pattern(state: &SharedState<AppState>) {
    let guard = state.read().await;
    // 금지! 락을 잡은 채 다른 async 작업 수행
    // some_async_operation().await;  // 데드락 위험
    drop(guard);  // 먼저 해제
    some_async_operation().await;  // 그 다음 await
}
```

---

## 9. 프로세스 실행

### 9-1. `tokio::process::Command`

```rust
use tokio::process::Command;

/// CLI 명령을 비동기로 실행한다
pub async fn run_command(
    program: &str,
    args: &[String],
    workdir: &str,
    timeout: Duration,
) -> Result<CommandOutput, AppError> {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(workdir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| AppError::ExternalService(format!("{} 실행 실패: {}", program, e)))?;

    let output = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .map_err(|_| AppError::Timeout(format!("{}초 타임아웃", timeout.as_secs())))?
        .map_err(|e| AppError::ExternalService(e.to_string()))?;

    Ok(CommandOutput {
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        exit_code: output.status.code().unwrap_or(-1),
    })
}
```

### 9-2. stdout 스트리밍

```rust
use tokio::io::{AsyncBufReadExt, BufReader};

/// CLI 출력을 라인별로 스트리밍한다
pub async fn stream_output(
    program: &str,
    args: &[String],
    on_line: impl Fn(&str),
) -> Result<String, AppError> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| AppError::ExternalService(e.to_string()))?;

    let stdout = child.stdout.take()
        .ok_or_else(|| AppError::Internal("stdout 캡처 실패".into()))?;

    let mut reader = BufReader::new(stdout).lines();
    let mut full_output = String::new();

    while let Ok(Some(line)) = reader.next_line().await {
        full_output.push_str(&line);
        full_output.push('\n');
        on_line(&line);
    }

    Ok(full_output)
}
```

---

## 10. 구조적 동시성

### 10-1. JoinSet

```rust
use tokio::task::JoinSet;

/// 여러 작업을 병렬로 실행하고 결과를 수집한다
pub async fn process_batch(
    items: Vec<Item>,
) -> Vec<Result<ProcessedItem, AppError>> {
    let mut set = JoinSet::new();

    for item in items {
        set.spawn(async move {
            process_item(item).await
        });
    }

    let mut results = Vec::new();
    while let Some(result) = set.join_next().await {
        match result {
            Ok(output) => results.push(output),
            Err(e) => results.push(Err(AppError::Internal(format!("작업 패닉: {}", e)))),
        }
    }

    results
}
```

### 10-2. 주기적 작업

```rust
/// 주기적으로 상태를 갱신한다
pub async fn periodic_refresh(
    interval_secs: u64,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut interval = tokio::time::interval(Duration::from_secs(interval_secs));

    loop {
        tokio::select! {
            _ = interval.tick() => {
                match refresh_state().await {
                    Ok(_) => tracing::debug!("상태 갱신 완료"),
                    Err(e) => tracing::warn!("상태 갱신 실패: {}", e),
                }
            }
            _ = shutdown.changed() => {
                if *shutdown.borrow() { break; }
            }
        }
    }
}
```

---

## 11. DO / DON'T 종합

### DO

| 패턴 | 예시 |
|---|---|
| `tokio::fs` 사용 | `tokio::fs::read_to_string(path).await` |
| `tokio::process::Command` 사용 | `Command::new("git").args(&["status"]).spawn()` |
| `tokio::time::sleep` 사용 | `sleep(Duration::from_secs(1)).await` |
| 타임아웃 적용 | `tokio::time::timeout(dur, future).await` |
| 락 범위 최소화 | `{ let g = state.read().await; g.len() }` |
| `clone` 후 `move` | `let d = data.clone(); tokio::spawn(async move { ... })` |
| 에러 전파 | `file.read().await.map_err(|e| AppError::Io(e.to_string()))?` |

### DON'T

| 패턴 | 이유 | 대안 |
|---|---|---|
| `std::fs::read_to_string` | 블로킹 -- 런타임 차단 | `tokio::fs::read_to_string` |
| `std::thread::sleep` | 블로킹 | `tokio::time::sleep` |
| `std::process::Command` | 블로킹 | `tokio::process::Command` |
| 락 잡은 채 `.await` | 데드락 위험 | 락 해제 후 await |
| `unwrap()` in async | 패닉 -> 태스크 종료 | `?` + `Result` |
| 무한 `.await` (타임아웃 없음) | 영원히 멈출 수 있음 | `tokio::time::timeout` |

---

## 12. 체크리스트

- [ ] 모든 I/O 함수가 `async fn`인가?
- [ ] `std::fs` 대신 `tokio::fs`를 사용하는가?
- [ ] `std::process::Command` 대신 `tokio::process::Command`를 사용하는가?
- [ ] `std::thread::sleep` 대신 `tokio::time::sleep`을 사용하는가?
- [ ] `tokio::spawn`에 `move` 클로저를 사용하고, 필요한 값을 `clone`했는가?
- [ ] 락(`RwLock`)을 잡은 채 `.await`하지 않는가?
- [ ] 외부 호출에 타임아웃이 적용되어 있는가?
- [ ] 테스트에 `#[tokio::test]`를 사용하는가?
- [ ] `unwrap()` / `expect()` 없이 `?` 연산자를 사용하는가?
