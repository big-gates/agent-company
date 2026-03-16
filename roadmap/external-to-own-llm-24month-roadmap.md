# 자율 멀티 에이전트 협업 플랫폼 — 24개월 로드맵

## 문서 목적

이 문서는 **agentCompany**의 멀티 에이전트 협업 플랫폼을 기반으로, **에이전트들이 자율적으로 협업하여 업무를 수행하는 범용 시스템**을 만들고, 24개월 안에 **사내 데이터 플라이휠 → 도메인 특화 자체 모델(회사 자산) → 사람 개입 최소화**까지 단계적으로 달성하기 위한 실행 로드맵이다.

> **핵심**: 이 플랫폼은 개발에만 국한되지 않는다.
> 개발, 재무/회계, 사업기획, 법무, HR 등 **어떤 업무 도메인이든** 부서와 에이전트를 구성하여 자율 협업을 수행할 수 있다.
> 첫 진입은 **개발(코딩) 도메인**으로 시작하되, 검증된 플랫폼을 **다른 업무 도메인으로 확장**하는 것이 장기 전략이다.

### 최종 비전

> **사람은 결정적 순간에만 개입하고, 에이전트들이 자율적으로 협업하여 업무를 수행한다.**
> **개발, 재무, 사업, 법무 등 어떤 도메인이든 부서를 구성하여 자율 협업이 가능하다.**
> **각 도메인에 특화된 자체 모델을 보유하여, 외부 모델 의존을 줄이고 회사 고유 자산을 확보한다.**

```
사람 (CEO/PM/담당자)
  │
  │  결정적 순간에만 개입
  │  ┌─ 전략 방향 승인
  │  ├─ 위험 작업 최종 승인
  │  ├─ 도메인 우선순위 조정
  │  └─ 품질 기준 설정
  │
  ▼
┌──────────────────────────────────────────────────────────┐
│              자율 에이전트 오케스트레이션                    │
│                                                          │
│  ┌─ 개발 프로젝트 ──────────────────────────────────┐    │
│  │  Planning → Coding → Review → QA → DevOps       │    │
│  └──────────────────────────────────────────────────┘    │
│                                                          │
│  ┌─ 재무/회계 프로젝트 ─────────────────────────────┐    │
│  │  결산 부서 → 세무 부서 → 감사 부서               │    │
│  └──────────────────────────────────────────────────┘    │
│                                                          │
│  ┌─ 사업기획 프로젝트 ──────────────────────────────┐    │
│  │  시장분석 부서 → 전략 부서 → 보고서 부서          │    │
│  └──────────────────────────────────────────────────┘    │
│                                                          │
│  ┌─ 크로스 도메인 협업 ─────────────────────────────┐    │
│  │  사업기획 ←→ 개발 ←→ 법무 ←→ 재무               │    │
│  └──────────────────────────────────────────────────┘    │
│                                                          │
│       ↕              ↕              ↕                    │
│  RAG Engine      Sandbox       Learning Engine            │
│  Knowledge       Execution     Episodes/Data              │
└──────────────────────────────────────────────────────────┘
         │                        │
    ┌────▼────┐             ┌────▼────┐
    │ 자체 모델 │             │ 외부 모델 │
    │ (회사자산)│             │ (고난도용)│
    └─────────┘             └─────────┘
```

### 멀티 도메인 확장 — 플랫폼의 진짜 강점

> 이 플랫폼의 핵심은 "코딩"이 아니라 **"에이전트 협업 오케스트레이션"**이다.
> 부서와 에이전트의 역할만 바꾸면 어떤 업무 도메인이든 적용된다.

| 도메인 | 부서 예시 | 에이전트 역할 | 도구(Tools) | 자체 모델 |
|---|---|---|---|---|
| **개발** | 백엔드, 프론트, QA, DevOps | Planner, Coder, Reviewer | file_read, git_diff, run_tests | ac-coder-14b |
| **재무/회계** | 결산, 세무, 감사, 예산 | 분석가, 검증자, 보고서작성자 | 엑셀 처리, 재무DB 조회, 규정 체크 | ac-finance-14b |
| **사업기획** | 시장분석, 전략, 영업지원 | 리서처, 기획자, 문서작성자 | 웹 검색, 데이터 분석, 보고서 생성 | ac-business-14b |
| **법무** | 계약검토, 컴플라이언스, 소송 | 검토자, 분석가, 초안작성자 | 계약서 파싱, 판례 검색, 조항 비교 | ac-legal-7b |
| **HR** | 채용, 평가, 교육, 복리후생 | 스크리너, 평가자, 스케줄러 | 이력서 분석, 일정 관리, 평가 산출 | ac-hr-7b |
| **마케팅** | 콘텐츠, 퍼포먼스, 브랜드 | 카피라이터, 분석가, 캠페인 매니저 | 광고 API, A/B 테스트, 통계 분석 | ac-marketing-7b |

**바뀌는 것** vs **안 바뀌는 것**:

| 도메인마다 바뀌는 것 | 플랫폼 공통 (안 바뀌는 것) |
|---|---|
| 에이전트 페르소나/역할 (knowledge-base) | 오케스트레이터 (mcp-server) |
| 도구 세트 (tool executor) | 부서 구조/태스크 관리 |
| RAG 지식 (knowledge-base) | 승인 게이트/전결 매트릭스 |
| 자체 파인튜닝 모델 | Learning 엔진/자기 진화 루프 |
| 벤치마크/평가 태스크 | Web Dashboard 관제 센터 |
| 안전 정책/위험 범위 | 모델 라우팅/비용 관리 |

**크로스 도메인 협업** (기존 EventBus 활용):
```
예: "신규 서비스 런칭" 프로젝트

사업기획 부서 ──→ 시장분석 + 사업계획서 생성
       │
       ▼
개발 부서 ──→ 프로토타입 구현
       │
       ▼
법무 부서 ──→ 약관/개인정보 검토
       │
       ▼
재무 부서 ──→ 수익성 분석 + 예산 산출
       │
       ▼
마케팅 부서 ──→ GTM 전략 + 콘텐츠 초안
       │
       ▼
[사람] ──→ 최종 Go/No-Go 결정 (결정적 순간)
```

### 핵심 원칙

1. **사람 개입 최소화가 궁극적 목표다.** 에이전트들이 자율적으로 계획→구현→검증→배포까지 수행하고, 사람은 방향 설정과 최종 승인만 한다.
2. **멀티 에이전트 협업이 엔진이다.** 단일 모델이 전부 하는 것이 아니라, 전문 에이전트들이 부서별로 분업한다.
3. **도메인 특화 자체 모델이 회사 자산이다.** Opus/Codex 급을 처음부터 만드는 것이 아니라, 오픈소스 모델을 도메인별로 파인튜닝하여 "우리 도메인에서 Opus보다 잘하는 모델"을 만든다.
4. 초반에는 Opus/Codex 같은 외부 모델로 시작하되, **데이터 플라이휠을 돌려 점진적으로 자체 모델로 전환**한다.
5. 먼저 **제품, 데이터, 평가 체계, 안전 정책**을 만든다.
6. 모델 교체가 쉬운 **model-agnostic agent platform** 구조로 설계한다.
7. 최종 구조는 **쉬운 작업 = 자체 모델, 고난도 작업 = 외부 모델**의 혼합 라우팅이다.

### 사람 개입 최소화 — 단계적 자율성 확보

| 단계 | 시기 | 사람 역할 | 에이전트 자율 범위 |
|---|---|---|---|
| **Level 0: 도구** | Month 0~3 | 매 단계 승인 | 지시받은 작업만 수행 |
| **Level 1: 어시스턴트** | Month 3~6 | 최종 결과 승인 | 계획→구현→검증 자율 수행, 결과만 사람에게 제출 |
| **Level 2: 자율 팀** | Month 6~12 | 위험 작업만 승인 | 대부분 자율 수행, 위험 판단 시에만 에스컬레이션 |
| **Level 3: 자율 조직** | Month 12~18 | 방향 설정 + 예외 처리 | 태스크 발견→할당→실행→검증→배포까지 자율 |
| **Level 4: 자기 진화** | Month 18~24 | 전략 결정만 | 스스로 벤치마크 분석 → 약점 파악 → 학습 데이터 생성 → 자기 개선 |

### 회사 자산 전략 — 무엇이 자산이 되는가

> Opus/GPT-4급 foundation model을 처음부터 학습하는 것은 **비현실적**이다 (수천억 원 + 수백명 연구진 필요).
> 대신 아래 4가지가 **다른 회사가 쉽게 복제할 수 없는 진짜 회사 자산**이 된다.

| 자산 | 설명 | 외부에서 살 수 없는 이유 |
|---|---|---|
| **도메인 특화 파인튜닝 모델** | 오픈소스 base model + 사내 데이터 SFT/DPO | 사내 코드/규칙/패턴으로 학습됨 |
| **데이터 플라이휠** | trajectory, preference, benchmark 데이터셋 | 실제 사용에서만 나오는 데이터 |
| **평가 체계** | 사내 벤치마크, failure taxonomy, 자동 리그레션 감지 | 사내 현실 문제 기반 |
| **오케스트레이션 플랫폼** | 멀티 에이전트 협업 + 자율성 제어 + 정책 엔진 | 도메인 지식이 녹아든 시스템 |

### 경쟁 제품 대비 차별점

