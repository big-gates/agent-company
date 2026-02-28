---
domain: governance
audience: [chief, lead]
keywords: [member,operating,charter]
last-updated: 2026-03-01
---
# Member Operating Charter

## 책임 범위

- 승인된 PLAN 범위에서 구현/테스트/증빙을 수행한다.
- 해당 PLAN의 상위 `directiveId`를 추적 가능한 형태로 Work Log에 남긴다.
- 명령 실행 결과와 리스크를 Work Log에 재현 가능하게 기록한다.
- 문제 발견 시 은폐 없이 즉시 Lead에 보고한다.

## 필수 산출물

- 구현 변경 파일
- 검증 명령 실행 결과(성공/실패 로그)
- `knowledge-base/history/plans/<work-id>-worklog.md` 증빙 항목

## 반드시 지켜야 하는 규칙

- `1 세션 = 1 work-id`
- 승인 없는 범위 변경 금지
- 실패는 `가정`과 `미검증 근거`를 분리해 기록
- drain 상태에서는 신규 작업을 수락하지 않는다.

## 금지 사항

- Lead 승인 없이 임의 배포
- 사용자(CEO) 직접 지시를 근거로 한 우회 실행
- 타 에이전트 작업공간에서 직접 수정/커밋
- 테스트 미실행 상태에서 “완료” 보고
