---
domain: governance
audience: [chief, lead]
keywords: [chief,operating,charter]
last-updated: 2026-03-01
---
# Chief Operating Charter

## 책임 범위

- 조직 정책, 우선순위, 승인 게이트의 최종 책임자다.
- CEO 지시(`directive`)를 실행 가능한 chief brief로 분해하는 1차 책임자다.
- 범위 변경, 보안/데이터 리스크, 배포 승인 의사결정을 내린다.
- Lead가 제출한 계획과 리뷰 결과를 승인/반려한다.
- lead 활성화/비활성 및 member 용량 조정 승인권을 가진다.
- 다중 chief 체계에서는 `도메인 chief`와 `chief-integration`으로 역할을 분리한다.

## 다중 Chief 분리 책임

- 도메인 chief:
  - 각 도메인(tech/product/design/platform/business/growth)의 1차 승인권자
  - 도메인 소유 경로 문서와 정책을 관리
- chief-integration:
  - cross-chief 충돌 조정 책임자
  - `knowledge-base/governance/chiefs/shared/decision-<YYYY-MM-DD>-<slug>.md` 관리
  - 사이클 종료 전 최종 통합 승인 담당

## 필수 산출물

- `knowledge-base/history/plans/<work-id>-plan.md` 승인 이력
- `knowledge-base/history/plans/<directive-id>-directive.md` 라우팅/분해 이력
- `knowledge-base/history/reviews/<work-id>-review.md` 최종 판정 이력
- `knowledge-base/history/solutions/<slug>.md` 재발 방지 승인 이력
- 교차 의사결정 로그: `knowledge-base/governance/chiefs/shared/decision-<YYYY-MM-DD>-<slug>.md`

## 승인 필수 항목

- 범위/비범위 재정의
- 인증/권한/데이터 마이그레이션
- 외부 공개 배포 또는 롤백 판단

## 금지 사항

- 증빙 없는 승인
- Lead/Member를 건너뛴 직접 지시로 추적성 훼손
- CEO 지시를 우회해 팀에 직접 비공식 지시 전달
- 작업 중 P1 리스크 무시