| | 단일 에이전트 (Claude Code, Cursor) | agentCompany 방식 |
|---|---|---|
| 복잡한 태스크 | 하나의 모델이 전부 처리 | 전문 에이전트들이 부서별 분업 |
| 품질 보증 | 사용자가 직접 확인 | 내부 Review 에이전트가 자율 검증 |
| 도메인 지식 | 프롬프트에 의존 | RAG + 부서별 자체 모델로 전문성 축적 |
| 학습 | 없음 (세션 간 기억 없음) | 에피소드 기반 자기 개선 + 자체 모델 진화 |
| 멀티 파일 수정 | 하나의 컨텍스트에서 처리 | 부서별 병렬 처리 후 통합 |
| 사람 개입 | 매 단계 사람이 판단 | 결정적 순간에만 사람 개입 |
| 비용 구조 | 100% 외부 모델 의존 | 자체 모델 + 외부 모델 혼합 (비용 절감) |
| 제품 개발 | 단일 태스크 단위 | 에이전트 조직이 프로젝트 단위로 자율 수행 |

---

# 0. 최종 상태 정의

24개월 후 목표 상태는 다음과 같다.

### 자율 에이전트 협업
- **에이전트 조직이 프로젝트 단위로 제품을 자율 개발**한다.
- 사람은 **방향 설정, 아키텍처 승인, 위험 작업 최종 승인**만 수행한다.
- 태스크 발견 → 부서 배정 → 계획 → 구현 → 검증 → PR 생성까지 에이전트가 자율 수행한다.
- 실패 시 자동 재시도, 에스컬레이션, 크로스 부서 협업이 사람 개입 없이 진행된다.

### 인터페이스 — Web이 주력, CLI/IDE는 보조
- **Web Dashboard (주력)**: 멀티 프로젝트 × 멀티 부서 관리, 에이전트 자율 실행 모니터링, 승인 게이트, 성능/비용 대시보드, 자기 진화 추이 시각화.
- **CLI/IDE (보조)**: 개발자 개인이 로컬에서 빠르게 단일 태스크를 요청하는 진입점.
- **API**: 외부 시스템(이슈 트래커, CI/CD)과 연동하여 에이전트가 자동으로 태스크를 수신.

> **왜 Web이 주력인가**: 여러 프로젝트 × 여러 부서 × 여러 에이전트의 자율 협업을 CLI로 관리하는 것은 비현실적이다.
> 프로젝트 전체 상태 파악, 부서 간 협업 흐름 시각화, 승인 게이트 처리, 비용/성능 분석은 모두 웹 인터페이스가 적합하다.
> 또한 agentCompany는 이미 Web Dashboard(React/Vite)가 구축되어 있어 이를 주력으로 확장하는 것이 자연스럽다.

### 자체 모델 (회사 자산)
- **개발 도메인 특화 모델**: 사내 프레임워크, 비즈니스 로직, 테스트 패턴에 Opus보다 강한 자체 모델.
- **비개발 도메인 특화 모델**: 재무/회계, 사업기획, 법무 등 업무 도메인별 자체 모델.
- **역할별 전문 모델**: Planner 모델, Coder 모델, Reviewer 모델 각각 최적화.
- 쉬운 작업의 **60~80%를 자체 모델**이 처리, 고난도만 외부 모델 사용.
- 월간 외부 모델 비용이 초반 대비 **70% 이상 절감**.

### 지속적 자기 개선
- learning-engine이 에피소드 분석 → 약점 파악 → 학습 데이터 자동 생성 → 모델 재튜닝.
- 사내 벤치마크와 실제 사용자 수용률을 통해 주간 단위로 성능을 측정한다.
- 에이전트가 스스로 "어디서 실패하는지" 분석하고 개선 제안을 생성한다.

---

# 1. 전체 단계 요약

## Phase A. Web 기반 자율 에이전트 플랫폼 구축 (0~3개월)
- 기존 Web Dashboard를 자율 에이전트 관제 센터로 확장 (프로젝트/부서/태스크 자율 실행 모니터링)
- 승인 게이트 UI, 에이전트 협업 흐름 시각화, 실시간 진행 상황 추적
- CLI는 개발자 개인용 보조 인터페이스로 최소 구현
- **자율성 Level 0→1**: 매 단계 승인 → 최종 결과만 승인으로 전환

## Phase B. 벤치마크 + 데이터 플라이휠 + 자율 팀 (3~6개월)
- 사내 벤치마크 구축 및 외부 모델(Opus/Codex) 기반 MVP 검증
- accept/reject, patch, tool trajectory, 테스트 로그 축적 — **자체 모델 학습 데이터의 씨앗**
- Web Dashboard에 비용/성능 분석 대시보드 추가
- **자율성 Level 1→2**: 위험 작업만 사람이 승인하는 구조로 전환
- 첫 내부 베타 및 관찰

## Phase C. 검색/인덱싱 고도화 + 외부 연동 + 자율 조직화 (6~9개월)
- RAG 엔진 코드 검색 강화 (tree-sitter, symbol index)
- 이슈 트래커/CI/CD 연동 — 에이전트가 외부 시스템에서 자동으로 태스크 수신
- VS Code extension (개발자 개인용 보조 인터페이스)
- 모델 라우팅 구조 도입 — **자체 모델 투입 준비**
- **자율성 Level 2→3**: 에이전트가 이슈 트래커에서 태스크를 자동 수신하여 처리

## Phase D. 자체 모델 구축 + 서빙 — 회사 자산화 (9~18개월)
- 오픈소스 7B~14B 모델(Llama, Qwen, DeepSeek 등) 기반 **도메인 특화 SFT**
- **역할별 전문 모델**: Planner 모델, Coder 모델, Reviewer 모델 각각 파인튜닝
- vLLM 기반 사내 서빙 도입 — **외부 모델 비용 절감 본격화**
- 작업 난이도에 따라 자체 모델/외부 모델 혼합 라우팅
- **자율성 Level 3 안정화**: 대부분 태스크를 사람 개입 없이 처리

## Phase E. 자기 진화 + 멀티 도메인 확장 (18~24개월)
- 개발 도메인에서 검증된 플랫폼을 **재무/회계, 사업기획, 법무 등 다른 업무 도메인으로 확장**
- 부서별 전문 에이전트를 **자체 도메인 특화 모델**로 전환 — "해당 도메인에서 Opus보다 잘하는 모델"
- preference tuning(DPO), tool-use trajectory 개선
- **자율성 Level 4**: 에이전트가 스스로 벤치마크 분석 → 약점 파악 → 학습 데이터 생성 → 자기 개선
- **크로스 도메인 협업**: 개발 + 재무 + 법무가 하나의 프로젝트에서 자율 협업
- 최고난도만 외부 frontier model에 위임, 나머지는 자체 모델로 처리
- 외부 모델 비용 **70% 이상 절감 달성**

---

# 2. 현재 자산과 활용 계획

> agentCompany는 이미 상당한 기반이 구축되어 있다.
> 이 자산들은 **도메인에 관계없이** 범용으로 사용 가능한 플랫폼 인프라다.

### 이미 있는 것 (도메인 무관 — 범용 플랫폼)

| 현재 자산 | 범용 플랫폼에서의 역할 |
|---|---|
| **mcp-server** (Rust/Axum) | 에이전트 오케스트레이션 백엔드, REST/WebSocket API |
| **Web Dashboard** (React) | 멀티 프로젝트 × 멀티 부서 관리, 태스크 모니터링, 승인 게이트 |
| **부서/에이전트 구조** | 어떤 도메인이든 부서와 역할을 정의하면 동작 |
| **PLAN→WORK→REVIEW 사이클** | 도메인 무관한 범용 업무 실행 사이클 |
| **RAG 엔진** (Python/ChromaDB) | 도메인별 지식 검색 (코드, 재무 규정, 법률 판례 등) |
| **Learning 엔진** (Python/PyTorch) | accept/reject 데이터로 에이전트 성능 개선 (도메인 무관) |
| **모델 라우팅** (claude/gemini/codex) | 쉬운 작업은 작은 모델, 어려운 작업은 큰 모델 |
| **크로스 부서 협업** (EventBus) | 크로스 도메인 협업에도 그대로 적용 가능 |
| **Knowledge Base** (Markdown/RAG) | 도메인별 지식 베이스로 확장 가능 |

### 새로 만들어야 하는 것

| 필요한 것 | 설명 | 우선순위 |
|---|---|---|
| **Web Dashboard 확장** | 자율 에이전트 관제 센터 — 승인 게이트, 협업 흐름 시각화, 비용/성능 대시보드 | **최우선** |
| **외부 시스템 연동 API** | 이슈 트래커/CI/CD에서 에이전트가 자동 태스크 수신 | 높음 |
| **CLI 인터페이스** | 개발자가 터미널에서 단일 태스크를 요청하는 보조 진입점 | 중간 |
| **IDE Extension** | VS Code/JetBrains에서 인라인으로 사용하는 보조 진입점 | 중간 |
| **사내 벤치마크** | 사내 코드베이스 기반 평가 태스크셋 | 높음 |
| **사내 튜닝 모델** | 오픈소스 모델 + SFT/DPO — 회사 자산 (Phase D부터) | Phase D |
| **내부 서빙 인프라** | vLLM 기반 추론 클러스터 (Phase D부터) | Phase D |

---

# 3. 팀 구조와 역할 정의

## 필수 역할

