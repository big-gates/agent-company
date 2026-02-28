---
domain: technical
audience: [chief, lead, member]
keywords: [frontend,ux]
last-updated: 2026-03-01
---
# Frontend UX

## 사용자 경험 목표

- CEO가 1개 입력창에서 지시를 등록하면 자동으로 Chief/Team 위임 상태를 추적 가능하게 설계
- 에이전트 생성/편집 흐름을 3단계 이내로 유지
- 목표 상태와 차단 이슈를 대시보드에서 즉시 확인 가능하게 설계
- CEO가 팀원에게 직접 명령하지 않도록 UI 경로를 구조적으로 분리

## 화면 최소 요구

- CEO Directive Composer 화면
- Directive Routing Board(Chief 배정/상태)
- Team Delegation Board(Chief->Lead->Member 위임 트레이스)
- Stage Flow Panel(PLAN/WORK/REVIEW/COMPOUND 진행률 + 단계별 CEO 체크리스트)
- Approval Inbox(PLAN/REVIEW/BLOCKED 우선순위 큐 + 대응 지시 템플릿)
- Team Capacity Panel(Lead 활성 상태, Member 풀 크기, drain 상태)
- Agent Registry 화면
- Persona/Role 편집 화면
- Goal Board(상태별 칸반)
- Agent Communication Log 화면

## 접근성

- 키보드 탐색 지원
- 색상만으로 상태를 구분하지 않음
- 에러 메시지는 입력 필드 인접 영역에 표시
- 지시 라우팅 실패 시 원인과 재시도 액션을 동일 화면에서 제공
- 스케일업/스케일다운 결정 이유를 클릭 1회로 확인 가능해야 한다.
