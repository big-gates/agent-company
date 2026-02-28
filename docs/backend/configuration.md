# 환경변수 및 설정 가이드

## 서버 환경변수

| 환경변수 | 기본값 | 설명 |
|---|---|---|
| `AGENT_COMPANY_API_HOST` | `127.0.0.1` | API 서버 바인딩 호스트 |
| `AGENT_COMPANY_API_PORT` | `4070` | API 서버 포트 |
| `AGENT_COMPANY_GUIDELINE_PATH` | (자동 탐색) | 가이드라인 파일 경로 (AGENTS.md) |
| `AGENT_COMPANY_RAG_ENGINE_ROOT` | (자동 탐색) | rag-engine 디렉토리 경로 |
| `AGENT_COMPANY_RAG_REINDEX_ON_INIT` | `true` | 워크스페이스 초기화 시 RAG 재인덱싱 |
| `AGENT_COMPANY_LOOP_INTERVAL_MS` | `1500` | 런타임 루프 간격 (밀리초) |
| `AGENT_COMPANY_RUNTIME_AUTO_EXECUTE` | `true` | WORK 단계 CLI 자동 실행 |
| `AGENT_COMPANY_PROJECT_CONTEXT_REFRESH_SEC` | `300` | 프로젝트 컨텍스트 재분석 주기 (초) |
| `AGENT_COMPANY_USER_APPROVAL_TOKEN` | (미설정) | CEO 승인 토큰 (설정 시 헤더 검증) |

## RAG 환경변수 (자동 설정)

| 환경변수 | 값 | 설명 |
|---|---|---|
| `RAG_ENGINE_DATA_DIR` | `{workdir}/.agentCompany/rag-engine-data` | RAG 인덱스 저장 경로 |
| `RAG_ENGINE_KB_ROOT` | `{workdir}/.agentCompany/knowledge-base` | Knowledge Base 루트 |

## settings.json

경로: `~/.agentCompany/settings.json`

```json
{
  "workdirs": ["/Users/user/project"],
  "directiveAutoApprove": true,
  "claudeExtraArgs": "-p --dangerously-skip-permissions",
  "geminiExtraArgs": "-y -p",
  "codexExtraArgs": "-s danger-full-access"
}
```

| 필드 | 타입 | 설명 |
|---|---|---|
| `workdirs` | `string[]` | 등록된 워크스페이스 경로 목록 |
| `directiveAutoApprove` | `boolean` | `true`: 모든 승인 이벤트 사전 생성 (수동 승인 불필요) |
| `claudeExtraArgs` | `string` | Claude CLI 추가 인자 |
| `geminiExtraArgs` | `string` | Gemini CLI 추가 인자 (`-p`는 마지막 위치 필수) |
| `codexExtraArgs` | `string` | Codex CLI 추가 인자 (`exec` 뒤에 삽입) |

### CLI 인자 레이아웃

```
claude -p --dangerously-skip-permissions --system "<system>" "<prompt>"
gemini -y -p <prompt>
codex exec -s danger-full-access <prompt>
```

## agents.json

경로: `~/.agentCompany/agents.json`

워크스페이스별 에이전트 정의를 저장합니다.

```json
{
  "/Users/user/project": [
    {
      "id": "agent-uuid",
      "type": "claude",
      "displayName": "Strategy Chief",
      "personaSummary": "전략 수립 전문",
      "orgLevel": "chief",
      "roleName": "strategy-chief",
      "primaryGoal": "범위/DoD 확정",
      "tone": "formal",
      "strengths": "strategic-planning",
      "limitations": "implementation-detail",
      "primaryKpis": "plan-quality-score",
      "modelOverride": null
    }
  ]
}
```

### 에이전트 모델 자동 선택 (Claude)

| orgLevel | 기본 모델 |
|---|---|
| `chief` | opus |
| `lead` | sonnet |
| `member` | haiku |

`modelOverride`가 설정되면 자동 선택 대신 지정 모델을 사용합니다.

## 워크스페이스 config.json

경로: `{workdir}/.agentCompany/config.json`

```json
{
  "operatingMode": "governed"
}
```

| 필드 | 값 | 설명 |
|---|---|---|
| `operatingMode` | `governed` / `silicon-valley` | 운영 모드 (전결 규칙 결정) |