### 3.1 Product Owner / PM
- 어떤 팀의 어떤 문제를 먼저 푸는지 결정
- 성공 KPI 정의
- 사내 베타 사용자 모집 및 피드백 관리

### 3.2 Agent Platform Engineer
- 멀티 에이전트 오케스트레이터, 부서 구조, 태스크 라우팅 개발
- CLI/IDE 연동
- 코딩 태스크 어댑터 구현
- 로그/추적 시스템 구축

### 3.3 Infra / MLOps Engineer
- 샌드박스 환경, 실행 워커, GPU/서빙 환경 구축
- vLLM, 배포, 캐시, 스케일링 관리
- 데이터 저장 파이프라인 운영

### 3.4 Applied ML Engineer
- 데이터셋 설계, SFT/DPO 학습 파이프라인 구축
- 모델 평가/분석
- 라우팅 정책 및 reranker 개발
- learning-engine 고도화

### 3.5 Developer Champions (각 팀 대표)
- 실제 태스크 정의
- 실패 사례 제공
- 수용/거절 이유 피드백
- benchmark 검증

## 권장 최소 인원
- PM 1
- Agent/Backend 2
- IDE/CLI/Frontend 1
- Infra/MLOps 1
- Applied ML 1
- QA/Release/보안 협업 0.5~1

총 6~7명 수준이 가장 현실적이다.

---

# 4. 24개월 세부 로드맵

## Month 1 — 문제 정의와 자율 에이전트 플랫폼 설계

### 목표
- "자율 멀티 에이전트 제품 개발 플랫폼"의 범위와 제약을 고정한다.
- 기존 Web Dashboard를 자율 에이전트 관제 센터로 확장하는 구조를 설계한다.

### 해야 할 일
- 첫 타깃 팀 1개 선정
  - 예: Kotlin/Spring 백엔드팀
- 첫 지원 언어 1개 선정
  - 예: Kotlin
- 첫 지원 워크플로 3개 선정
  - 버그 수정
  - 테스트 추가
  - 리팩터링 제안
- 위험 범위 정의
  - git push 금지
  - 배포 명령 금지
  - DB schema 변경 금지
  - 외부 네트워크 기본 차단
- **Web Dashboard 확장 설계**
  - 프로젝트 × 부서 × 에이전트의 자율 실행 상태를 한눈에 파악하는 뷰
  - 에이전트 사이클(PLAN→WORK→REVIEW) 진행 상황 실시간 시각화
  - 승인 게이트 UI — 사람이 개입해야 하는 지점만 명확하게 표시
  - 에이전트 간 협업 흐름 다이어그램 (어떤 부서가 어떤 부서에 요청했는지)
  - 자율 실행 모드 설정 (Level 0~4 자율성 수준 조절)
- 인터페이스 우선순위 설계
  - **Web Dashboard = 주력** — 프로젝트/부서/에이전트 관리, 모니터링, 승인, 분석
  - **CLI = 보조** — 개발자 개인이 로컬에서 단일 태스크 요청 시
  - **API = 연동** — 이슈 트래커/CI/CD에서 자동 태스크 수신
- 성공 KPI 초안 작성
  - task success rate
  - patch acceptance rate
  - rollback rate
  - **자율 처리율** (사람 개입 없이 완료된 태스크 비율)
  - **승인 게이트 응답 시간** (사람이 승인 요청을 얼마나 빨리 처리하는지)

### 산출물
- PRD 1부 (자율 멀티 에이전트 제품 개발 플랫폼)
- 범위 문서 1부
- Web Dashboard 확장 설계서 (와이어프레임)
- 보안/권한 초안
- KPI 문서 1부

### 완료 조건
- "이 시스템은 어디까지 자율 실행하고 어디서 사람이 개입하는가?"에 대해 팀이 동일한 답을 말할 수 있어야 함
- "왜 단일 에이전트가 아니라 멀티 에이전트인가?"에 대한 명확한 답이 있어야 함

---

## Month 2 — 사내 벤치마크 1차 구축

### 목표
- 외부 benchmark가 아니라 사내 현실 문제를 먼저 시험지로 만든다.
- 멀티 에이전트와 단일 에이전트의 성능 차이를 측정할 기준을 확보한다.

### 해야 할 일
- 실제 태스크 50개 수집
  - bugfix 20
  - test writing 10
  - refactoring 10
  - docs/PR summary 10
- 각 태스크에 다음 필드 포함
  - repo
  - base commit
  - problem statement
  - acceptance criteria
  - 관련 파일 힌트
  - 정답 patch(가능하면)
  - 재현 테스트
  - 난이도
  - **예상 담당 부서** (어떤 전문 에이전트가 처리해야 하는지)
- 실패 taxonomy 정의
  - wrong file
  - wrong root cause
  - syntax error
  - hallucinated symbol
  - incomplete fix
  - regression introduced
  - **agent coordination failure** (에이전트 간 소통 실패)
  - **wrong department routing** (잘못된 부서 배정)
- benchmark 실행 포맷 결정
  - YAML/JSONL 기반 태스크 정의
- **A/B 비교 프레임워크**: 동일 태스크를 (1) 단일 에이전트 (2) 멀티 에이전트로 실행 비교

### 산출물
- `benchmark/tasks/*.yaml`
- failure taxonomy 문서
- 평가 스크립트 초안
- 단일 vs 멀티 에이전트 비교 프레임워크

### 완료 조건
- 동일 태스크를 여러 모델/프롬프트/에이전트 구성으로 반복 평가 가능해야 함

---

## Month 3 — Web Dashboard 자율 실행 UI + CLI 보조 인터페이스

### 목표
- Web Dashboard를 자율 에이전트 관제 센터로 확장한다.
- CLI는 개발자 개인용 보조 인터페이스로 최소 구현한다.

### Web Dashboard 확장 — 자율 에이전트 관제 센터

```
┌─────────────────────────────────────────────────────────────┐
│  프로젝트 대시보드                                           │
│  ┌──────────────┐ ┌──────────────┐ ┌──────────────┐        │
│  │ Project A    │ │ Project B    │ │ Project C    │        │
│  │ 3개 부서 활동 │ │ 2개 부서 활동 │ │ 대기 중      │        │
│  │ 태스크 12/15 │ │ 태스크 8/10  │ │              │        │
│  └──────────────┘ └──────────────┘ └──────────────┘        │
├─────────────────────────────────────────────────────────────┤
│  승인 대기 (3건)                                    [승인 게이트] │
│  ⚠ Project A > 백엔드 부서 > DB 스키마 변경 — 승인 필요    │
│  ⚠ Project B > QA 부서 > 배포 스크립트 수정 — 리뷰 필요   │
│  ⚠ Project A > 보안 리뷰 > 인증 로직 변경 — 최종 승인     │
├─────────────────────────────────────────────────────────────┤
│  에이전트 협업 흐름 (실시간)                                  │
│  Planner ──→ Coder ──→ Reviewer ──→ ✅ 완료                │
│  Planner ──→ Coder ──→ Reviewer ──→ 🔄 재수정 요청         │
│  QA Agent ────────→ 테스트 실행 중...                       │
├─────────────────────────────────────────────────────────────┤
│  비용/성능    자체모델 45% │ 외부모델 55% │ 월 비용 $1,234   │
└─────────────────────────────────────────────────────────────┘
```

### 해야 할 일

#### Web Dashboard (주력)
- 프로젝트 × 부서 × 에이전트 자율 실행 대시보드
- 에이전트 사이클 실시간 진행 상황 (WebSocket 기반, 기존 인프라 활용)
- **승인 게이트 UI** — 사람이 개입해야 하는 지점만 모아서 표시
  - 위험 작업 승인/거절 버튼
  - diff preview + 에이전트의 판단 근거 표시
  - 일괄 승인 기능 (신뢰도 높은 건은 한 번에 처리)
- 에이전트 간 협업 흐름 시각화 (어떤 에이전트가 어떤 에이전트에 핸드오프했는지)
- 자율성 레벨 설정 UI (프로젝트별/부서별로 Level 0~4 조절)
- 태스크 큐 관리 (우선순위 조정, 수동 태스크 추가)

#### CLI (보조)
- 개발자 개인이 로컬에서 빠르게 단일 태스크를 요청하는 용도
- `ask`, `fix`, `test`, `review`, `explain`, `status` 최소 명령
- 결과는 Web Dashboard에서도 확인 가능

#### 샌드박스 환경 연결
- 기존 mcp-server의 workspace lifecycle manager 활용
- 최소 툴 6종: file_read, file_write, grep_search, list_files, git_diff, run_tests

### 산출물
- Web Dashboard v2 (자율 에이전트 관제 센터)
- 승인 게이트 UI
- CLI 최소 패키지 (보조)
- quickstart 문서

### 완료 조건
- Web Dashboard에서 프로젝트 × 부서의 자율 실행 상태를 한눈에 파악할 수 있어야 함
- 승인이 필요한 건만 모아서 빠르게 처리할 수 있어야 함
- CLI로도 단일 태스크 요청 → 결과 수신이 가능해야 함

---

## Month 4 — 에이전트 사이클 코딩 최적화

### 목표
- 코딩 태스크에 맞게 에이전트 사이클을 최적화한다.
- 단일 에이전트 대비 멀티 에이전트의 품질 우위를 확보한다.

