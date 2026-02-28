---
domain: technical
audience: [chief, lead, member]
keywords: [mcp,server,rust,architecture]
last-updated: 2026-03-01
---
# MCP Server Rust Architecture

## 목적

- 본 문서는 MCP 서버의 구현 표준을 정의한다.
- MCP 서버는 Rust로 구현하며, Web과의 실시간 통신은 WebSocket을 사용한다.
- 아키텍처는 Clean Architecture + DDD + Hexagonal Architecture를 강제한다.

## 적용 범위

- `mcp-server` 관련 신규 개발, 리팩터링, 유지보수 전 범위
- 도메인 모델, 유스케이스, 어댑터, 인프라, WebSocket 프로토콜

## 비타협 원칙 (Mandatory)

- 모든 비즈니스 규칙은 도메인 계층에 위치해야 한다.
- 도메인 계층은 프레임워크, DB, 네트워크 구현에 의존하면 안 된다.
- 외부 I/O는 반드시 포트(인터페이스)와 어댑터를 통해 연결해야 한다.
- 유스케이스 계층은 트랜잭션 경계와 애플리케이션 흐름만 담당한다.
- 어댑터 계층은 도메인 규칙을 소유하면 안 된다.
- 계층 의존 방향은 바깥에서 안쪽으로만 허용한다.
- 무조건 런타임 단계에서 오류가 발생하지 않도록 코드를 작성해야 한다.
- Rust의 장점을 살려 가능한 모든 검증은 컴파일 단계에서 실패하도록 타입/소유권/에러 모델로 설계해야 한다.

## 아키텍처 규칙

### Clean Architecture

- `domain`은 순수 비즈니스 모델과 도메인 서비스만 포함한다.
- `application`은 유스케이스, 커맨드/쿼리 핸들러, 포트 정의를 포함한다.
- `adapters`는 WebSocket, DB, 외부 API 연계를 포함한다.
- `infrastructure`는 런타임/설정/의존성 조립(bootstrap)만 담당한다.

### DDD

- 바운디드 컨텍스트를 명시하고 컨텍스트 간 직접 엔티티 공유를 금지한다.
- 애그리거트 루트 외부에서 내부 상태를 직접 변경하면 안 된다.
- 도메인 이벤트는 명시적으로 정의하고 이벤트 이름/스키마를 버전 관리한다.
- Repository 포트는 애그리거트 단위로 설계한다.
- Value Object는 불변(immutable)으로 유지한다.

### Hexagonal

- Inbound Port: 유스케이스 인터페이스
- Outbound Port: 저장소/외부 서비스 인터페이스
- Inbound Adapter: WebSocket 핸들러, 관리용 API
- Outbound Adapter: PostgreSQL/Redis/외부 LLM/MCP 연동 클라이언트
- 어댑터 교체 시 도메인/유스케이스 코드 수정이 발생하면 안 된다.

## Rust 소유권/수명 베스트 프랙티스 (Mandatory)

- 소유권은 단일 책임 경계에 맞게 명확히 두고, 공유가 필요할 때만 참조를 사용한다.
- 스코프는 가능한 짧게 유지한다. 특히 `&mut` 참조, 락 가드(`MutexGuard`/`RwLockWriteGuard`), 임시 버퍼의 수명을 최소화한다.
- 불필요한 `clone()`을 금지하고 우선 `&str`, `&[T]` 등 빌림(borrow)을 사용한다.
- 동시성 코드에서 락을 잡은 상태로 `.await` 하면 안 된다.
- 전역 가변 상태를 금지하고 상태 공유는 명시적 타입(`Arc`, `Mutex`, `RwLock`)으로 제한한다.
- 외부 입력은 파싱 직후 도메인 타입(Value Object)으로 변환해 컴파일 타임 제약을 최대화한다.
- 오류는 `Result`로 전파하고, 오류 분류는 타입 시스템으로 강제한다.

## 권장 디렉토리 구조

```text
mcp-server/
  src/
    domain/
      directive/
      capacity/
      agent/
      goal/
      message/
      shared/
    application/
      ports/
      usecases/
        directives/
        delegation/
        scaling/
      dto/
    adapters/
      inbound/
        websocket/
          handlers/
          dto/
      outbound/
        persistence/
        mcp/
        llm/
    infrastructure/
      config/
      observability/
      bootstrap/
    main.rs
  tests/
    unit/
    integration/
    contract/
```

