---
domain: technical
audience: [chief, lead, member]
keywords: [agent,communication,auth]
last-updated: 2026-03-01
---
# Agent Communication Auth

## 목적

- 본 문서는 AI Agent 통신 및 인증 방식을 표준화한다.
- MCP 서버에서 Provider(Claude, Codex, Gemini, OpenAI 등)와 통신할 때 허용되는 인증/실행 경로를 정의한다.

## 공식 지원 방식 (Mandatory)

- 방식 A: Open API Key 기반 원격 API 호출
- 방식 B: OAuth(구독) 기반 로컬 CLI 호출
- 위 2가지 외 인증/통신 방식은 아키텍처 검토(ADR) 없이는 금지한다.

## 현재 런타임 적용 범위

- Runtime 루프 메시지 생성(LLM 모드): 방식 A(`OPENAI_API_KEY`)
- CEO 지시 수신(`/api/runtime/directives`): 사용자 인증 + 오케스트레이션 라우팅
- 내부 실행(`/api/runtime/command`): 방식 B(`claude|codex|gemini` 로컬 CLI)

## 공통 규칙

- 요청 단위 추적 식별자를 유지해 Web -> MCP -> Provider 경로를 추적 가능해야 한다.
- 사용자 입력(`directive`, `provider`, `command`, `workdir`)은 서버에서 재검증해야 한다.
- 비밀값(API Key, OAuth 토큰, 세션 파일 경로)은 로그/문서/Git에 남기면 안 된다.
- CEO는 `lead/member` 대상 직접 실행 요청을 보낼 수 없고 서버가 이를 거부해야 한다.

## 방식 A: Open API Key

- API Key는 환경변수 또는 시크릿 매니저로만 주입한다.
- API Key를 코드, 문서, 로그, 프론트엔드 번들에 저장하면 안 된다.
- 키는 Provider/환경(`local`, `staging`, `production`) 단위로 분리한다.
- 키 로테이션 정책과 폐기 절차를 운영 문서에 기록한다.

## 방식 B: OAuth(구독) + 로컬 CLI

- 지원 CLI 바이너리는 allowlist로 제한한다: `claude`, `codex`, `gemini`.
- MCP 서버는 쉘 문자열이 아니라 인자 배열 기반 프로세스 실행만 허용한다.
- 사용자 입력으로 임의 바이너리 경로나 임의 쉘 명령을 실행하면 안 된다.
- OAuth 토큰/세션은 CLI의 로컬 저장소를 사용하고 MCP 서버가 토큰 원문을 저장하면 안 된다.
- 요청별 타임아웃, 취소, 출력 길이 제한을 강제한다.

## Runtime API 연동 규칙

### HTTP `/api/runtime/directives`

- 공개 진입점: CEO Dashboard
- 요청 필드: `workdir`, `instruction`, `priority`, `operatingMode`, `riskLevel`, `targetChiefs?`, `dueBy?`
- 헤더 `x-agent-company-user-role=ceo`가 필요하다.
- 서버는 `targetChiefs`가 모두 `orgLevel=chief`인지 검증해야 한다.
- 등록 성공 시 `directiveId`를 반환하고 오케스트레이터 라우팅을 시작한다.

### HTTP `/api/runtime/command` (내부 경로)

- 요청 필드: `workdir`, `agent`, `provider?`, `language?`, `command`
- `provider` 누락 시 서버는 `agent` 값을 대체 사용한다.
- `command`가 `args:` 접두어를 사용하면 raw CLI 인자 모드로 처리한다.
- `language` 지시문은 프롬프트 모드에서만 적용한다.
- 외부(CEO Dashboard) 직접 호출은 금지하고, chief/lead 라우팅 이후 내부 실행에서만 허용한다.

### HTTP `/api/runtime/scaling/*`

- 역할 탄력 운영 정책/상태 조회/재조정 API다.
- `chief`는 자동 스케일 대상에서 제외해야 한다.
- 스케일다운은 drain 완료 전 종료 처리하면 안 된다.

### WebSocket `/ws/runtime`

- 구독 메시지(`runtime:subscribe`)는 `workdir`만 사용한다.
- `provider`, `authMode`, `model`은 구독 payload 필수값이 아니다.
- 명령 실행 스트림은 `runtime:agent_stream` 이벤트로 전달한다.
- `runtime:agent_stream.payload.requestId`로 실행 단위를 추적한다.
- directive 상태 변경은 `runtime:directive` 이벤트로 전달한다.
- 스케일 결정/적용은 `runtime:scaling` 이벤트로 전달한다.

## 오류 응답 규칙

- HTTP 오류: `errorCode`, `message`
- WebSocket 오류(`runtime:error`): `errorCode`, `message`, `requestId`

## 보안 규칙

- stderr/stream 로그는 민감정보 노출 가능성을 고려해 마스킹 정책을 적용한다.
- 인증 모드 자동 전환을 금지한다.
- `oauth_cli` 실패 시 `api_key` 자동 fallback 같은 동작은 허용하지 않는다.

## 금지 사항

- 사용자 입력을 그대로 쉘 명령으로 실행하는 행위
- CEO 입력을 `lead/member` 직접 실행 명령으로 우회 라우팅하는 행위
- API Key를 프론트엔드에서 직접 보유/호출하게 하는 설계
- 토큰/키를 Git 저장소 또는 문서에 평문으로 기록하는 행위

## 변경 관리

- 지원 Provider 추가/변경 시 본 문서와 `knowledge-base/technical/security.md`를 함께 갱신한다.
- WebSocket payload 변경 시 `knowledge-base/technical/api-contract.md`를 함께 갱신한다.
- MCP 서버 계층 변경 시 `knowledge-base/technical/mcp-server-rust-architecture.md`를 함께 갱신한다.