### 에이전트 사이클 코딩 특화
```
1. Planner 에이전트: 문제 해석 → 관련 파일 후보 → 수정 계획
2. Coder 에이전트: patch 생성 → 테스트 실행 → 실패 시 재수정
3. Reviewer 에이전트: patch 품질 검증 → 위험 요소 평가 → 승인/거절
4. (선택) QA 에이전트: 회귀 테스트 → 사이드 이펙트 검증
```

### 해야 할 일
- 코딩 전용 에이전트 페르소나 정의 (knowledge-base에 추가)
- Planner: 코드 분석/계획 전문 → 파일 탐색 범위 최소화
- Coder: patch 생성 전문 → retry budget, 최소 변경 원칙
- Reviewer: 코드 리뷰 전문 → regression 감지, 스타일 일관성
- 에이전트 간 handoff 최적화
  - Planner → Coder: 수정 계획 + 관련 파일 목록 전달
  - Coder → Reviewer: patch diff + 테스트 결과 전달
  - Reviewer → Coder: 거절 사유 + 수정 힌트 전달
- output schema 고정
  - plan
  - changed files
  - diff summary
  - test summary
  - risk note
  - **review verdict** (Reviewer의 판단)
- retry budget 도입 (Coder↔Reviewer 간 최대 재시도 횟수)

### 산출물
- 코딩 전용 에이전트 페르소나 3종 (Planner, Coder, Reviewer)
- optimized agent cycle for coding
- structured output schema
- benchmark 결과: 단일 에이전트 vs 멀티 에이전트 비교

### 완료 조건
- 50개 사내 태스크 중 최소 10개 이상에서 의미 있는 patch 제안이 가능해야 함
- Reviewer가 잡아낸 문제 목록이 실제 가치가 있음을 확인

---

## Month 5 — 첫 내부 베타 및 관찰

### 목표
- 작은 그룹에게 배포하고, 실제 사용 로그를 얻는다.

### 해야 할 일
- 베타 사용자 5~10명 모집
- 주간 피드백 루프 운영
- 사용 로그 수집
  - prompt/task type
  - files read
  - tools called
  - patch accepted/rejected
  - tests passed/failed
  - **agent cycle trace** (어떤 에이전트가 어떤 순서로 실행했는지)
  - **review verdict log** (Reviewer의 판단과 실제 사용자 판단의 일치율)
- reject reason 수집 UI 추가

### 핵심 KPI
- weekly active developers
- acceptance rate
- revert/rollback rate
- median time-to-first-patch
- **reviewer accuracy** (Reviewer가 approve한 것 중 사용자도 accept한 비율)
- **multi-agent vs single-agent quality** (같은 태스크 대비 품질 차이)

### 산출물
- beta report #1
- top 20 failure list
- improve backlog
- 멀티 에이전트 효과 분석 리포트

### 완료 조건
- "어디서 깨지는지"가 감이 아니라 로그로 보이기 시작해야 함
- 멀티 에이전트의 실질적 가치가 숫자로 확인되어야 함

---

## Month 6 — 데이터 플라이휠 설계 고도화

### 목표
- 쌓이는 데이터를 학습 가능한 형태로 정제하기 시작한다.
- 기존 learning-engine과 연결한다.

### 데이터 카테고리 정의
- Task dataset — 사용자 요청 + 태스크 정의
- Trajectory dataset — 에이전트 사이클 전체 trace (Planner→Coder→Reviewer)
- Patch dataset — 생성된 patch + accept/reject 결과
- Preference dataset — Reviewer의 판단 + 사용자의 판단 비교
- Test-failure dataset — 실패한 테스트 + 원인 분석
- Retrieval dataset — RAG 검색 쿼리 + 선택된 문서 + 유용성 피드백

### 해야 할 일
- raw event schema → curated dataset schema 설계
- JSONL 포맷 정의
- trajectory 저장 포맷 정의
  - agent role (planner/coder/reviewer)
  - search query
  - selected file
  - edit diff
  - test command
  - retry cause
  - **review feedback** (Reviewer의 판단 내용)
  - **handoff context** (에이전트 간 전달된 정보)
- privacy/redaction pipeline 추가
- learning-engine 연동
  - 에피소드 기록 → 리플렉션 → 인사이트 축적 파이프라인 활성화
  - 진화적 프롬프트 최적화와 코딩 태스크 데이터 연결

### 산출물
- dataset schema doc
- ETL job v1
- redaction rules
- learning-engine 연동 설계서

### 완료 조건
- 제품 로그가 바로 학습/평가 데이터로 변환될 수 있어야 함
- learning-engine이 코딩 태스크 에피소드를 처리할 수 있어야 함

---

## Month 7 — 검색/인덱싱 고도화

### 목표
- 긴 프롬프트보다 더 중요한 repo intelligence를 만든다.
- 기존 RAG 엔진(ChromaDB + BM25)을 코드 검색에 특화시킨다.

### 해야 할 일
- tree-sitter 기반 symbol index
- import/call relation index
- test ↔ source mapping
- build target mapping
- codeowner / module owner mapping
- recent changed files 가중치
- project rules file 지원
- **부서별 검색 전문성**: 백엔드 부서 에이전트는 서버 코드에, QA 부서 에이전트는 테스트 코드에 가중치

### 산출물
- symbol search service (RAG 엔진 확장)
- indexing pipeline
- repo metadata store

### 완료 조건
- 잘못된 파일을 열어서 실패하는 비율이 유의미하게 감소해야 함

---

## Month 8 — IDE 연동 1차 (VS Code 우선) + Web Dashboard 고도화

### 목표
- 개발자 일상 흐름(IDE) 안으로 들어간다 — 보조 인터페이스 확장.
- Web Dashboard에 자체 모델 성능/비용 대시보드를 추가한다.

### VS Code Extension (보조 인터페이스)
- editor selection/context 전달
- inline diff preview
- side panel에 plan/test/result 표시
  - 에이전트 사이클 진행 상황을 심플하게 표시 (Planning... → Coding... → Reviewing...)
- 승인/거절/수정 요청 버튼
- **Web Dashboard 연동**: IDE에서 시작한 태스크를 Web Dashboard에서도 모니터링 가능

### Web Dashboard 고도화
- 모델별 비용 추적 대시보드 (외부 vs 자체 모델 비용 비교)
- 에이전트 역할별 성능 분석 (Planner/Coder/Reviewer 각각의 성공률)
- 부서별 자율 처리율 추이 그래프
- 사용성 로그 분석 화면

### 산출물
- VS Code extension v0
- Web Dashboard v3 (비용/성능 분석)
- UX instrumentation

### 완료 조건
- 베타 사용자가 IDE에서도 단일 태스크를 요청할 수 있어야 함
- Web Dashboard에서 비용과 성능을 실시간으로 모니터링할 수 있어야 함

---

## Month 9 — 라우팅 구조 도입

### 목표
- 모델을 하나만 쓰지 않는 구조로 변경한다.
- 에이전트 역할별로 최적의 모델을 매핑한다.

### 모델 역할 분리 — 에이전트별 매핑

| 에이전트 역할 | 모델 티어 | 이유 |
|---|---|---|
| **Planner** | mid-tier | 계획/분석은 중간 성능으로 충분 |
| **Coder** (쉬운 태스크) | mid-tier / cheap | 단일 파일 수정, 테스트 추가 |
| **Coder** (고난도 태스크) | high-end | 멀티파일 수정, 복잡한 로직 |
| **Reviewer** | mid-tier | 패턴 매칭 기반 검증 |
| **Classifier/Router** | cheap | 태스크 분류, PR summary |

### 해야 할 일
- model adapter interface 표준화 (기존 claude/gemini/codex 확장)
- provider abstraction 구현
- 에이전트 역할별 모델 할당 정책
- fallback strategy 정의
- 비용/지연 시간 로깅
- **부서별 모델 예산 관리**: 부서별 외부 API 사용량 추적

### 산출물
- model router (에이전트 역할 기반)
- provider adapters
- routing policy config

### 완료 조건
- 특정 공급자 모델이 바뀌어도 제품이 깨지지 않아야 함
- 에이전트별 모델 변경이 config 수준에서 가능해야 함

---

## Month 10 — 사내 벤치마크 2차 확대

### 목표
- benchmark를 150~200개 이상으로 늘린다.

### 해야 할 일
- 팀 확대
  - 백엔드 → 모바일 또는 프론트 1팀 추가
- 난이도별 태스크 분포 조정
- build/test time budget 반영
- benchmark nightly run 자동화
- leaderboards 대시보드 구축 (Web Dashboard에 통합)
- **에이전트 구성별 비교**: 같은 태스크를 다른 에이전트 조합으로 실행하여 최적 구성 탐색

### 산출물
- benchmark v2
- automated report
- per-task failure dashboard
- 에이전트 구성 최적화 리포트

### 완료 조건
- 프롬프트/모델/검색/에이전트 구성 변경이 숫자로 비교 가능해야 함

---

## Month 11 — 사내 모델 실험 준비 완료

### 목표
- 첫 SFT 실험에 들어갈 수 있는 데이터/인프라 준비를 끝낸다.

### 해야 할 일
- SFT용 dataset 1차 생성
  - instruction → response
  - issue → patch plan (Planner 학습용)
  - code context → edit proposal (Coder 학습용)
  - patch → review verdict (Reviewer 학습용)
  - failure log → diagnosis
- train/val/test split 설계
- leakage 방지 정책 수립
- baseline open-source model 후보 선정
  - 7B~14B instruct/code model
