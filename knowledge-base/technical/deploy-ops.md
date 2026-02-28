---
domain: technical
audience: [chief, lead, member]
keywords: [deploy,ops]
last-updated: 2026-03-01
---
# Deploy Ops

## 환경 구분

- `local`: 개발 및 기능 검증
- `staging`: 통합 검증 및 릴리즈 후보
- `production`: 실제 사용자 환경

## 배포 기준

- 배포 전 테스트/리뷰 통과 필수
- 롤백 절차 사전 문서화
- 배포 변경사항은 `work-id`와 함께 기록

## 운영 모니터링

- 에러율, 응답시간, 목표 완료율 지표 추적
- 에이전트 간 메시지 지연 알림 구성
