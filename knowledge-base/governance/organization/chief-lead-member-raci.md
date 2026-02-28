---
domain: governance
audience: [chief, lead]
keywords: [chief,lead,member,raci]
last-updated: 2026-03-01
---
# Chief / Lead / Member 역할-책임 매트릭스

## 1) 목적

- 역할 경계 모호성으로 인한 책임 전가/중복 작업을 방지한다.
- `CEO(사용자)`, `chief`, `lead`, `member`의 의사결정권과 실행 책임을 분리한다.
- 다중 chief 운영 시 소유 경로와 충돌 조정 경로를 고정한다.

## 2) 다중 Chief 토폴로지

| chief 역할 | 소유 경로 | 책임 도메인 |
|---|---|---|
| `chief-tech` | `knowledge-base/governance/chiefs/tech/` | 기술 아키텍처/품질 게이트 |
| `chief-product` | `knowledge-base/governance/chiefs/product/` | 요구사항/로드맵/릴리즈 기준 |
| `chief-design` | `knowledge-base/governance/chiefs/design/` | UX/접근성/디자인 시스템 |
| `chief-platform` | `knowledge-base/governance/chiefs/platform/` | 인프라/보안/운영 |
| `chief-business` | `knowledge-base/governance/chiefs/business/` | 사업 전략/수익모델/KPI |
| `chief-growth` (선택) | `knowledge-base/governance/chiefs/growth/` | 성장 실험/퍼널 |
| `chief-integration` | `knowledge-base/governance/chiefs/shared/` | cross-chief 충돌 조정/통합 승인 |

충돌 조정 기본 규칙:

- 타 chief 소유 경로를 직접 수정하지 않는다.
- 교차 변경은 `knowledge-base/governance/chiefs/shared/decision-<YYYY-MM-DD>-<slug>.md`에 먼저 제안한다.
- 다수 chief 충돌 건은 `chief-integration`이 선택지/영향/권고안을 작성한다.
- P1 또는 합의 실패 시 사용자 승인으로 최종 확정한다.

## 3) 역할 정의

### CEO (사용자)

- 미션: 회사 목표와 우선순위를 지시하고 최종 승인한다.
- 핵심 책임:
  - Dashboard에서 `directive` 제출
  - Chief 보고를 기반으로 방향/우선순위 결정
  - `COMPOUND -> CYCLE_END` 최종 승인
- 권한:
  - 지시 등록/보류/취소
  - 최종 승인/중단 결정
- 금지:
  - `lead/member` 직접 지시
  - 승인 경로를 건너뛰는 임의 실행 요청

### Chief

- 미션: 조직 기준(정책/품질/우선순위) 수립 및 최종 승인
- 핵심 책임:
  - 전략/정책/품질 게이트 정의
  - 고위험 변경(P1) 승인 또는 중단 결정
  - 크로스팀 충돌 조정 및 최종 의사결정
- 권한:
  - 범위 확정 및 변경 승인권
  - 배포/릴리즈 최종 승인권
- 금지:
  - 승인 없이 팀이 우회 실행하도록 지시
  - 근거 없는 우선순위 급변경

### Lead

- 미션: (활성화 시) Chief 기준을 실행 가능한 계획으로 변환하고 팀 산출물을 품질 기준에 맞춘다.
- 핵심 책임:
  - `work-id` 단위 계획 수립(범위/DoD/검증 명령)
  - 작업 배분 및 진행 상태 관리
  - 리뷰 수행 및 이슈 우선순위 분류(P1/P2/P3)
- 권한:
  - 비핵심 구현 디테일 의사결정권
  - Member 작업 승인/반려 권한
- 금지:
  - Chief 승인 대상 항목(보안/데이터/정책)을 단독 확정
  - 증빙 없는 완료 선언

### Member

- 미션: 계획된 작업을 구현/검증하고 재현 가능한 증빙을 남긴다(자동 스케일 대상).
- 핵심 책임:
  - 코드/문서 구현
  - 테스트/린트/타입체크/수동 시나리오 실행
  - Work Log에 실행 결과와 리스크 기록
- 권한:
  - 구현 상세 개선 제안
  - 결함 재현 및 수정안 제시
- 금지:
  - 승인 없는 범위 확장
  - 실패 로그 누락 또는 결과 축소 보고

