---
domain: technical
audience: [chief, lead, member]
keywords: [security]
last-updated: 2026-03-01
---
# Security

## 기본 원칙

- 비밀값(API Key, OAuth 토큰, 세션 파일 경로)은 코드/문서/로그/Git에 평문 저장 금지
- 최소 권한 원칙 적용
- 사용자 입력(`workdir`, `directive`, `provider`, `command`)은 서버에서 재검증
- CEO 지시는 `chief` 계층으로만 라우팅하고 `lead/member` 직접 실행은 차단

## Runtime 실행 보안 규칙

- 로컬 CLI 실행은 allowlist(`claude`, `codex`, `gemini`)만 허용한다.
- 프로세스 실행은 쉘 문자열이 아닌 인자 배열 방식만 허용한다.
- 사용자 입력으로 바이너리 경로/쉘 확장/임의 명령 주입을 허용하면 안 된다.
- 요청별 타임아웃과 출력 길이 제한을 강제한다.
- `POST /api/runtime/directives`는 `x-agent-company-user-role=ceo`를 강제한다.
- `POST /api/runtime/command`는 내부 호출 전용으로 제한하고 외부 CEO 직접 호출을 거부한다.
- `chief` 비활성/축소 자동화는 금지하고 승인 경로를 강제한다.

## 오류/폴백 규칙

- 외부 모델 호출 실패 시 실패 원인을 안전한 오류로 반환한다.
- 인증 모드 자동 전환(`oauth_cli` -> `api_key`)은 금지한다.
- 보안 경계를 우회하는 자동 fallback은 허용하지 않는다.

## 로그/감사 규칙

- 감사 로그는 누가/언제/무엇을 실행했는지 추적 가능해야 한다.
- stderr/stream 로그 저장 시 민감정보 마스킹 정책을 적용한다.
- 운영 로그는 내부 구현/비밀값을 과다 노출하지 않아야 한다.
- 감사 로그에는 최소 `directiveId`, `actorType`, `actorId`, `requestId`를 기록한다.
- 스케일 로그에는 `roleType`, `action`, `approvedBy`, `reason`를 추가 기록한다.

## 체크리스트

- 인증/인가 경계 문서화
- CEO 지시 라우팅 강제(`ceo -> chief`) 검증
- 자동 스케일다운 drain 절차 검증
- 런타임 명령 실행 allowlist 검증
- 비밀값 마스킹 검증
- 보안 우회 fallback 금지 검증
