# AGENTS.md -- designsystem

> 이 문서는 `designsystem` 모듈의 운영 기준이다.
> 프로젝트 루트의 [AGENTS.md](../AGENTS.md)가 상위 SoT이며, 이 문서는 디자인 토큰 패키지의 세부 규칙을 정의한다.

---

## 1) 목적

`designsystem`은 Material Design 3 기반 디자인 토큰을 단일 SoT로 관리하고, 웹/Android/iOS/portable 산출물로 빌드하는 Node.js 패키지다.

| 항목 | 값 |
|---|---|
| 런타임 | Node.js ESM |
| 패키지 | `@agent-company/designsystem` |
| 토큰 SoT | `tokens/material3.tokens.json` |
| 스키마 | `schemas/design-tokens.schema.json` |
| 빌드 진입점 | `scripts/build.mjs` |
| 산출물 | `dist/web`, `dist/android`, `dist/ios`, `dist/portable` |

---

## 2) 에이전트 문서 라우팅

| 파일 패턴 | 참고 문서 | 비고 |
|---|---|---|
| `tokens/material3.tokens.json` | `docs/tokens/token-guide.md` | 토큰 추가/수정 |
| `schemas/*.json` | `docs/architecture/README.md` | 토큰 구조/검증 스키마 |
| `scripts/build.mjs` | `docs/build/build-guide.md` | 빌드 파이프라인 수정 |
| `dist/**` | `docs/build/build-guide.md` | 생성물, 수동 수정 금지 |
| `package.json`, `README.md` | `docs/architecture/README.md` | 패키지 메타, 사용법 |

---

## 3) 프로젝트 전반 원칙

### 3-1. 단일 SoT 원칙

- 실제 편집 대상은 `tokens/material3.tokens.json` 하나다.
- `dist/` 하위는 항상 생성물이므로 수동 편집하지 않는다.
- 토큰 네임스페이스는 `sys.*` 또는 `component.*` 계열로 유지한다.

### 3-2. 빌드 원칙

- `scripts/build.mjs`는 토큰을 순회해 플랫폼별 포맷으로 변환한다.
- 새 출력 포맷을 추가하면 기존 4개 출력(web/android/ios/portable)과 함께 문서화한다.
- 색상 파싱 실패나 이름 충돌이 생기지 않도록 네이밍 규칙을 먼저 검토한다.

---

## 4) 에이전트 판단 규칙

| 대상 | 위치 |
|---|---|
| 새 토큰/별칭 추가 | `tokens/material3.tokens.json` |
| 토큰 구조 검증 규칙 | `schemas/design-tokens.schema.json` |
| 출력 포맷/파일 추가 | `scripts/build.mjs` |
| 사용법/배포 메타 갱신 | `README.md`, `package.json` |

- 토큰 네임스페이스를 확장하면 `docs/tokens/token-guide.md`를 함께 갱신한다.
- 빌드 출력이 바뀌면 `docs/build/build-guide.md`와 `README.md`를 함께 갱신한다.

---

## 5) 세부 지침 문서 위치

| 문서 | 경로 | 설명 |
|---|---|---|
| 아키텍처 개요 | `docs/architecture/README.md` | 패키지 구조, 입력/출력 맵 |
| 토큰 가이드 | `docs/tokens/token-guide.md` | DTCG 구조, 네임스페이스, 값 규칙 |
| 빌드 가이드 | `docs/build/build-guide.md` | `build.mjs` 동작과 산출물 규칙 |

---

## 6) 문서 운영 규칙

1. 토큰, 스키마, 빌드 로직 변경 시 관련 문서를 함께 갱신한다.
2. `dist/` 구조가 바뀌면 이 파일의 2번, 5번 테이블도 갱신한다.
3. 루트 [AGENTS.md](../AGENTS.md)와 충돌 시 루트 문서를 우선한다.
