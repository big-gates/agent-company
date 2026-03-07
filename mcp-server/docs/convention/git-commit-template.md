# Git 커밋 메시지 컨벤션

> **적용 범위**: 모든 커밋

---

## 1. 기본 형식

```
<type>(<scope>): <subject>
```

### 1-1. 예시

```
feat(domain): 주문 취소 로직 추가
fix(adapter): WebSocket 연결 끊김 시 패닉 수정
refactor(application): 결제 UseCase 분리
test(domain): 배송비 계산 단위 테스트 추가
docs(architecture): 헥사고날 가이드 작성
chore(infra): Cargo.toml 의존성 업데이트
perf(application): 재고 조회 병렬 실행으로 전환
```

---

## 2. Type (유형)

| Type | 설명 | 예시 |
|---|---|---|
| `feat` | 새 기능 추가 | `feat(domain): 할인 정책 열거형 추가` |
| `fix` | 버그 수정 | `fix(adapter): 파일 경로 이스케이프 오류 수정` |
| `refactor` | 기능 변경 없는 코드 개선 | `refactor(application): 중복 로직 extract` |
| `test` | 테스트 추가/수정 | `test(domain): 경계값 테스트 보강` |
| `docs` | 문서 추가/수정 | `docs(testing): TDD 가이드 갱신` |
| `chore` | 빌드, 설정, 도구 변경 | `chore(infra): clippy 경고 해소` |
| `perf` | 성능 개선 | `perf(adapter): stdout 스트리밍 버퍼 최적화` |

---

## 3. Scope (범위)

| Scope | 대상 경로 | 설명 |
|---|---|---|
| `domain` | `src/domain/` | 도메인 엔티티, 서비스, 정책 |
| `application` | `src/application/` | UseCase, DTO, Port, 에러 |
| `adapter` | `src/adapters/` | HTTP, WebSocket, Persistence |
| `infra` | `src/infrastructure/` | Config, Bootstrap, Observability |
| `testing` | `tests/`, `#[cfg(test)]` | 테스트 코드 |
| `architecture` | `docs/architecture/` | 아키텍처 문서 |
| `convention` | `docs/convention/` | 컨벤션 문서 |

### 3-1. 세부 Scope (선택)

더 구체적인 범위를 지정할 수 있다.

```
feat(domain/entities): 주문 상태 열거형 추가
fix(adapter/http): CORS 헤더 누락 수정
refactor(application/usecase): 배송 모듈 분리
test(application/checkout): 결제 에러 케이스 테스트
```

---

## 4. Subject (제목)

### 4-1. 규칙

| 규칙 | 설명 |
|---|---|
| 언어 | **한국어** |
| 길이 | **50자 이내** |
| 어미 | **명사형** 종결 (예: ~추가, ~수정, ~개선, ~분리) |
| 관사 | 불필요한 조사 최소화 |
| 대상 명시 | 무엇을 변경했는지 구체적으로 |

### 4-2. DO

```
feat(domain): 주문 취소 로직 추가
fix(adapter): WebSocket 재연결 시 메모리 누수 수정
refactor(application): 결제 로직 별도 모듈로 분리
test(domain): 금액 계산 경계값 테스트 추가
perf(application): join_all로 재고 확인 병렬 실행
```

### 4-3. DON'T

```
# DON'T: 너무 모호함
feat(domain): 수정
fix(adapter): 버그 수정
refactor(application): 리팩토링

# DON'T: 너무 길음
feat(domain): Order 구조체에 취소 로직을 추가하고 관련 테스트를 작성하며 문서를 갱신함

# DON'T: 영문 혼용 (일관성 없음)
feat(domain): Add cancel logic to Order

# DON'T: 명령형 어미
feat(domain): 주문 취소 로직을 추가하라
```

---

## 5. Body (본문, 선택)

복잡한 변경 시 본문을 추가한다.

```
feat(application): 회원 등급 기반 할인 로직 추가

- MemberTier 열거형에 Bronze/Silver/Gold/Platinum 추가
- PricingPolicy에 등급별 할인율 함수 추가
- 주문 생성 UseCase에 할인 적용 로직 반영
- 관련 단위 테스트 5건 추가
```

### 5-1. 본문 규칙

| 규칙 | 설명 |
|---|---|
| 빈 줄 | 제목과 본문 사이에 빈 줄 1개 |
| 항목 | `-` 또는 `*`로 나열 |
| 길이 | 각 줄 72자 이내 |
| 내용 | **왜** 변경했는지, **무엇을** 변경했는지 |

---

## 6. Breaking Change

하위 호환성이 깨지는 변경 시 `!`를 추가한다.

```
feat(application)!: PlaceOrderRequest에 customerId 필드 필수화

기존에 선택이었던 customerId 필드를 필수로 변경.
프론트엔드에서 요청 시 customerId를 반드시 포함해야 함.

BREAKING CHANGE: PlaceOrderRequest.customer_id가 Option<String>에서 String으로 변경
```

---

## 7. 커밋 단위 규칙

### 7-1. 원자적 커밋

| 규칙 | 설명 |
|---|---|
| 한 커밋 = 한 관심사 | 기능 + 테스트 + 문서 갱신을 한 커밋에 |
| 빌드 가능 | 각 커밋에서 `cargo build`가 성공해야 함 |
| 테스트 통과 | 각 커밋에서 `cargo test`가 통과해야 함 |

### 7-2. 커밋 순서

1. 테스트 먼저 (TDD Red) -- `test(domain): 주문 취소 실패 테스트 추가`
2. 구현 (TDD Green) -- `feat(domain): 주문 취소 검증 로직 구현`
3. 리팩토링 -- `refactor(domain): 취소 검증을 matches! 매크로로 개선`

---

## 8. 커밋 전 필수 확인

```bash
# 1. 포맷 검사
cargo fmt

# 2. 린트 검사
cargo clippy -D warnings

# 3. 테스트 실행
cargo test

# 4. 커밋
git add .
git commit -m "feat(domain): 주문 취소 로직 추가"
```

---

## 9. 체크리스트

- [ ] 커밋 메시지가 `<type>(<scope>): <subject>` 형식인가?
- [ ] subject가 한국어 명사형 종결인가?
- [ ] subject가 50자 이내인가?
- [ ] type이 올바른가? (feat/fix/refactor/test/docs/chore/perf)
- [ ] scope이 올바른 레이어를 가리키는가?
- [ ] 한 커밋에 한 관심사만 포함하는가?
- [ ] `cargo fmt` + `cargo clippy -D warnings` + `cargo test` 통과하는가?
- [ ] Breaking Change 시 `!`와 `BREAKING CHANGE:` 푸터를 포함하는가?
