# 패키지 구조 가이드

> **적용 범위**: `mcp-server/src/` 전체 디렉토리 구조

---

## 1. 전체 디렉토리 트리

```
src/
├── main.rs                          # 진입점 (#[tokio::main])
│
├── domain/                          # 핵심 비즈니스 도메인
│   └── runtime/
│       ├── mod.rs                   # 모듈 선언
│       ├── entities.rs              # 도메인 엔티티
│       ├── services.rs              # 도메인 서비스 (상태 없는 비즈니스 규칙)
│       ├── agent_instruction.rs     # 에이전트 지시 정책
│       ├── rag_context_policy.rs    # RAG 컨텍스트 정책
│       ├── instruction_policy.rs    # 지시 정책
│       └── context_budget_policy/   # 컨텍스트 예산 정책
│           ├── model.rs             # 모델 정의
│           └── catalog.rs           # 카탈로그
│
├── application/                     # 애플리케이션 서비스 레이어
│   ├── ports/
│   │   └── outbound.rs              # 아웃바운드 포트 trait + 공유 구조체
│   ├── dto/
│   │   ├── runtime.rs               # HTTP 요청/응답 DTO
│   │   └── envelope.rs              # WebSocket 메시지 엔벨로프
│   ├── errors.rs                    # 애플리케이션 에러 타입
│   └── usecases/
│       ├── runtime_control.rs       # 메인 오케스트레이션 로직
│       └── runtime_control/         # 서브 모듈 (기능별 분리)
│           ├── auto_stage_executor.rs
│           ├── stage_prompting.rs
│           ├── rag_context.rs
│           ├── reflection_engine.rs
│           ├── experience_store.rs
│           ├── reasoning_engine.rs
│           ├── organization_routing.rs
│           ├── member_score_policy.rs
│           ├── directive_routing.rs
│           ├── project_analyzer.rs
│           ├── approval.rs
│           ├── reporting.rs
│           ├── follow_up.rs
│           ├── command_execution.rs
│           ├── workstream_agent.rs
│           ├── team_templates.rs
│           ├── policy.rs
│           ├── agent_docs.rs
│           ├── archive.rs
│           ├── runtime_environment.rs
│           ├── knowledge_manifest.rs
│           └── bounded_contexts/
│               ├── task_lifecycle.rs
│               ├── directive_lifecycle.rs
│               ├── directive_contract.rs
│               └── member_scoring.rs
│
├── adapters/                        # 외부 세계 연결
│   ├── inbound/
│   │   ├── http/
│   │   │   └── mod.rs               # Axum HTTP 핸들러 + 라우터
│   │   └── websocket/
│   │       └── mod.rs               # WebSocket 핸들러
│   └── outbound/
│       ├── persistence/
│       │   └── mod.rs               # 파일 기반 상태 저장
│       └── llm/
│           └── mod.rs               # LLM CLI 실행
│
└── infrastructure/                  # 인프라 관심사
    ├── config/
    │   └── mod.rs                   # AppConfig (환경 변수 기반)
    ├── bootstrap/
    │   └── mod.rs                   # 런타임 초기화, 서버 구동
    └── observability/
        └── mod.rs                   # 로깅, 트레이싱 설정
```

---

## 2. 레이어별 규칙

### 2-1. `main.rs`

| 항목 | 설명 |
|---|---|
| 역할 | 애플리케이션 진입점 |
| 매크로 | `#[tokio::main]` |
| 책임 | 설정 로드 -> 부트스트랩 -> 서버 구동 |
| 의존 | `infrastructure`, `adapters`, `application` 모두 접근 가능 |

```rust
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::from_env();
    let app = bootstrap::initialize(config).await?;
    bootstrap::run_server(app).await?;
    Ok(())
}
```

---

### 2-2. `domain/` -- 핵심 비즈니스 도메인

| 제약 | 설명 |
|---|---|
| 의존성 | `std` + 순수 crate만 (serde 최소화) |
| 금지 | `application`, `adapters`, `infrastructure` 참조 불가 |
| 비동기 | 도메인 로직은 가급적 동기 함수로 작성 |

---

### 2-3. `application/` -- 애플리케이션 서비스

| 제약 | 설명 |
|---|---|
| 의존성 | `domain` 참조 가능 |
| 금지 | `adapters`, `infrastructure` 직접 참조 불가 |
| 외부 연동 | `ports/outbound.rs`의 trait을 통해서만 |

---

### 2-4. `adapters/` -- 외부 연결

| 제약 | 설명 |
|---|---|
| 의존성 | `domain`, `application` 참조 가능 |
| 금지 | `infrastructure` 직접 참조 불가 |
| 역할 | 외부 기술을 Application Port에 연결 |

---

### 2-5. `infrastructure/` -- 인프라 관심사

| 제약 | 설명 |
|---|---|
| 의존성 | 모든 레이어 참조 가능 |
| 역할 | 애플리케이션 구동에 필요한 기반 관심사 |

---

## 3. 모듈 추가 규칙

### 3-1. 새 파일 추가 시

1. 해당 디렉토리의 `mod.rs`에 `pub mod <module_name>;` 추가
2. 레이어 의존성 규칙 준수 확인
3. 인라인 테스트 모듈 `#[cfg(test)] mod tests` 포함

### 3-2. 파일이 커지면 디렉토리로 승격

```
# Before
domain/order/entities.rs  (2000줄 이상)

# After
domain/order/entities/
├── mod.rs           # pub use로 재수출
├── order.rs
├── order_item.rs
└── order_status.rs
```

### 3-3. 새 Bounded Context 추가

`application/usecases/<주요모듈>/bounded_contexts/` 하위에 파일을 추가하고, `bounded_contexts/mod.rs`에 등록한다.

---

## 4. 체크리스트

- [ ] 새 파일이 올바른 레이어에 위치하는가?
- [ ] 해당 `mod.rs`에 모듈이 등록되었는가?
- [ ] 레이어 간 의존성 방향이 올바른가? (domain <- application <- adapters <- infrastructure)
- [ ] 파일명이 `snake_case`인가?
- [ ] 파일이 500줄 이상이면 분리를 고려했는가?
- [ ] 인라인 테스트 모듈이 포함되어 있는가?
