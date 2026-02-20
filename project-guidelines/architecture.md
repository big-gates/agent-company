# Architecture

## 시스템 구성

- Web UI: 에이전트 생성/설정/대화 모니터링
- Orchestrator: 목표 분해, 에이전트 라우팅, 상태 전이 관리
- Agent Runtime: 모델별 어댑터(`claude`, `gemini`, `codex`)
- Storage: 에이전트 정의, 메시지 로그, 목표 상태 저장

## 원칙

- 어댑터 계층으로 모델 제공자 교체 비용 최소화
- 업무 상태 전이는 명시적 상태 머신으로 관리
- 감사 추적을 위해 모든 의사소통 이벤트 저장
