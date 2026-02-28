---
domain: technical
audience: [chief, lead, member]
keywords: [productization,readiness]
last-updated: 2026-03-01
---
# Productization Readiness

## 목적

- 질문 "이제 실제 돈을 받고 팔 정도의 제품성을 높이려면 무엇을 해야할까"를 WORK 단계에서 바로 실행 가능한 기준으로 변환한다.
- 기능 중심 개발이 아니라 `가치 증명`, `신뢰성`, `구매/운영 가능성` 3축을 동시에 맞추는 운영 루프를 정의한다.
- `chief -> lead -> member` 보고 체계와 `governed` 승인 규칙을 유지한 채 유료 파일럿 성공 확률을 높인다.

## Sellable Product 정의

유료 판매 가능한 상태는 아래 5개 축을 모두 충족할 때로 정의한다.

1. 가치 증명 가능성
   - ICP(구매 의사결정권자 포함)와 핵심 문제를 1페이지로 설명할 수 있다.
   - 도입 전/후 KPI(시간, 오류, 비용) 비교 템플릿이 있다.
   - "왜 지금 돈을 내야 하는가"를 숫자로 제시할 수 있다.
2. 서비스 신뢰성 하한선
   - 핵심 플로우 실패율 목표가 정의되어 있다(권장: `<1%`).
   - 장애 대응 Runbook(탐지, 전파, 우회, 복구, 회고)이 있다.
   - 데이터 보호(접근 제어/보관/삭제) 최소 정책이 문서화되어 있다.
3. 구매/결제/온보딩 운영성
   - `demo -> trial -> paid` 전환 단계가 정의되어 있다.
   - 가격 패키지(포함 기능/제한/초과 정책)가 문서화되어 있다.
   - 신규 고객이 핵심 가치를 15분 이내 체험할 수 있다.
4. 고객지원 가능성
   - 문의 채널, 응답 SLA, 에스컬레이션 규칙이 정의되어 있다.
   - FAQ/트러블슈팅/운영자 핸드북이 존재한다.
5. 거버넌스/증빙 가능성
   - `chief -> lead -> member` 보고 체계를 유지한다.
   - 실행 결과마다 검증 명령, 산출물 경로, 잔여 리스크를 기록한다.

## 유료화 준비도 4단계

| 단계 | 상태 | 통과 기준 | 실패 신호 |
|---|---|---|---|
| G0 | Demo | 기능 시연 가능 | 고객 문제/ROI 문장 부재 |
| G1 | Paid Pilot Ready | 유료 파일럿 제안서 + 운영 가드레일 보유 | 가격/계약/지원 흐름 불명확 |
| G2 | Repeatable Sale | 2건 이상 유사 조건 재현 판매 | 온보딩/품질 편차 큼 |
| G3 | Scale Ready | 확장 가능한 지원/모니터링/거버넌스 | 인력 의존 수동 운영 |

목표: 현재 사이클은 최소 `G1 (Paid Pilot Ready)`를 달성한다.

## 8주 실행 프레임

| 기간 | 목표 | 핵심 산출물 | Go/No-Go 기준 |
|---|---|---|---|
| 1-2주 | 가치 명세 확정 | ICP 카드, ROI 템플릿, 제안 메시지 3종 | 구매 명분 3개 이상 수치화 |
| 3-4주 | 신뢰성 하한선 구축 | 품질 게이트, 장애 Runbook, 데이터 보호 체크리스트 | P1 리스크 대응안과 담당자 지정 |
| 5-6주 | 구매/온보딩 경로 확정 | 가격표, 결제 흐름, 온보딩 플레이북, 지원 SLA | trial->paid 퍼널/책임자 정의 |
| 7-8주 | 파일럿 판매 검증 | 파일럿 제안서, 운영 계약 범위, 성과 리포트 양식 | 유료 파일럿 제안 가능 상태 |

## Chief -> Lead -> Member 실행 계약

| 역할 | 입력(Input) | 출력(Output) | 책임 DoD |
|---|---|---|---|
| Chief | CEO directive, 리스크 허용치, 전결 정책 | chief brief, 범위/비범위, 승인 로그 | `PLAN -> WORK`, `REVIEW -> COMPOUND` 승인 품질 보증 |
| Lead | chief brief, lane 목표, 팀 가용성 | lane 분배표, 통합 리뷰, Dashboard 반영 payload | Member 산출물 통합, DoD 판정(PASS/FAIL) |
| Member-Product | ICP/시장/인터뷰 결과 | 가치 명세, ROI 근거, 제안서 문안 | 구매 명분의 수치 근거 제시 |
| Member-Engineering | 아키텍처/운영 로그/품질 데이터 | 품질 게이트, 장애 대응, 보안 체크리스트 | 신뢰성 하한선 충족 근거 제시 |
| Member-Operations | 지원/온보딩/결제 프로세스 | 온보딩 플레이북, SLA, 지원 운영안 | 구매 이후 운영 가능성 제시 |

## 필수 산출물 패키지 (G1 최소 세트)

1. `value-proof-pack.md`: ICP, 문제 정의, ROI 계산 근거
2. `reliability-baseline.md`: 품질 게이트, 장애 대응, 데이터 보호 기준
3. `commercial-offer.md`: 가격 패키지, 계약 범위, 과금/청구 흐름
4. `onboarding-support-kit.md`: 도입 체크리스트, 15분 활성화 가이드, 지원 SLA
5. `dashboard-reflection.json`: 완료 상태/리스크/다음 게이트 보고 payload

## 리뷰 체크리스트 (WORK -> REVIEW)

1. 가치 주장마다 수치 근거(로그/인터뷰/퍼널 데이터)가 연결되는가
2. 고장/보안/운영 리스크 대응이 문서+담당자로 명확한가
3. 구매 이후 30일 운영 계획이 팀 역량 범위 내에서 실행 가능한가
4. `member -> lead -> chief` 보고 체계와 승인 로그가 유지되는가
5. Dashboard 반영 payload가 최신 DoD 상태를 포함하는가

## KPI 기준선 (유료 파일럿 직전)

- Activation Time: 첫 핵심 가치 도달 `<= 15분`
- Core Flow Failure Rate: `< 1%`
- Incident MTTR: `<= 60분`
- Trial -> Paid Conversion: 첫 파일럿 코호트 `>= 20%`
- First Response SLA 준수율: `>= 95%`
- Executive Visibility: Dashboard 상태 동기화 지연 `<= 5분`

## CEO Dashboard 반영 규격 (권장)

```json
{
  "workId": "<work-id>",
  "stage": "WORK",
  "status": "completed",
  "dodStatus": {
    "chiefBriefConfirmed": "pass",
    "leadMemberReviewed": "pass",
    "dashboardReflected": "pass"
  },
  "productizationScore": {
    "valueProof": 0,
    "reliability": 0,
    "commercialOps": 0
  },
  "topRisks": []
}
```

## 실행 운영 규칙

- 모든 WORK 산출물은 검증 명령과 결과를 포함한다.
- 범위 변경, P1 리스크, 단계 전환은 Chief 승인 없이는 진행하지 않는다.
- Lead는 Member 산출물을 통합 리뷰하고 DoD `PASS/FAIL`을 명시한다.
- DoD를 충족하면 CEO Dashboard 상태를 즉시 `completed` 또는 `blocked`로 갱신한다.

## 관련 문서

- `knowledge-base/technical/roadmap.md`
- `knowledge-base/governance/approval-rules/operating-modes.md`
- `knowledge-base/operations/ceo-command-orchestration.md`
- `knowledge-base/governance/organization/chief-lead-member-raci.md`