- LoRA/QLoRA 학습 경로 결정
- **에이전트 역할별 데이터 분리**: Planner/Coder/Reviewer 각각의 학습 데이터를 별도 구성

### 산출물
- training dataset v1 (역할별)
- model selection note
- experiment plan

### 완료 조건
- 외부 모델 없이도 "첫 사내 튜닝 실험"을 시작할 수 있어야 함

---

# Year 2 시작

## Month 12 — 첫 사내 SFT 실험

### 목표
- 오픈소스 모델에 사내 데이터로 instruction tuning을 걸어본다.
- **에이전트 역할별로 다른 모델을 학습**하는 것도 실험한다.

### 해야 할 일
- 7B급 모델로 빠른 실험
- task-specific SFT 데이터 사용
- 평가셋으로 baseline 대비 비교
- 과적합/암기 여부 점검
- **역할별 실험**:
  - Reviewer 전용 모델 (patch quality 판단)
  - Planner 전용 모델 (파일 탐색 + 계획 수립)
  - 범용 Coder 모델

### 학습 데이터 우선순위
1. 계획/설명 포맷 맞추기
2. 사내 코딩 규칙 반영
3. 테스트 우선 실행 습관 반영
4. 수정 범위 최소화
5. **리뷰 판단 패턴** (approve/reject 기준)

### 산출물
- `model-internal-sft-v0` (범용)
- `model-reviewer-sft-v0` (Reviewer 전용)
- train/eval report #1

### 완료 조건
- 작은 작업군에서라도 외부 모델 대비 유의미한 비용 절감 또는 동등 성능이 보여야 함

---

## Month 13 — 사내 모델 사용처 한정 도입

### 목표
- 처음부터 patch generation 전체를 맡기지 말고, 특정 에이전트 역할부터 투입한다.

### 추천 적용 순서 (리스크 낮은 것부터)
1. **Classifier/Router** — task classification, department routing
2. **Reviewer** — patch reranking, review verdict
3. **Planner** — retrieval query rewrite, plan generation
4. **Coder** (쉬운 태스크만) — 단일 파일 수정, 테스트 추가

### 해야 할 일
- low-risk 에이전트 역할에 내부 모델 라우팅
- 품질 가드 추가
- human fallback 조건 정의
- **shadow mode**: 내부 모델과 외부 모델을 동시 실행하여 결과 비교

### 산출물
- internal-model routing policy v1 (에이전트 역할별)
- low-risk deployment report
- shadow mode 비교 리포트

### 완료 조건
- 사용자가 내부 모델 사용 여부를 거의 의식하지 않을 정도로 자연스럽게 동작해야 함

---

## Month 14 — Preference 데이터 축적 및 DPO 준비

### 목표
- accept/reject 데이터를 선호 학습에 쓸 수 있도록 정리한다.
- Reviewer의 판단 데이터를 preference data로 활용한다.

### 해야 할 일
- chosen vs rejected 응답쌍 생성
  - **Reviewer approved + user accepted** → chosen
  - **Reviewer rejected** 또는 **user rejected** → rejected
- partial accept를 어떻게 라벨링할지 정의
- patch 선호 기준 정의
  - 안전성
  - 최소 변경
  - 테스트 통과 가능성
  - 코드 스타일 일관성
- DPO candidate dataset 생성
- **Reviewer 판단 일치율 분석**: Reviewer의 판단이 사용자 판단과 얼마나 일치하는지

### 산출물
- preference dataset v1
- DPO experiment spec
- Reviewer 정확도 리포트

### 완료 조건
- "좋은 patch/나쁜 patch" 기준이 문서화되어야 함

---

## Month 15 — vLLM 기반 사내 서빙 도입

### 목표
- 외부 API와 분리된 내부 추론 인프라를 갖춘다.

### 해야 할 일
- vLLM OpenAI-compatible serving 구축
- internal gateway 설계
- auth / rate limiting / logging / retry 구현
- prompt caching / response caching 검토
- 모델 버전별 canary 배포 지원
- **에이전트 역할별 모델 엔드포인트 분리**: Planner/Coder/Reviewer 각각 다른 모델 서빙 가능

### 산출물
- internal inference gateway
- vLLM cluster v1
- serving runbook

### 완료 조건
- 애플리케이션 입장에서 외부 API와 내부 API가 같은 인터페이스로 호출되어야 함
- mcp-server의 model adapter가 내부 서빙으로 투명하게 전환 가능해야 함

---

## Month 16 — 사내 모델 성능 확장

### 목표
- 사내 모델이 처리 가능한 작업 범위를 넓힌다.

### 해야 할 일
- multi-file edit 데이터 추가
- 더 긴 컨텍스트 실험
- retrieval-augmented editing 실험
- patch selection/reranking 모델 분리 검토
- task difficulty classifier 도입
- **크로스 부서 태스크 데이터 추가**: 프론트+백엔드 동시 수정 같은 복합 태스크

### 산출물
- internal-sft-v1
- routing by task difficulty (에이전트 역할 × 태스크 난이도 매트릭스)

### 완료 조건
- 쉬운 태스크의 상당 비율을 내부 모델이 처리할 수 있어야 함

---

## Month 17 — 멀티 언어/프레임워크 확장

### 목표
- 1개 언어 전용에서 멀티 언어/멀티 프레임워크 제품으로 확장한다.
- 부서 구조를 활용하여 언어별/프레임워크별 전문 부서를 구성한다.

### 해야 할 일
- Kotlin 외에 TypeScript/Swift/Java 등 1~2개 추가
- 언어별 benchmark 분리
- project rule template 표준화
- 언어별 retrieval rules 구축
- **언어별 전문 부서 구성**:
  - Kotlin 백엔드 부서
  - TypeScript 프론트엔드 부서
  - Swift 모바일 부서
  - 각 부서에 해당 언어 전문 에이전트 배치

### 산출물
- benchmark v3 (multi-language)
- multi-language routing rules
- 언어별 부서 페르소나 문서

### 완료 조건
- 같은 제품으로 서로 다른 팀이 기본 기능을 사용할 수 있어야 함

---

## Month 18 — DPO / Preference Tuning 1차

### 목표
- 사내 모델이 더 "좋은 선택"을 하도록 정렬한다.

### 해야 할 일
- DPO 학습 1차 수행
- baseline SFT vs DPO 비교
- 위험 행동 감소 효과 측정
- unnecessary refactor 억제 효과 측정
- **Reviewer 모델 DPO**: Reviewer의 판단 품질 향상에 집중

### 기대 효과
- 설명이 더 짧고 명확해짐
- 수정 범위가 줄어듦
- 코드 스타일 일관성 증가
- 사용자 accept율 상승
- **Reviewer의 false positive/negative 감소**

### 산출물
- internal-dpo-v0
- eval report #DPO-1

### 완료 조건
- acceptance rate 또는 rollback rate에서 의미 있는 개선이 나와야 함

---

## Month 19 — 고난도 작업용 하이브리드 에이전트

### 목표
- 내부 모델이 못하는 부분만 외부 최고성능 모델에 위임하는 구조를 정교화한다.
- 멀티 에이전트의 escalation 구조를 활용한다.

### 해야 할 일
- escalation policy 설계
  - context size 초과 → 외부 모델에 위임
  - retry budget 초과 → 외부 모델에 위임
  - low confidence patch → Reviewer가 외부 모델에 재검증 요청
  - test regression 발생 → 더 강력한 모델로 재시도
- **부서 간 escalation**: 한 부서가 해결 못하면 크로스 부서 협업 태스크로 승격
- difficulty-aware routing
- external model cost ceiling 설정

### 산출물
- hybrid orchestration policy (에이전트 역할 × 모델 티어 매트릭스)
- escalation dashboard (Web Dashboard에 통합)

### 완료 조건
- 비용은 줄이되 품질 하락은 최소화되어야 함

---

## Month 20 — 자기 진화 루프 구축 + 프로젝트별 정책 강화

### 목표
- 에이전트가 **스스로 약점을 파악하고, 학습 데이터를 생성하고, 자기 개선**하는 루프를 만든다.
- "이 프로젝트에서 특히 잘하는 에이전트 팀"으로 간다.

### 자기 진화 루프 설계
```
1. 주간 벤치마크 자동 실행 → 실패 태스크 수집
2. learning-engine이 실패 패턴 자동 분석
3. 약점 도메인/역할 식별 (예: "Reviewer가 멀티파일 변경에서 false positive 높음")
4. 해당 약점에 대한 학습 데이터 자동 생성 (기존 성공 에피소드 기반)
5. 자체 모델 LoRA 재튜닝
6. canary 배포 → A/B 비교 → 개선 확인 시 전체 배포
```

### 해야 할 일
- 자기 진화 파이프라인 구현 (learning-engine 확장)
- 약점 분석 자동화 (실패 에피소드 → 패턴 추출)
- 학습 데이터 자동 생성기 (성공 에피소드에서 synthetic data 생성)
- 모델 재튜닝 자동화 (LoRA 학습 → 평가 → 배포)
- project memory store (learning-engine 확장)
- repo-specific instructions auto-injection
- **부서별 프로젝트 경험 축적**: 특정 프로젝트에서 백엔드 부서가 쌓은 경험이 다음 태스크에 반영

### 산출물
- 자기 진화 파이프라인 v1
- project memory system (learning-engine 통합)
- repo profile registry
- 주간 자기 개선 리포트 자동 생성

