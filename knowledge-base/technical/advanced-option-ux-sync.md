---
domain: technical
audience: [chief, lead, member]
keywords: [advanced,option,ux,sync]
last-updated: 2026-03-01
---
# Advanced Option UX Sync

## 목적

- 정책 문구(`advanced-option-entry-ux-copy.md`)와 실제 UI 문자열/FAQ를 동기화하는 절차를 표준화한다.

## 입력 문서

- 정책 문구 기준: `knowledge-base/technical/advanced-option-entry-ux-copy.md`
- 승인/전결 기준: `knowledge-base/governance/approval-rules/approval-delegation.md`

## 동기화 대상

| 항목 | 설명 |
|---|---|
| UI 문구 목록 | 제목, 힌트, 경고 배너, 차단 배너, CTA |
| FAQ | 사용자 질문-답변 세트 |
| 상태 조건 | 권장/경고/차단 노출 조건 |
| 승인 경로 | 차단 상태에서 승인 요청 이동 경로 |

## 동기화 체크리스트

1. 정책 문구와 UI 문자열이 1:1 매핑되는지
2. 용어(승인, 차단, 복구)가 FAQ와 동일한지
3. 차단 상태 CTA가 실제 승인 흐름과 연결되는지
4. 복구(F2/F3) 상태 메시지와 충돌이 없는지
5. 완료 상태 문구와 의미 충돌이 없는지

## 리뷰 기준

- 승인 우회로 해석 가능한 문구는 반려
- 수동 개입을 기본 경로로 유도하면 반려
- FAQ 미동기화 상태로 릴리즈 금지

## 산출물

- 반영 문자열 목록
- 검수 결과(pass/fail)
- 미반영 항목 및 다음 배치 액션
