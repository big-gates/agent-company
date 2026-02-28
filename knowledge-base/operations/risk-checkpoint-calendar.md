---
domain: operations
audience: [chief, lead, member]
keywords: [risk,checkpoint,calendar]
last-updated: 2026-03-01
---
# Risk Checkpoint Calendar

## 목적

- 리스크 항목(R-xx)을 Owner/일정/에스컬레이션 기준으로 운영 가능한 체크포인트로 표준화한다.

## 사용 시점

- PLAN 승인 직후
- WORK 착수 전/중간 점검
- REVIEW 진입 전 재확인

## 표준 캘린더 템플릿

| Risk ID | Risk 요약 | Owner | 시작일 | 체크포인트 일정 | Exit Criteria | Escalation |
|---|---|---|---|---|---|---|
| `R-01` | <요약> | <role> | <date> | <date/time list> | <종료 조건> | <트리거/승격 대상> |
| `R-02` | <요약> | <role> | <date> | <date/time list> | <종료 조건> | <트리거/승격 대상> |
| `R-03` | <요약> | <role> | <date> | <date/time list> | <종료 조건> | <트리거/승격 대상> |
| `R-04` | <요약> | <role> | <date> | <date/time list> | <종료 조건> | <트리거/승격 대상> |

## 운영 규칙

1. 체크포인트 결과는 같은 사이클 문서(`verification-log.md`)에 즉시 기록
2. 일정 지연 1회 이상이면 lead에 즉시 보고
3. 고위험 리스크 반복 시 chief 교차 검토 요청
4. 승인 게이트 관련 리스크는 자동 우회 금지

## 완료 판정

- 각 Risk ID별 Exit Criteria 충족 여부를 `pass/fail`로 기록
- `fail` 항목이 있으면 REVIEW에서 추가작업 여부를 명시