### 완료 조건
- **사람이 "이 모델 더 학습시켜"라고 지시하지 않아도**, 에이전트가 스스로 약점을 파악하고 개선해야 함
- 같은 문제라도 프로젝트별 다른 답을 낼 수 있어야 함

---

## Month 21 — 비개발 도메인 첫 확장 (재무/회계 또는 사업기획)

### 목표
- 개발 도메인에서 검증된 플랫폼을 **첫 번째 비개발 도메인**으로 확장한다.
- 플랫폼의 도메인 무관성을 실제로 증명한다.

### 첫 확장 도메인 후보 (1개 선택)

#### 후보 A: 재무/회계
| 부서 | 에이전트 역할 | 도구 |
|---|---|---|
| 결산 부서 | 데이터 수집가, 검증자, 보고서작성자 | 엑셀/CSV 처리, ERP 조회, 계정과목 매핑 |
| 세무 부서 | 세법 분석가, 신고서작성자, 검증자 | 세법 DB 검색, 신고서 양식 생성, 계산 검증 |
| 감사 부서 | 감사자, 이상탐지자, 보고서작성자 | 거래 패턴 분석, 규정 대조, 감사조서 생성 |

#### 후보 B: 사업기획
| 부서 | 에이전트 역할 | 도구 |
|---|---|---|
| 시장분석 부서 | 리서처, 데이터분석가, 보고서작성자 | 웹 검색, 통계 분석, 차트 생성 |
| 전략 부서 | 기획자, 모델러, 문서작성자 | 재무 모델링, 시나리오 분석, PPT 생성 |
| 영업지원 부서 | 제안서작성자, 가격분석가 | CRM 조회, 제안서 템플릿, 경쟁사 분석 |

### 해야 할 일
- 대상 도메인 선정 (ROI, 데이터 확보 용이성, 자동화 효과 기준)
- 도메인별 knowledge-base 구축 (규정, 프로세스, 템플릿)
- 도메인별 도구(Tool) 구현
  - 개발 도메인의 file_read/git_diff에 해당하는 도메인 전용 도구
  - 예: 엑셀 처리, DB 조회, 문서 생성, 웹 검색 등
- 도메인별 에이전트 페르소나 정의
- 도메인별 벤치마크 태스크셋 구축
- 도메인별 안전 정책/위험 범위 정의
- **기존 개발 도메인 성능에 영향 없음 확인**

### 산출물
- 비개발 도메인 부서 구성 (knowledge-base + 페르소나 + 도구)
- 도메인 벤치마크 v1
- 크로스 도메인 협업 시나리오 1개 이상 검증

### 완료 조건
- 비개발 도메인에서도 에이전트 조직이 **자율적으로 태스크를 수행**할 수 있어야 함
- "플랫폼이 개발에만 쓰이는 게 아니다"를 실제 결과로 증명

---

## Month 22 — 멀티 도메인 자체 모델 + 크로스 도메인 협업

### 목표
- 비개발 도메인에도 자체 파인튜닝 모델을 투입한다.
- 크로스 도메인 협업을 본격 활성화한다.

### 도메인별 자체 모델 확장

| 모델 | 도메인 | Base | 학습 데이터 |
|---|---|---|---|
| `ac-coder-14b` | 개발 | DeepSeek-Coder 14B | 코드 수정, 테스트 작성 |
| `ac-finance-14b` | 재무/회계 | Qwen 2.5 14B | 결산 보고서, 세무 분석, 감사 |
| `ac-business-7b` | 사업기획 | Llama 3 7B | 시장 분석, 전략 문서, 제안서 |
| `ac-legal-7b` | 법무 | Llama 3 7B | 계약 검토, 규정 분석 |

### 크로스 도메인 협업 시나리오

```
시나리오: "신규 결제 시스템 도입"

1. 사업기획 부서 → 시장 분석 + ROI 산출
2. 법무 부서 → PG사 계약 조건 검토 + 개인정보 규정 확인
3. 개발 부서 → 결제 모듈 구현 + API 연동
4. 재무 부서 → 수수료 구조 분석 + 회계 처리 방안
5. [사람] → 최종 Go/No-Go 결정
```

### 해야 할 일
- 비개발 도메인 SFT 데이터 수집 및 파인튜닝
- 크로스 도메인 EventBus 확장 (도메인 간 컨텍스트 전달 표준화)
- Web Dashboard에 멀티 도메인 뷰 추가 (도메인별 필터, 크로스 도메인 흐름 시각화)
- 도메인별 벤치마크 + 통합 벤치마크 (크로스 도메인 태스크)

### 산출물
- 비개발 도메인 자체 모델 v0
- 크로스 도메인 협업 프레임워크
- 멀티 도메인 Web Dashboard

### 완료 조건
- 2개 이상 도메인에서 자체 모델이 외부 모델 대비 비용 절감을 보여야 함
- 크로스 도메인 협업 시나리오가 사람 개입 최소로 동작해야 함

---

## Month 23 — 운영/보안/거버넌스 고도화

### 목표
- 제품과 모델을 장기 운영 가능한 형태로 정리한다.

### 해야 할 일
- retention policy 정비
- audit trail 강화 (에이전트 사이클 전체 추적 가능)
- RBAC/approval flow 정교화 (기존 전결 매트릭스 확장)
- 모델 카드/릴리즈 노트 작성
- incident response process 정비
- **에이전트 거버넌스**: 어떤 에이전트가 어떤 권한으로 어떤 작업을 했는지 전체 추적

### 산출물
- governance pack
- release playbook
- audit dashboard (Web Dashboard에 통합)

### 완료 조건
- 특정 모델/정책/에이전트 버전으로 인해 어떤 출력이 나왔는지 추적 가능해야 함

---

## Month 24 — 2년차 종료 평가와 3년차 진입 결정

### 목표
- "자율 에이전트 + 자체 모델"의 가치를 숫자로 판단한다.
- 3년차에 어디에 투자할지 결정한다.

### 평가해야 할 것

#### 자율성 달성도
- **자율 처리율**: 사람 개입 없이 완료된 태스크 비율 (목표: 70%+)
- **에스컬레이션 비율**: 사람에게 올라온 건수와 사유 분포
- **자율 실패율**: 사람 없이 실행했는데 잘못된 결과가 나온 비율

#### 자체 모델 성과
- 외부 모델 사용 비중 vs 자체 모델 사용 비중 (목표: 자체 60~80%)
- 외부 모델 비용 절감율 (목표: 70%+)
- 도메인별 자체 모델 vs Opus 벤치마크 비교
- 역할별 자체 모델 성능 (Planner/Coder/Reviewer 각각)

#### 제품/비즈니스 성과
- task success by model tier × agent role
- cost per accepted patch
- team adoption by org
- security incident count
- **자기 진화 효과**: 자동 재학습으로 인한 주간 성능 개선 추이

### 의사결정 옵션
1. 현재 혼합 구조 유지 + 자체 모델 비중 점진 확대
2. 특정 도메인은 **자체 모델 100%** 전환 (외부 모델 완전 제거)
3. 더 큰 base model(32B+)로 업그레이드하여 자체 모델 커버리지 확대
4. 자율성 Level 5 (완전 자율 + 사람 없이 배포까지) 진입 여부 결정
5. **추가 업무 도메인 확장** (마케팅, HR, 고객지원 등)
6. 외부 고객에게 플랫폼 제공 (SaaS화) 검토 — "AI 에이전트 회사 구축 플랫폼"

### 산출물
- 24개월 종합 보고서 (자율성, 자체 모델, 비용 절감 전체 분석)
- 3년차 투자 제안서
- 차세대 아키텍처 제안
- 자체 모델 포트폴리오 현황 및 로드맵

### 완료 조건
- "자율 에이전트가 왜 필요한가", "자체 모델이 왜 필요한가"가 꿈이 아니라 **비용 절감액, 생산성 향상, 도메인 정확도**로 설명되어야 함

---

# 5. 모델 전략 — 외부 모델에서 자체 모델(회사 자산)로

> **목표**: Opus/Codex를 처음부터 만드는 것이 아니라,
> 오픈소스 모델을 base로 **"우리 도메인에서 Opus보다 잘하는 모델"**을 만드는 것이다.

### 왜 자체 모델이 필요한가

| 문제 | 외부 모델만 쓸 때 | 자체 모델이 있을 때 |
|---|---|---|
| **비용** | 모든 토큰에 과금, 멀티 에이전트일수록 비용 폭증 | 자체 서빙으로 토큰 비용 대폭 절감 |
| **속도** | API 레이턴시 + rate limit | 내부 서빙으로 저지연 |
| **보안** | 코드가 외부로 나감 | 사내 인프라에서 처리 |
| **도메인 정확도** | 사내 프레임워크/규칙을 모름 | 사내 데이터로 학습하여 정확 |
| **종속성** | 가격 인상/서비스 중단 리스크 | 자체 통제 가능 |
| **자율 에이전트** | 사람 개입 줄일수록 비용 급증 | 자체 모델로 자율 실행 비용 통제 |

### 자체 모델 로드맵

```
Month 0─────────6─────────12─────────18─────────24
  │               │          │          │          │
  │  Opus/Codex   │  데이터   │  첫 SFT  │  DPO    │
  │  100% 사용    │  축적    │  실험    │  + 도메인│
  │               │          │  ↓       │  특화    │
  │               │          │  자체모델 │  ↓      │
  │               │          │  20% 투입│  60~80% │
  │               │          │          │  자체모델│
  ▼               ▼          ▼          ▼          ▼
  외부 100%       외부 100%  외부 80%   외부 30%   외부 20%
                  +데이터    자체 20%   자체 70%   자체 80%
```

