# Virtual AI Agent Company

> **Note:** This project is undergoing a major architectural pivot.
> See [Roadmap](./roadmap/README.md) for details.

로컬 환경에서 여러 AI 에이전트(`codex`, `claude`, `gemini`)를 회사 조직처럼 운영하기 위한 프로젝트다.
에이전트 생성, 역할/권한 분리, 승인 게이트, 런타임 제어, 운영 로그 추적까지 한 흐름으로 관리한다.

## 왜 이 프로젝트를 만들었는가

- 단일 AI 응답만으로는 복잡한 프로젝트에서 역할 분리와 책임 추적이 어렵다.
- 실제 팀 운영처럼 `CEO(사용자) -> Chief(의사결정) -> Lead(실행 조율) -> Member(구현)`으로 책임을 분리해 품질과 속도를 함께 관리하려는 목적이다.
- 상용화 관점에서 재현성(같은 입력 -> 같은 결과), 감사 가능성(누가/언제/왜 승인했는지), 안전성(고위험 변경 통제)을 기본 구조로 내장하려는 목적이다.

## 현재 프로젝트 내용

- Workdir 기반 멀티 프로젝트 관리
  - 여러 워킹 디렉터리를 등록하고, 각 workdir를 독립된 런타임 컨텍스트로 운영
  - 런타임 산출물은 `<workdir>/.agentCompany` 하위에 저장
- 에이전트 조직 모델
  - `orgLevel(chief|lead|member)` + `roleName` 분리 모델
  - 에이전트 생성/수정/삭제, 역할 문서 기반 가이드라인 로딩
- CEO 지시 오케스트레이션
  - 사용자(CEO)는 Dashboard에서만 `directive`를 입력
  - Orchestrator가 `Chief`로 라우팅하고 `Chief -> Lead -> Member`로 작업을 위임
- 역할 탄력 스케일링
  - `Chief`는 고정, `Lead/Member`는 backlog/SLA/risk 기준 자동 증감
  - 스케일다운은 `drain -> stop` 절차로 안전하게 수행
- 승인/전결 시스템
  - 단계 전환(`PLAN/WORK/REVIEW/COMPOUND`)별 승인 규칙 검증
  - `operatingMode(governed|silicon-valley)` + `riskLevel` 기반 정책 적용
- 실시간 런타임 제어
  - Rust MCP 서버 + WebSocket 스트림(`runtime:snapshot`, `runtime:agent_stream` 등)
  - 에이전트별 명령 실행/취소 및 로그 추적
- 문서 중심 운영(SoT)
  - 운영 헌장: `AGENTS.md`
  - 프로젝트 공통 정책: `knowledge-base/technical/`

## 현재 운영 방향 (2026-02-27)

- PLAN 단계에서 Chief는 목표/DoD/전결 근거를 구조화해 확정하고, Lead에게 위임 근거를 명시해 전달한다.
- WORK/REVIEW는 `chief -> lead -> member` 증빙 체인으로 추적되며, 의사결정 근거와 위임 포인트를 로그에 남긴다.
- CEO Dashboard에는 단계 전환 승인 근거(`approvedBy`, `approvalGate`, `evidence`)가 일관되게 반영되어야 한다.

### 추론·계획 강화 원칙 (Plan-Act-Review)

- `PLAN`은 `goal/assumptions/steps/successCriteria/risk/retryPlan`을 필수 필드로 가진 계획 스키마를 통해 생성한다.
- `auto_stage_executor`는 스테이지 실행 전후 사전·사후 조건을 검사하고, 실패 시 `ADDITIONAL_WORK`로 자동 복귀한다.
- `reflection_engine`은 각 단계 종료 시 신뢰도, 증거 링크, 누락 항목, 다음 수정 제안을 구조화해 저장한다.
- RAG는 먼저 요약 컨텍스트(짧은 블록)로 추론하고, 핵심 판단 구간에서만 원본 청크를 추가 로딩해 추론 비용과 오답 가능성을 낮춘다.

### 운영 업데이트 (실제 반영 항목)