## WebSocket 통신 규칙

- Web과 MCP 서버 간 실시간 통신은 WebSocket 단일 채널 정책을 기본으로 한다.
- 메시지 포맷은 envelope 구조를 사용한다.
- 모든 메시지에는 `type`, `version`, `requestId`, `timestamp`, `payload`가 포함되어야 한다.
- 클라이언트->서버 명령과 서버->클라이언트 이벤트를 분리된 `type` 네임스페이스로 관리한다.
- CEO 지시 이벤트(`directive.*`)와 내부 실행 이벤트(`runtime:agent_stream`)를 구분해 다룬다.
- 스케일링 이벤트(`runtime:scaling`, `scaling.*`)를 별도 타입으로 관리한다.
- 스키마 검증 실패 메시지는 표준 오류 구조로 응답한다.
- 재전송/중복 수신 대비를 위해 `requestId` 기반 멱등 처리를 적용한다.
- 하트비트(ping/pong)와 유휴 타임아웃을 강제한다.

## Runtime Workspace 데이터 규칙

- 런타임 작업 디렉토리 산출물은 `<workdir>/.agentCompany` 하위에 저장한다.
- `tasks/queue.json`은 초기화 시 빈 배열(`[]`)로 생성하며 샘플 seed를 자동 주입하지 않는다.
- `logs/events.ndjson`은 append-only 이벤트 로그로 취급한다.
- `state/runtime.json`, `state/live.json`은 런타임 상태 스냅샷으로 사용한다.
- `.agentCompany/.gitignore`를 생성해 런타임 산출물이 저장소에 유입되지 않게 한다.

## 오류 및 관측성 규칙

- 오류는 `DomainError`, `ApplicationError`, `TransportError`로 구분한다.
- 외부 노출 오류는 내부 구현 정보를 포함하면 안 된다.
- 요청 단위 추적 ID를 생성/전파하고 로그에 필수로 기록한다.
- WebSocket 연결 수, 메시지 처리 지연, 실패율을 필수 메트릭으로 수집한다.

## 테스트/품질 게이트

- 도메인 규칙은 단위 테스트로 우선 검증한다.
- 포트-어댑터 경계는 통합 테스트로 검증한다.
- Runtime HTTP/WebSocket 스키마 변경은 계약 테스트(contract test) 또는 동등한 검증 테스트를 포함해야 한다.
- 버그 수정은 회귀 테스트를 포함해야 한다.
- 런타임 시작/중지/명령 스트리밍 등 교차 계층 변경은 통합 테스트 또는 E2E 테스트 중 최소 1개를 포함해야 한다.
- `directive -> chief-brief -> work-order` 라우팅 변경은 통합 테스트를 최소 1개 포함해야 한다.
- 로컬 및 CI 검증은 `mcp-server/scripts/quality-gate.sh` 실행을 기본으로 한다.
- CI 품질 게이트는 `quality-gate.sh` 기준(`fmt/check/clippy/test`)을 따른다.

## 금지 사항

- UI(Web) 요구사항을 도메인 모델에 직접 주입하는 행위
- 핸들러(WebSocket)에서 비즈니스 규칙을 직접 구현하는 행위
- 도메인 계층에서 DB crate, 네트워크 crate를 직접 참조하는 행위
- 스키마 버전 없는 이벤트/메시지 추가
- 테스트 없는 유스케이스 병합
- 정당한 사유 없이 `panic!`, `unwrap()`, `expect()`에 의존하는 행위

## 변경 관리

- 본 규칙의 예외는 아키텍처 검토 기록(ADR) 없이는 허용되지 않는다.
- WebSocket 메시지 스키마 변경 시 `knowledge-base/technical/api-contract.md`를 함께 갱신한다.
- 아키텍처 변경 시 `knowledge-base/technical/architecture.md`와 본 문서를 함께 갱신한다.
- AI Provider 인증/실행 정책 변경 시 `knowledge-base/technical/agent-communication-auth.md`를 함께 갱신한다.
