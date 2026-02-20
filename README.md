# Agent Company 운영 지침

이 디렉터리는 다중 에이전트 조직(`chief`/`lead`/`member`) 운영 표준을 담는다.

## 문서 구조

- `AGENTS.md`: 전체 운영 헌장(단계, 승인, 증빙, 산출물 규칙)
- `project-guidelines/`: 프로젝트 공통 가이드라인(숫자 접두사 없이 관리)
- `mcp-server/README.md`: Rust MCP 서버 실행/API/WebSocket/품질 게이트 가이드
- `designsystem/`: Material 3 기반 크로스플랫폼 디자인 토큰 패키지
- `web/`: 프론트엔드 애플리케이션(React/Vite)
- `docs/organization/chief-lead-member-raci.md`: 역할/권한/책임(RACI) 상세
- `docs/chiefs/README.md`: 다중 chief 소유 경로/충돌 조정 규칙
- `docs/chief/chief-operating-charter.md`: Chief 전용 운영 헌장
- `docs/lead/lead-operating-charter.md`: Lead 전용 운영 헌장
- `docs/member/member-operating-charter.md`: Member 전용 운영 헌장
- `docs/operations/terminal-session-management.md`: 에이전트 터미널 세션 관리 표준
- `docs/operations/workdir-guideline-resolution.md`: 작업 디렉토리 지침 해석 표준
- `docs/agents/registry.md`: 회사 내 에이전트 등록부
- `docs/agents/personas/`: 에이전트 페르소나 정의
- `docs/agents/roles/`: 역할 정의

## 빠른 시작

1. `AGENTS.md`에서 작업 단계와 승인 게이트를 확인한다.
2. `docs/organization/chief-lead-member-raci.md`에서 본인 역할의 책임 경계를 확인한다.
3. `docs/operations/terminal-session-management.md` 절차대로 전용 세션/전용 작업공간을 만든다.
4. `docs/agents/registry.md`에 활성 에이전트를 등록하고, `docs/agents/personas/`, `docs/agents/roles/` 문서를 작성한다.
