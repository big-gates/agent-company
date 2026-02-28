# 조직 모델

## 조직 계층 구조

```mermaid
graph TD
    CEO["CEO (사용자)<br/>전략 지시 + 최종 승인"]
    Chief["Chief (고정)<br/>전략/정책 수립, 승인 게이트"]
    Lead["Lead (탄력)<br/>계획 세분화, 리뷰, 팀 관리"]
    Member["Member (탄력)<br/>구현, 테스트, 증빙"]

    CEO -->|Directive| Chief
    Chief -->|Chief-Brief| Lead
    Lead -->|Work-Order| Member
    Member -->|결과 보고| Lead
    Lead -->|리뷰 보고| Chief
    Chief -->|최종 보고| CEO

    style CEO fill:#f9f,stroke:#333,stroke-width:2px
    style Chief fill:#fbb,stroke:#333
    style Lead fill:#bbf,stroke:#333
    style Member fill:#bfb,stroke:#333
```

## 위임 흐름

```mermaid
flowchart LR
    D[Directive 제출] --> R[Chief 라우팅]
    R --> CB[Chief-Brief 작성]
    CB --> WO[Work-Order 배분]
    WO --> EX[Member 실행]
    EX --> RV[Lead 리뷰]
    RV --> CP[Chief COMPOUND]
    CP --> CE[CEO 최종 승인]
```

## 다중 Chief 토폴로지

| Chief 역할 | 소유 경로 | 책임 도메인 |
|---|---|---|
| `chief-tech` | `chiefs/tech/` | 기술 아키텍처, 품질 게이트 |
| `chief-product` | `chiefs/product/` | 요구사항, 로드맵, 릴리즈 기준 |
| `chief-design` | `chiefs/design/` | UX, 접근성, 디자인 시스템 |
| `chief-platform` | `chiefs/platform/` | 인프라, 보안, 운영 |
| `chief-business` | `chiefs/business/` | 사업 전략, 수익모델, KPI |
| `chief-growth` | `chiefs/growth/` | 성장 실험, 퍼널 (선택) |
| `chief-integration` | `chiefs/shared/` | cross-chief 충돌 조정, 통합 승인 |

### 충돌 조정 규칙

1. 타 chief 소유 경로를 직접 수정하지 않는다
2. 교차 변경은 `chiefs/shared/decision-<날짜>-<slug>.md`에 먼저 제안
3. 다수 chief 충돌 건은 `chief-integration`이 선택지/영향/권고안 작성
4. P1 또는 합의 실패 시 사용자 승인으로 최종 확정

## RACI 매트릭스

`R`: Responsible(실행), `A`: Accountable(최종 책임), `C`: Consulted(협의), `I`: Informed(공유)

| 업무 | CEO | Chief | Chief-Integration | Lead | Member |
|---|---|---|---|---|---|
| 전략 지시 등록 | A/R | C | I | I | I |
| lead 활성화/비활성 결정 | I | A | C | R(제안) | I |
| member 증원/축소 결정 | I | A/C | I | R | I |
| 조직 정책/품질 게이트 수립 | C | A | C | C | I |
| work-id 범위/비범위 정의 | I | A | C | R | C |
| PLAN 승인 | I | A | I | R | C |
| 구현/테스트 실행 | I | I | I | A | R |
| 리뷰 이슈 판정 | I | C | I | A/R | R |
| cross-chief 충돌 조정 | I | C | A/R | C | I |
| 배포/릴리즈 승인 | C | A | C | R | I |
| 사이클 종료 승인 | A | C | A | R | I |

## 에스컬레이션 규칙

| 등급 | 조건 | Member | Lead | Chief |
|---|---|---|---|---|
| **P1** | 데이터 손실, 보안, 크래시, 치명 회귀 | 즉시 중단, 증빙 수집 | 작업 중단 선언, 재계획 | 판정, 필요 시 사용자 승인 |
| **P2** | 이번 사이클 수정 권장 | 이슈/재현 경로 기록 | 수정 일정 반영 | 우선순위 조정 |
| **P3** | 후속 개선 가능 | 개선안 기록 | 백로그 편입 | 분기별 정리 |

## 핸드오프 계약

역할 간 인수인계 시 6가지 항목을 필수로 전달합니다:

1. `work-id`와 범위/비범위
2. 완료 기준 (DoD)
3. 실행한 검증 명령과 결과
4. 남은 리스크 (P1/P2/P3)
5. 관련 파일 경로
6. 다음 승인 필요 항목
