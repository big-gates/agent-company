# Goal Lifecycle

공동 목표를 생성하고 종료하는 상태 전이 규칙이다.

## 상태

- `draft`: 목표 초안
- `planned`: 계획 승인 완료
- `in-progress`: 실행 중
- `reviewing`: 리뷰 중
- `completed`: 완료
- `blocked`: 차단
- `archived`: 보관

## 전이 규칙

1. `draft -> planned`: 전략 책임자 승인 필요
2. `planned -> in-progress`: 담당 구현 에이전트 할당 필요
3. `in-progress -> reviewing`: 검증 로그 첨부 필요
4. `reviewing -> completed`: 리뷰 승인 필요
5. 모든 상태에서 `blocked`로 전환 가능하며 원인 기록 필수

## 목표 문서 최소 항목

- 목표 ID
- 성공 지표(KPI)
- 담당 에이전트
- 완료 기준(DoD)
- 리스크/차단 조건