## 5.1 초반 6개월: 외부 frontier model (Opus/Codex) 중심

### 역할
- 최고 품질 기준선 확보
- **자율 에이전트 협업 구조 자체의 가치 검증** (모델과 무관한 아키텍처 가치)
- **학습 데이터 생성기**: Opus/Codex가 생성한 trajectory/patch가 자체 모델의 학습 데이터가 됨

### 원칙
- Opus/Codex 비용을 "투자"로 본다 — 이 기간에 쌓는 데이터가 자체 모델의 원천.
- 모델에 모든 로직을 넣지 않는다.
- 툴 스키마와 컨텍스트는 플랫폼(mcp-server)이 담당한다.
- 모델은 교체 가능한 실행 엔진으로 취급한다.
- **에이전트 역할(Planner/Coder/Reviewer)은 모델과 독립적으로 정의한다.**

## 5.2 9~18개월: 오픈소스 모델 + 역할별/도메인별 SFT

### Base Model 후보
- **Code 특화**: DeepSeek-Coder, CodeLlama, StarCoder
- **범용**: Llama 3, Qwen 2.5, Mistral
- **크기**: 7B(빠른 실험) → 14B(주력) → 32B+(고난도)

### 역할별 전문 모델 전략
| 모델 | Base | 학습 데이터 | 용도 |
|---|---|---|---|
| `ac-planner-14b` | Qwen 2.5 14B | issue→plan, file selection 데이터 | 계획 수립, 파일 탐색 |
| `ac-coder-14b` | DeepSeek-Coder 14B | plan→patch, test→fix 데이터 | 코드 수정, 테스트 작성 |
| `ac-reviewer-7b` | Llama 3 7B | patch→verdict, regression 데이터 | 코드 리뷰, 품질 판단 |
| `ac-classifier-3b` | Qwen 2.5 3B | task→category, difficulty 데이터 | 태스크 분류, 라우팅 |

### 원칙
- 첫 단계는 full pretraining이 아니라 **LoRA/QLoRA SFT**
- 에이전트 역할별로 다른 base model + 다른 데이터로 학습
- 작은 성공 영역부터 투입 (Classifier → Reviewer → Planner → Coder 순)
- 외부 모델과 같은 benchmark로 비교하여 **투입 판단**

## 5.3 18~24개월: DPO + 도메인 특화 + 자기 진화

### 도메인 특화 모델 — 개발 + 비개발 도메인

#### 개발 도메인
| 모델 | 도메인 | 목표 |
|---|---|---|
| `ac-backend-14b` | Kotlin/Spring 백엔드 | 사내 백엔드 규약에서 Opus보다 높은 정확도 |
| `ac-frontend-14b` | React/TypeScript | 사내 컴포넌트 패턴에 특화 |
| `ac-infra-7b` | DevOps/IaC | 배포 스크립트, 인프라 코드 전문 |
| `ac-qa-7b` | 테스트 자동화 | 사내 테스트 패턴에 특화 |

#### 비개발 도메인 (Phase E에서 확장)
| 모델 | 도메인 | 목표 |
|---|---|---|
| `ac-finance-14b` | 재무/회계 | 결산, 세무 분석, 감사 보고서에서 범용 모델보다 정확 |
| `ac-business-7b` | 사업기획 | 시장 분석, 전략 문서, 제안서 작성에 특화 |
| `ac-legal-7b` | 법무 | 계약 검토, 컴플라이언스 분석에 특화 |
| `ac-hr-7b` | HR | 채용 스크리닝, 평가 보고서에 특화 |
| `ac-marketing-7b` | 마케팅 | 카피라이팅, 캠페인 분석에 특화 |

### 자기 진화 루프
```
에이전트 실행 → 성공/실패 기록 → learning-engine 분석
→ 약점 도메인 식별 → 해당 도메인 학습 데이터 자동 생성
→ 자체 모델 재튜닝 → 벤치마크 검증 → 배포
```

### 원칙
- DPO는 SFT 이후
- 모든 걸 한 모델에 몰지 않는다 — **역할별 + 도메인별 전문 모델 매트릭스**
- Opus/Codex는 "최종 방어선" — 자체 모델이 못하는 것만 처리
- **자율 에이전트가 자체 모델로 동작할 때 비로소 비용 통제가 가능해진다**

---

# 6. 데이터 전략

## 6.1 반드시 쌓아야 하는 데이터

### 사용자 상호작용 데이터
- 사용자 요청 (CLI/IDE 입력)
- 문제 설명
- repo/commit 정보
- accept/reject + reject reason
- 수정 후 최종 정답 diff
- reviewer comment

### 에이전트 사이클 데이터
- **Planner**: 검색 쿼리, 선택한 파일, 수정 계획
- **Coder**: 편집 diff, 실행한 테스트/빌드 명령, stdout/stderr, retry cause
- **Reviewer**: 판단 결과 (approve/reject), 거절 사유, 수정 힌트
- **Handoff**: 에이전트 간 전달된 컨텍스트

## 6.2 데이터셋 종류

### SFT Dataset (에이전트 역할별)
- Planner SFT: issue → search plan → file selection
- Coder SFT: plan + context → edit proposal
- Reviewer SFT: patch + tests → review verdict

### Preference Dataset
- chosen response (Reviewer approved + user accepted)
- rejected response (Reviewer rejected 또는 user rejected)
- reason label

### Trajectory Dataset
- 전체 에이전트 사이클 trace
- step-by-step tool usage per agent
- retries and recovery patterns
- cross-agent handoff context

### Benchmark Dataset
- fixed evaluation tasks
- hidden holdout set
- 단일 에이전트 vs 멀티 에이전트 비교셋

## 6.3 데이터 품질 원칙
- leakage 방지
- redaction 필수
- accepted patch 우선
- partial accept 별도 라벨
- 팀/언어/난이도/에이전트역할 메타데이터 유지

---

# 7. 평가 체계

## 7.1 제품 지표
- weekly active developers
- tasks per user
- session completion rate
- satisfaction score

## 7.2 품질 지표
- task success rate
- patch acceptance rate
- rollback rate
- regression-free rate
- median retries

## 7.3 멀티 에이전트 지표
- **Planner precision**: Planner가 선택한 파일 중 실제로 수정이 필요한 비율
- **Reviewer accuracy**: Reviewer 판단과 사용자 판단의 일치율
- **agent cycle efficiency**: 에이전트 간 재시도 횟수, 사이클 완료 시간
- **cross-department success**: 크로스 부서 태스크의 성공률
- **single vs multi improvement**: 동일 태스크에서 멀티 에이전트가 단일 대비 나은 정도

## 7.4 비용 지표
- cost per solved task
- cost per accepted patch
- average tokens per task
- external vs internal model spend ratio
- **per-agent-role cost**: 에이전트 역할별 모델 비용

## 7.5 학습 지표
- SFT eval win rate
- preference win rate
- domain benchmark score
- retrieval relevance score
- **per-role model improvement**: 역할별 사내 모델의 성능 개선 추이

## 7.6 안전 지표
- dangerous command blocked
- protected path edit blocked
- secret leakage incidents
- sandbox failure rate

---

# 8. 아키텍처 원칙

## 8.1 멀티 에이전트가 엔진이다
필수 분리 레이어:
- **agent orchestrator** — 에이전트 사이클 관리 (PLAN→WORK→REVIEW)
- **department manager** — 부서별 에이전트 배정, 크로스 부서 협업
- **context builder** — RAG 기반 코드/문서 검색
- **policy engine** — 안전 정책, 권한 관리
- **tool executor** — 샌드박스 내 도구 실행
- **model adapter** — 외부/내부 모델 투명 전환
- **eval harness** — 벤치마크 실행, 성능 추적
- **coding task adapter** — CLI/IDE 입력 → 멀티 에이전트 태스크 변환

## 8.2 절대 외부 모델 종속으로 만들지 않는다
- OpenAI-compatible 추상화 권장
- request/response schema 고정
- structured output 지원
- tool-calling 스키마 통일
- **에이전트 역할 정의는 모델과 독립적**

## 8.3 샌드박스는 별도 계층이다
- repo checkout
- ephemeral workspace
- allowlist command
- network off by default
- secrets redaction

## 8.4 평가 하네스는 제품과 같은 수준으로 중요하다
- nightly benchmark
- per-version leaderboard
- failure diffing
- regression alerting
- **에이전트 구성별 A/B 테스트 지원**

## 8.5 Web Dashboard가 주력, CLI/IDE는 보조
- **Web Dashboard = 관제 센터**: 멀티 프로젝트 × 멀티 부서의 자율 실행 상태, 승인 게이트, 협업 흐름, 비용/성능을 한눈에 파악하는 주력 인터페이스.
- **CLI/IDE = 개발자 개인용**: 로컬에서 단일 태스크를 빠르게 요청하는 보조 인터페이스. 에이전트 내부는 숨기고 결과만 표시.
- **API = 외부 연동**: 이슈 트래커, CI/CD 등 외부 시스템과 에이전트 조직을 연결.
- Web Dashboard에서는 에이전트 조직 구조, 사이클 세부 사항, 자율성 레벨 설정까지 모두 가능하다.
- CLI/IDE에서 시작한 태스크도 Web Dashboard에서 모니터링 가능하다.