## 4) RACI 매트릭스

`R`: Responsible(실행), `A`: Accountable(최종 책임), `C`: Consulted(협의), `I`: Informed(공유)

| 업무 | CEO(사용자) | 도메인 Chief | Chief-Integration | Lead | Member |
|---|---|---|---|---|---|
| 전략 지시(`directive`) 등록 | A/R | C | I | I | I |
| `lead` 활성화/비활성 결정 | I | A | C | R(제안) | I |
| `member` 증원/축소 결정 | I | A(고위험/거버넌스), C(저위험) | I | R | I |
| 조직 정책/품질 게이트 수립 | C | A | C | C | I |
| work-id 범위/비범위 정의 | I | A | C | R | C |
| PLAN 승인 | I | A | I | R | C |
| 구현/테스트 실행 | I | I | I | A | R |
| 리뷰 이슈 판정(P1/P2/P3) | I | C | I | A/R | R |
| cross-chief 충돌 조정 | I | C | A/R | C | I |
| 배포/릴리즈 승인 | C | A | C | R | I |
| 사이클 종료 승인 | A | C | A | R | I |
| 사후 분석 및 재발 방지 문서화 | I | C | C | A/R | R |

## 5) 승인 게이트 책임

| 게이트 | 승인권자 | 실행 담당 | 설명 |
|---|---|---|---|
| 지시 라우팅(`DIRECTIVE -> ROUTED`) | 도메인 Chief | Orchestrator | CEO 지시를 담당 chief로 배정 |
| 지시 분해(`ROUTED -> BRIEFING`) | 도메인 Chief | Lead | scope/non-scope/DoD 확정 |
| `lead` 활성화/비활성 | 도메인 Chief | Lead | 조건 충족 시만 변경 |
| `member` 증원/축소 | 도메인 Chief 또는 Lead(저위험 위임) | Lead + Capacity Controller | drain 후 축소 |
| 범위 변경 | 도메인 Chief | Lead | Plan Drift 방지 |
| 보안/데이터/치명 회귀 위험 | 도메인 Chief | Lead + Member | 즉시 중단 후 재승인 |
| 일반 구현 변경 | Lead | Member | 승인된 PLAN 범위 내 |
| 리뷰 통과 판정 | Lead | Member | 이슈 분류 및 조치 |
| cross-chief 충돌 판정 | Chief-Integration | 도메인 Chief + Lead | 공유 의사결정 로그 필수 |
| 최종 배포 승인 | 도메인 Chief | Lead | 운영 리스크 포함 판단 |
| 사이클 종료 승인 | Chief-Integration + CEO(사용자) | Lead | 승인 누락 시 종료 금지 |

## 6) 에스컬레이션 규칙

| 등급 | 조건 | Member 조치 | Lead 조치 | Chief 조치 |
|---|---|---|---|---|
| P1 | 데이터 손실/보안/크래시/치명 회귀 | 즉시 중단, 증빙 수집 | 작업 중단 선언, 재계획 | 도메인 Chief 판정, 필요 시 Chief-Integration + 사용자 승인 |
| P2 | 이번 사이클 수정 권장 | 이슈/재현 경로 기록 | 수정 일정 반영 | 도메인 Chief 우선순위 조정 |
| P3 | 후속 개선 가능 | 개선안 기록 | 백로그 편입 | 분기별 정리 |

## 7) 역할 간 핸드오프 계약

핸드오프 시 아래 6개를 반드시 전달한다.

1. `work-id`와 범위/비범위
2. 완료 기준(DoD)
3. 실행한 검증 명령과 결과
4. 남은 리스크(P1/P2/P3)
5. 관련 파일 경로
6. 다음 승인 필요 항목

## 8) KPI(역할별 최소 운영 지표)

- CEO:
  - 지시->Chief 라우팅 지연 시간
  - 최종 승인 대기 시간
- Chief:
  - P1 재오픈율
  - 승인 지연 시간
- Chief-Integration:
  - cross-chief 충돌 해결 리드타임
  - 의사결정 로그 누락 건수
- Lead:
  - PLAN 대비 일정 준수율
  - 리뷰 누락 건수
  - 팀 용량 활용률
- Member:
  - 검증 명령 재현율
  - Work Log 증빙 완결성
  - 스케일 이벤트 후 생산성 회복 시간
