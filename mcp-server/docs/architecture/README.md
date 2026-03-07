# 아키텍처 개요

## 1. 소개

Rust/Axum 기반 백엔드에서 사용하는 **Hexagonal Architecture**(Ports & Adapters) + **Clean Architecture** + **DDD** 레이어 구조를 설명한다.

---

## 2. 레이어 구조

| 레이어 | 경로 | 역할 | 의존 방향 |
|---|---|---|---|
| **Domain** | `src/domain/` | 핵심 비즈니스 모델, 엔티티, 서비스, 정책 | 없음 (최내부) |
| **Application** | `src/application/` | 유스케이스 오케스트레이션, DTO, 포트 정의 | Domain만 의존 |
| **Adapters** | `src/adapters/` | 외부 세계와의 연결 (HTTP, DB, 외부 API) | Application, Domain 의존 |
| **Infrastructure** | `src/infrastructure/` | 앱 설정, 부트스트랩, 로깅/트레이싱 | 모든 레이어 접근 가능 |

**의존성 방향: 바깥 -> 안쪽 (infrastructure -> adapters -> application -> domain)**

---

## 3. 레이어별 책임

| 레이어 | 포함하는 것 | 포함하지 않는 것 |
|---|---|---|
| **Domain** | 엔티티, 값 객체, 도메인 서비스, 정책, 도메인 이벤트 | 프레임워크 의존, I/O, DTO |
| **Application** | UseCase 함수, DTO, Port trait, AppError | 비즈니스 규칙 직접 구현, Adapter 참조 |
| **Adapters** | HTTP 핸들러, DB 구현, 외부 API 클라이언트 | 비즈니스 로직, Infrastructure 참조 |
| **Infrastructure** | AppConfig, Bootstrap, Observability | 비즈니스 로직 |

---

## 4. 의존성 매트릭스

| From \ To | `domain` | `application` | `adapters` | `infrastructure` |
|---|---|---|---|---|
| **domain** | -- | 금지 | 금지 | 금지 |
| **application** | OK | -- | 금지 | 금지 |
| **adapters** | OK | OK | -- | 금지 |
| **infrastructure** | OK | OK | OK | -- |

```rust
// OK: application -> domain
use crate::domain::order::entities::Order;

// 금지: domain -> application
// use crate::application::dto::order::OrderDto;

// 금지: application -> adapters
// use crate::adapters::outbound::persistence::PostgresAdapter;
```

---

## 5. 핵심 흐름 (요청 처리)

| 단계 | 레이어 | 행위 |
|---|---|---|
| 1 | Inbound Adapter | HTTP 요청 수신, DTO 추출 |
| 2 | Application UseCase | 입력 검증, Port를 통해 상태 조회 |
| 3 | Domain | 비즈니스 규칙 실행, 상태 변경 |
| 4 | Application UseCase | Port를 통해 결과 저장 |
| 5 | Inbound Adapter | 응답 DTO 변환, HTTP 응답 반환 |

---

## 6. 문서 색인

| 카테고리 | 문서 | 설명 |
|---|---|---|
| 아키텍처 | [이 문서](./README.md) | 전체 구조 개요 |
| 아키텍처 | [hexagonal-guide.md](./hexagonal-guide.md) | Ports & Adapters 패턴 |
| 아키텍처 | [package-structure.md](./package-structure.md) | 디렉토리 구조 |
| 도메인 | [ddd-guide.md](../domain/ddd-guide.md) | DDD 전술적 패턴 |
| 도메인 | [usecase-guide.md](../domain/usecase-guide.md) | UseCase 패턴 |
| 테스트 | [tdd-guide.md](../testing/tdd-guide.md) | TDD 사이클 |
| 테스트 | [unit-test-guide.md](../testing/unit-test-guide.md) | 단위 테스트 |
| 테스트 | [integration-test-guide.md](../testing/integration-test-guide.md) | 통합 테스트 |
| Rust | [async-guide.md](../rust/async-guide.md) | Tokio 비동기 패턴 |
| Rust | [naming-guide.md](../rust/naming-guide.md) | 네이밍 컨벤션 |
| Axum | [handler-guide.md](../axum/handler-guide.md) | 핸들러 패턴 |
| Axum | [error-handling-guide.md](../axum/error-handling-guide.md) | 에러 핸들링 |
| 컨벤션 | [git-commit-template.md](../convention/git-commit-template.md) | 커밋 메시지 규칙 |
| 컨벤션 | [api-design-guide.md](../convention/api-design-guide.md) | API 설계 규칙 |
