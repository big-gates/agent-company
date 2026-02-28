---
domain: technical
audience: [chief, lead, member]
keywords: [testing]
last-updated: 2026-03-01
---
# Testing

## 테스트 계층

- Unit: 도메인 규칙/순수 함수/입출력 없는 로직 검증
- Integration: 유스케이스-포트-어댑터 경계 검증
- Contract: Runtime HTTP/WebSocket 스키마와 메시지 규약 검증
- E2E: 사용자 시나리오 관점의 주요 흐름 검증

## 최소 품질 규칙

- 신규 기능은 최소 1개 이상의 단위 테스트를 포함한다.
- 버그 수정은 반드시 회귀 테스트를 포함한다.
- Runtime HTTP/WS 스키마 변경은 계약 테스트 또는 동등한 검증 테스트를 포함한다.
- 런타임 시작/중지/명령 스트리밍 같은 교차 계층 변경은 통합 또는 E2E 테스트를 최소 1개 포함한다.
- `directive -> chief-brief -> work-order` 라우팅 변경은 통합 또는 E2E 테스트를 최소 1개 포함한다.
- 역할 탄력 스케일링 변경은 `scale-up`, `drain`, `scale-down` 시나리오 테스트를 최소 1개 포함한다.

## CI/로컬 게이트

- `mcp-server`는 `mcp-server/scripts/quality-gate.sh`를 기본 게이트로 사용한다.
- `quality-gate.sh`는 아래를 강제한다.

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::await_holding_lock
cargo test --workspace --all-targets --all-features
```

- `web` 변경은 최소 `npm run typecheck`와 `npm run build`를 통과해야 한다.