- 런타임 도메인 모델(`runtime_types`)에 단계별 상태 메타(단계 사유, 승인자, 증빙 키) 저장이 강화됨.
- Dashboard와 Runtime 스냅샷이 단계 전환 근거를 함께 노출해 사용자 확인이 쉬워짐.
- 실행 이력은 `experience_store` 기반으로 축적되어 유사 요청 대응에 재사용된다.

## COMPOUND 통합 방향 (2026-02-27)

- COMPOUND 단계에서 Chief는 PLAN/WORK/REVIEW 산출물을 단일 체인으로 통합하고 `COMPOUND -> CYCLE_END` 전결 게이트를 명시한다.
- 통합 보고에는 DoD 3항목(Chief brief 확정, Lead/Member 리뷰 완료, Dashboard 완료 반영)과 즉시 실행 후속 액션을 함께 고정한다.
- 후속 사이클 착수 전에는 검증 스크립트와 타입체크 결과를 묶어 감사 가능한 승인 패킷으로 보존한다.

## 후속 작업 운영 보강 (2026-02-27)

- FOLLOW-UP COMPOUND 산출물에는 `chief -> lead -> member` 증빙 링크 체인(PLAN/WORK/REVIEW)을 절대경로로 고정한다.
- `COMPOUND -> CYCLE_END` 전환은 chief 승인과 사용자 승인을 분리 표기하고, 승인 지연 시 대체 채널(Slack/전화) 에스컬레이션을 즉시 실행한다.
- 최종 `output.md`에는 `.agentCompany/` 밖 소스 변경 경로와 검증 명령 결과, 커밋 해시를 함께 기록해 감사 추적성을 유지한다.

### 운영 모드 확장 (2026-02-27)

- `governed`: 전결 매트릭스(AGENTS 8-1)를 기본값으로 적용, 위험 작업은 Chief 승인 우선.
- `silicon-valley`: 실험적 속도 우선 모드. lead/member 자동 승인 범위를 늘리되, COMPOUND/CYCLE_END는 Chief 최종 승인으로 정합성 보장.

## 시스템 구성

- `web/`: React/Vite 기반 운영 UI
- `mcp-server/`: Rust 기반 Runtime/API/WebSocket 서버
- `knowledge-base/`: 조직/역할/운영/기술 문서(SoT)
- `rag-engine/`: knowledge-base 하이브리드 검색 파이프라인
- `designsystem/`: Material 3 디자인 토큰

## 로드맵 요약

상세는 `knowledge-base/technical/roadmap.md`를 기준으로 한다.

### Phase

- Phase 0 (MVP): 최소 기능 검증과 운영 리스크 확인
- Phase 1 (Beta): 조직/역할별 정책 차등 적용과 변경 통제 강화
- Phase 2 (GA): 멀티 테넌트, 감사 대응, 보안 운영 표준화

### 확장 트랙

- Track A: `governed`/`silicon-valley` 이중 운영 모드 정합성
- Track B: 실리콘밸리식 속도 운영 실험 및 KPI 검증
- Track C: 프로젝트 규모 확장 대비 workdir 간 협업(교차 핸드오프) 확장
- Track D: CEO 지시 오케스트레이션 정식화
- Track E: 역할 탄력 스케일링 자동화

## 빠른 실행

### 1) API 서버 실행

```bash
cd mcp-server
cargo run
```

### 2) Web 실행

```bash
cd web
npm install
npm run dev
```

### 3) API + Web 동시 실행(개발)

```bash
cd mcp-server
cargo run -- --with-web
```

### 4) 로컬 배포 번들 생성/실행

```bash
# 번들 생성 (rag-engine/data 제외)
./scripts/package-local.sh

# 번들 실행 (브라우저 자동 오픈)
./dist/agent-company-local/bin/agent-company
```

다른 컴퓨터에서 npm 방식으로 설치해 `agent-company` 명령만 사용하려면:

```bash
# A 컴퓨터: 번들 생성 후 dist/agent-company-local.tar.gz 전달
./scripts/package-local.sh

# C 컴퓨터: tar.gz 압축 해제 후 패키지 설치
npm install -g /path/to/agent-company-local

# C 컴퓨터: 어디서든 실행
agent-company start
```

`workdir`는 웹에서 생성/초기화하고, `/api/runtime/init` 시점에 해당 workdir의
RAG 인덱스가 백그라운드로 자동 생성된다.

