# Agent Communication Auth

## 목적

- 본 문서는 AI Agent 통신 및 인증 방식을 표준화한다.
- MCP 서버에서 AI 제공자(Claude, Codex, Gemini 등)와 통신할 때 허용되는 인증/실행 경로를 정의한다.

## 공식 지원 방식 (Mandatory)

- 방식 A: Open API Key 기반 원격 API 호출
- 방식 B: OAuth(구독) 기반 로컬 CLI 호출
- 위 2가지 외 인증/통신 방식은 아키텍처 검토(ADR) 없이는 금지한다.

## 공통 규칙

- 각 에이전트 정의에는 `provider`, `authMode`, `model`, `executionBackend`를 반드시 명시한다.
- `authMode`는 `api_key` 또는 `oauth_cli`만 허용한다.
- 요청 단위로 `requestId`를 생성하고 전 구간(Web -> MCP -> Provider) 추적 가능해야 한다.
- 실패 응답은 표준 오류 구조(`errorCode`, `message`, `requestId`)를 따른다.

## 방식 A: Open API Key

- API Key는 환경변수 또는 시크릿 매니저에서만 주입한다.
- API Key를 코드, 문서, 로그, 프론트엔드 번들에 저장하면 안 된다.
- MCP 서버가 Provider API를 직접 호출하며, 키는 서버 경계 밖으로 노출하면 안 된다.
- 키는 Provider/환경(`local`, `staging`, `production`) 단위로 분리한다.
- 키 로테이션 정책과 폐기 절차를 운영 문서에 기록한다.

## 방식 B: OAuth(구독) + 로컬 CLI

- OAuth(구독) 모드는 사용자의 로컬 머신에 설치된 Provider CLI를 통해 실행한다.
- 지원 CLI 바이너리는 allowlist로 제한한다: `claude`, `codex`, `gemini`.
- MCP 서버는 쉘 문자열 실행이 아닌 인자 배열 기반 프로세스 실행만 허용한다.
- 사용자 입력으로 바이너리 경로나 임의 명령을 주입하면 안 된다.
- OAuth 토큰/세션은 CLI가 관리하는 로컬 저장소를 사용하고, MCP 서버가 토큰 원문을 저장하면 안 된다.
- CLI 미설치, 로그인 만료, 권한 부족 상태를 구분해 오류 코드를 반환해야 한다.
- 요청별 타임아웃, 취소 신호, 최대 출력 크기 제한을 강제한다.

## OAuth CLI 실행 규칙

- 실행 어댑터는 `outbound` 계층(헥사고날 Outbound Adapter)에만 위치해야 한다.
- 실행 메타데이터(바이너리 이름, 시작/종료 시각, 종료 코드, 지연시간)는 감사 로그로 저장한다.
- 표준입력/표준출력 스트림은 세션 단위로 분리하고 다른 요청과 공유하면 안 된다.
- 표준오류(stderr)는 민감정보 마스킹 후 저장/전달한다.
- 동일 세션 중복 실행 제어(동시성 제한, 멱등 키)를 적용한다.

## MCP WebSocket 연동 규칙

- Web과 MCP 서버는 WebSocket으로 통신한다.
- 클라이언트 요청 payload에는 최소 `provider`, `authMode`, `model`이 포함되어야 한다.
- `authMode=oauth_cli`인 경우 `executionBackend=local_cli`만 허용한다.
- `authMode=api_key`인 경우 `executionBackend=remote_api`만 허용한다.
- 서버 이벤트는 `started`, `chunk`, `completed`, `failed` 상태 전이를 명시해야 한다.

## 보안 규칙

- OAuth 토큰, API Key, 쿠키, 세션 파일 경로는 로그에 남기면 안 된다.
- 프롬프트/응답 로그 저장 시 민감정보 마스킹 정책을 적용한다.
- 로컬 CLI 실행 권한은 최소 권한 원칙으로 제한한다.

## 금지 사항

- 사용자 입력을 그대로 쉘 명령으로 실행하는 행위
- 인증 모드 자동 전환(`oauth_cli` 실패 시 `api_key` 자동 fallback 등)
- API Key를 프론트엔드에서 직접 보유/호출하게 하는 설계
- 토큰/키를 Git 저장소 또는 문서에 평문으로 기록하는 행위

## 변경 관리

- 지원 Provider 추가/변경 시 본 문서와 `project-guidelines/security.md`를 함께 갱신한다.
- WebSocket payload 필드 변경 시 `project-guidelines/api-contract.md`를 함께 갱신한다.
- MCP 서버 계층 변경 시 `project-guidelines/mcp-server-rust-architecture.md`를 함께 갱신한다.
