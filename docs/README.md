# Virtual AI Agent Company - 문서 허브

이 디렉토리는 Virtual AI Agent Company 프로젝트의 사람이 읽을 수 있는 문서를 모아 놓은 곳입니다.

## 문서 구조

### Architecture
| 경로 | 설명 |
|---|---|
| [`architecture/overview.md`](./architecture/overview.md) | 시스템 아키텍처 전체 개요 (컴포넌트 구성, 통신 방식) |
| [`architecture/runtime-cycle.md`](./architecture/runtime-cycle.md) | 런타임 사이클 생명주기 (PLAN→CYCLE_END 단계, 전결 승인 흐름) |
| [`architecture/data-flow.md`](./architecture/data-flow.md) | 데이터 흐름 (Directive 제출부터 결과 보고까지 시퀀스) |
| [`architecture/workspace-structure.md`](./architecture/workspace-structure.md) | `.agentCompany/` 워크스페이스 디렉토리 레이아웃 및 제약 조건 |

### Backend
| 경로 | 설명 |
|---|---|
| [`backend/mcp-server.md`](./backend/mcp-server.md) | Rust MCP 서버 헥사고날 아키텍처 |
| [`backend/api-reference.md`](./backend/api-reference.md) | HTTP + WebSocket API 레퍼런스 |
| [`backend/configuration.md`](./backend/configuration.md) | 환경변수, settings.json, agents.json 설정 가이드 |

### Frontend
| 경로 | 설명 |
|---|---|
| [`frontend/dashboard.md`](./frontend/dashboard.md) | CEO Dashboard 사용 가이드 |
| [`frontend/tech-stack.md`](./frontend/tech-stack.md) | React/Vite/TanStack 프론트엔드 기술 스택 |

### Agents
| 경로 | 설명 |
|---|---|
| [`agents/agent-system.md`](./agents/agent-system.md) | 에이전트 타입, 페르소나, 역할 시스템 |
| [`agents/organization-model.md`](./agents/organization-model.md) | Chief/Lead/Member 조직 계층 및 RACI |
| [`agents/communication-protocol.md`](./agents/communication-protocol.md) | 에이전트 간 메시지 형식, 채널, 핸드오프 |

### Governance
| 경로 | 설명 |
|---|---|
| [`governance/approval-system.md`](./governance/approval-system.md) | 전결 매트릭스, governed vs silicon-valley 승인 흐름 |
| [`governance/scaling-policy.md`](./governance/scaling-policy.md) | 역할 탄력 스케일링 정책 |

### RAG
| 경로 | 설명 |
|---|---|
| [`rag/rag-overview.md`](./rag/rag-overview.md) | RAG 파이프라인 아키텍처 |
| [`rag/knowledge-base-guide.md`](./rag/knowledge-base-guide.md) | Knowledge Base 기여 가이드 및 재인덱싱 |

### Operations
| 경로 | 설명 |
|---|---|
| [`operations/getting-started.md`](./operations/getting-started.md) | 빠른 시작 가이드 (개발/운영 모드 실행) |
| [`operations/deployment.md`](./operations/deployment.md) | 빌드 및 배포 절차 |
| [`operations/troubleshooting.md`](./operations/troubleshooting.md) | 자주 발생하는 문제와 해결 방법 |

## 프로젝트 요약

Virtual AI Agent Company는 로컬 웹 기반 가상 AI 에이전트 회사입니다. 사용자(CEO)가 다양한 AI 에이전트(claude, gemini, codex)를 생성하고, 각 에이전트에 페르소나/역할/목표를 부여하여 실제 회사처럼 협업하도록 합니다.

- **프론트엔드**: React/Vite (`:5173`)
- **백엔드**: Rust/Axum MCP Server (`:4070`)
- **지식 베이스**: knowledge-base/ (RAG 인덱싱)
- **RAG 엔진**: Python/uv (ChromaDB + BM25 하이브리드 검색)

조직 구조는 `chief -> lead -> member` 위계를 따르며, 런타임 사이클은 `PLAN -> WORK -> REVIEW -> COMPOUND -> CYCLE_END` 단계로 진행됩니다.

## 관련 참조

- [`AGENTS.md`](../AGENTS.md) - 프로젝트 운영 기준 (Single Source of Truth)
- [`knowledge-base/README.md`](../knowledge-base/README.md) - RAG 지식 베이스 구조
- [`rag-engine/README.md`](../rag-engine/README.md) - RAG 파이프라인 사용법
