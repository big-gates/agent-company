# Learning Engine Training Guide

## 서브시스템 역할

| 경로 | 역할 |
|---|---|
| `rl/` | PPO 기반 오케스트레이션 추천 |
| `dl/` | 성공 확률/품질 점수 예측 |
| `evo/` | prompt genome 선택, fitness 계산, 세대 진화 |
| `meta/` | 병목 감지, Self-Directive 생성, A/B 상태 조회 |

## 학습 전제 조건

| 커맨드 | 최소 데이터 조건 | 기본 출력 |
|---|---|---|
| `train` | 에피소드 5개 이상 | `models/orchestrator/` |
| `train-quality` | 에피소드 3개 이상 | `models/quality/` |
| `meta-analyze` | 에피소드 5개 이상 | `meta/self-directives.json` |
| `evo-evolve` | 최근 에피소드 존재 | 진화 상태 파일 갱신 |

## 구현 원칙

- RL/DL/Evolution/Meta는 동일한 episode/feature 기초 데이터를 재사용한다.
- 추론 경로는 모델이 없거나 의존성이 부족할 때의 fallback을 명확히 유지한다.
- feature 키를 바꾸면 학습/추론 양쪽과 CLI 출력 형식을 함께 검토한다.
- 새 모델을 추가할 때는 출력 경로와 export 포맷을 먼저 정의한다.

## 출력 규칙

- RL 모델은 `models/orchestrator/` 하위에 저장한다.
- DL 모델은 `models/quality/` 하위에 저장한다.
- ONNX 내보내기가 지원되면 학습 결과와 같은 디렉터리에 둔다.
- Meta 결과는 사람이 읽는 표 출력과 파일 저장을 함께 고려한다.