## A/B 벤치마크 자동화

Baseline vs Candidate를 동일 snapshot/task/timeout으로 반복 실행하려면:

```bash
python3 scripts/benchmark-runtime-ab.py \
  --dataset scripts/benchmark-tasks.sample.json \
  --baseline-cmd "./scripts/agent-company run-task --mode baseline --workdir {worktree} --instruction '{instruction}' --timeout {timeout_sec}" \
  --candidate-cmd "./scripts/agent-company run-task --mode candidate --workdir {worktree} --instruction '{instruction}' --timeout {timeout_sec}" \
  --runs-per-task 3 \
  --regression-gate \
  --gate-min-runs 0 \
  --gate-category-weights "product-feature=1.0,bugfix=1.2,refactor=0.9,operations-policy=0.8"
```

- 결과물: `.agentCompany/benchmarks/ab-<timestamp>/summary.json`, `summary.md`, `runs.ndjson`, `logs/*`
- KPI: 성공률, First-pass 성공률, Median Time-to-Green, Blocked Rate(by reason), 제품 코드 변경 비율, 사용자 개입 횟수
- 회귀 게이트: `regressionGate` 섹션에 기준/체크 결과를 기록하고, `--fail-on-regression` 사용 시 실패 코드를 반환한다.

야간 자동 실행(회귀 게이트 포함):

```bash
export RUNTIME_BENCH_BASELINE_CMD="./scripts/agent-company run-task --mode baseline --workdir {worktree} --instruction '{instruction}' --timeout {timeout_sec}"
export RUNTIME_BENCH_CANDIDATE_CMD="./scripts/agent-company run-task --mode candidate --workdir {worktree} --instruction '{instruction}' --timeout {timeout_sec}"
./scripts/nightly-runtime-benchmark.sh
```

GitHub Actions(`.github/workflows/runtime-nightly-benchmark.yml`)를 사용하면 매일 UTC 18:00에 실행된다.
아래 secrets를 저장해야 한다.

- `RUNTIME_BENCH_BASELINE_CMD`
- `RUNTIME_BENCH_CANDIDATE_CMD`

`agent-company run-task`는 directive draft → submit → 상태 폴링을 자동으로 수행한다.
기본 `workdir`는 현재 디렉터리이며 `--workdir`로 명시할 수 있다.

## Documentation

| 대상 | 위치 | 설명 |
|------|------|------|
| 사람 (개발자/운영자) | [`docs/`](./docs/README.md) | 아키텍처 가이드, API 레퍼런스, Mermaid 다이어그램 |
| AI 에이전트 | [`knowledge-base/`](./knowledge-base/README.md) | RAG 인덱싱된 운영 지식 (에이전트 전용) |
| 운영 헌장 | [`AGENTS.md`](./AGENTS.md) | 프로젝트 규칙 단일 SoT |

## 핵심 문서

- 운영 헌장: [`AGENTS.md`](./AGENTS.md)
- 로드맵: [`knowledge-base/technical/roadmap.md`](./knowledge-base/technical/roadmap.md)
- 아키텍처: [`docs/architecture/overview.md`](./docs/architecture/overview.md)
- API 레퍼런스: [`docs/backend/api-reference.md`](./docs/backend/api-reference.md)
- 빠른 시작: [`docs/operations/getting-started.md`](./docs/operations/getting-started.md)
- 프로그램 구성 SoT: [`knowledge-base/technical/program-composition.md`](./knowledge-base/technical/program-composition.md)
- CEO 지시 체계: [`knowledge-base/operations/ceo-command-orchestration.md`](./knowledge-base/operations/ceo-command-orchestration.md)
- 역할 스케일링: [`knowledge-base/governance/approval-rules/role-capacity-scaling.md`](./knowledge-base/governance/approval-rules/role-capacity-scaling.md)
- API 계약: [`knowledge-base/technical/api-contract.md`](./knowledge-base/technical/api-contract.md)
- 교차 workdir 협업 지침: [`knowledge-base/technical/cross-workdir-collaboration.md`](./knowledge-base/technical/cross-workdir-collaboration.md)