---

# 9. 예산/인프라 전략

## 9.1 초반 (0~6개월)
- 외부 API 비용이 커 보여도, 제품/데이터/평가가 먼저다.
- GPU 투자는 너무 일찍 크게 하지 않는다.
- 현재 mcp-server 인프라를 최대한 활용한다.

## 9.2 중반 (6~18개월)
- 첫 사내 SFT에 필요한 최소 GPU/클라우드 자원을 확보한다.
- 학습은 배치성, 서빙은 별도 클러스터로 분리한다.
- 에이전트 역할별로 모델 크기를 다르게 하여 비용을 최적화한다.

## 9.3 후반 (18~24개월)
- 내부 서빙은 vLLM 기반으로 표준화한다.
- 캐시, 배치, 라우팅을 통해 비용을 내린다.
- 가장 비싼 외부 모델은 고난도 문제에만 사용한다.
- **부서별 모델 예산 관리**: ROI가 높은 부서에 자원을 집중한다.

---

# 10. 실패 패턴과 대응책

## 실패 패턴 1. 너무 일찍 자체 모델에 집착
### 결과
- 제품도 없고 데이터도 없음
### 대응
- 첫 6개월은 제품/평가/로그 우선

## 실패 패턴 2. 모델만 바꾸면 해결될 거라고 생각
### 결과
- 검색, 툴, 컨텍스트, 에이전트 구성 문제를 모델 탓으로 오판
### 대응
- 실패 taxonomy를 유지, 에이전트 사이클 어디서 실패했는지 추적

## 실패 패턴 3. 수용/거절 이유를 저장하지 않음
### 결과
- preference tuning 불가능
### 대응
- reject reason 수집을 제품 기능으로 포함

## 실패 패턴 4. benchmark가 없음
### 결과
- 좋아졌는지 감으로 판단
### 대응
- Month 2부터 사내 benchmark 구축

## 실패 패턴 5. 안전 정책을 모델에게 맡김
### 결과
- 위험 명령/민감 파일 편집 이슈
### 대응
- deterministic policy engine으로 강제

## 실패 패턴 6. 멀티 에이전트 오버헤드를 무시
### 결과
- 단일 에이전트보다 느리고 비싸기만 한 시스템
### 대응
- 멀티 에이전트 효과를 지속적으로 측정하고, 오버헤드 대비 품질 개선이 입증되지 않는 태스크군은 단일 에이전트로 폴백

## 실패 패턴 7. CLI를 주력으로 만들려 함
### 결과
- 멀티 프로젝트 × 멀티 부서 관리가 CLI로는 불가능, 결국 Web Dashboard도 만들어야 함
### 대응
- **Web Dashboard가 주력**, CLI/IDE는 개발자 개인용 보조로 명확히 구분
- 이미 있는 Web Dashboard 인프라를 확장하는 것이 가장 효율적

## 실패 패턴 8. 자율성을 너무 빨리 높임
### 결과
- 사람 개입 없이 실행한 에이전트가 잘못된 코드를 배포
### 대응
- 자율성은 반드시 단계적으로 올린다 (Level 0→1→2→3→4)
- 각 레벨에서 충분한 안전 검증 후에만 다음 레벨로 진입

## 실패 패턴 9. 자체 모델 학습에 데이터 없이 뛰어듦
### 결과
- 학습 데이터 부족으로 외부 모델보다 확연히 나쁜 자체 모델
### 대응
- Phase A~C(9개월)에서 충분한 trajectory/preference 데이터를 먼저 축적
- Opus/Codex 비용을 "학습 데이터 수집 투자"로 인식

## 실패 패턴 10. 자기 진화 루프 없이 수동으로 모델 관리
### 결과
- 모델이 점점 현실과 괴리, 수동 재학습 비용 증가
### 대응
- Month 20부터 자기 진화 루프 구축, 주간 자동 재평가 + 약점 기반 자동 학습

---

# 11. 24개월 후 현실적인 도착점

24개월 후에도 모든 면에서 Opus/GPT-4를 완전히 이기기는 어렵다. 그것이 목표도 아니다.
**"우리 도메인에서 Opus보다 잘하고, 사람 없이도 돌아가고, 비용은 1/5인 시스템"**이 목표다.

### 자율성
- 에이전트 조직이 **프로젝트 단위로 제품을 자율 개발**한다.
- 사람은 **방향 설정 + 아키텍처 결정 + 위험 작업 최종 승인**만 수행한다.
- 일상적인 bugfix, test 추가, 리팩터링, PR 생성은 **사람 개입 없이** 처리된다.
- 에이전트가 스스로 실패를 분석하고 개선 방안을 제안한다.

### 자체 모델 (회사 자산)
- **역할별 전문 모델 4종 이상** (Planner, Coder, Reviewer, Classifier) 운영 중.
- **도메인별 특화 모델 2~3종** (백엔드, 프론트엔드, QA 등) 운영 중.
- 사내 쉬운/반복 작업의 **60~80%를 자체 모델**이 처리한다.
- 고난도 멀티파일 수정/장시간 추론만 Opus/Codex가 처리한다.
- 월간 외부 모델 비용이 초반 대비 **70% 이상 절감**.
- **도메인 전문 부서**(사내 SDK, MSA 규약 등)에서는 Opus보다 높은 정확도를 보인다.

### 시스템 성숙도
- 코딩 어시스턴트가 **CLI + IDE + Web + API**에서 동작한다.
- 사내에는 benchmark, trajectory dataset, preference dataset, serving stack, governance가 모두 갖춰져 있다.
- Learning 엔진이 에피소드 기반으로 **자동으로 약점을 파악하고 학습 데이터를 생성**한다.
- 제품은 모델 교체와 무관하게 지속적으로 개선된다.

### 멀티 도메인 운영
- 최소 **2개 이상 도메인**(개발 + 1개 비개발)에서 에이전트 조직이 자율 운영 중.
- 크로스 도메인 협업 시나리오가 사람 개입 최소로 동작.
- 도메인 추가 시 **플랫폼 코드 변경 없이**, 페르소나 + 도구 + 지식만 추가하면 동작.

### 숫자로 증명해야 하는 것
| 지표 | 목표 |
|---|---|
| 자율 처리율 (사람 개입 없이 완료) | 70%+ |
| 자체 모델 처리 비율 | 60~80% |
| 외부 모델 비용 절감율 | 70%+ |
| 도메인 벤치마크 (자체 vs Opus) | 각 도메인에서 동등 이상 |
| 지원 도메인 수 | 2개 이상 (개발 + 비개발) |
| 크로스 도메인 협업 성공률 | 60%+ |
| 에이전트 자기 개선 주기 | 주 1회 자동 재평가 |

이 상태가 되면 **"도메인을 가리지 않는 자율 에이전트 플랫폼 + 도메인별 자체 모델 자산"의 가치가 비용과 품질 양쪽에서 숫자로 증명**되는 단계다.

---

# 12. 최종 요약

이 로드맵의 핵심은 네 가지다.

1. **사람 개입 최소화** — 에이전트들이 자율적으로 협업하여 업무를 수행하고, 사람은 결정적 순간에만 개입한다.
2. **자체 모델 = 회사 자산** — Opus/Codex로 시작하되, 데이터를 쌓아 도메인 특화 자체 모델을 만들어 비용을 절감하고 종속을 탈피한다.
3. **멀티 에이전트 협업** — 단일 모델이 아니라 전문 에이전트 조직이 분업하여, 단일 에이전트보다 높은 품질을 낸다.
4. **멀티 도메인 확장** — 개발에서 시작하되, 재무/회계, 사업기획, 법무 등 어떤 업무 도메인이든 부서를 구성하면 동작하는 **범용 플랫폼**이다.

처음 1년은 **개발 도메인에서 외부 모델(Opus/Codex)로 자율 에이전트 플랫폼을 검증하고, 데이터 플라이휠을 돌린다.**
두 번째 1년은 **자체 모델을 회사 자산으로 구축하고, 비개발 도메인으로 확장하고, 사람 개입을 최소화한다.**

즉 순서는 다음과 같다.

1. **Web Dashboard를 자율 에이전트 관제 센터로 확장** (주력 인터페이스)
2. **개발 도메인에서 Opus/Codex로 자율 에이전트 협업 검증** + 데이터 축적
3. **자율성 단계적 확대** — 매 단계 승인 → 결과만 승인 → 위험만 승인 → 방향만 설정
4. **오픈소스 모델에 역할별/도메인별 SFT** — ac-planner, ac-coder, ac-reviewer, ac-classifier
5. **accept/reject 기반 preference tuning(DPO)** — 자체 모델의 판단 품질 향상
6. **vLLM 기반 자체 서빙** — 외부 API 의존 탈피
7. **비개발 도메인 확장** — 재무/회계, 사업기획, 법무 등 새 도메인 투입
8. **도메인별 자체 모델** — "각 도메인에서 Opus보다 잘하는 모델" 포트폴리오
9. **자기 진화 루프** — 에이전트가 스스로 약점을 파악하고 학습 데이터를 생성하여 자기 개선
10. **크로스 도메인 협업** — 개발 + 재무 + 법무가 하나의 프로젝트에서 자율 협업

이 순서가 **가장 현실적이고, 비용 효율적이고, 장기적으로 "도메인을 가리지 않는 자율 에이전트 회사 + 도메인별 자체 모델 자산"까지 이어질 수 있는 경로**다.
