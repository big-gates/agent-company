# Learning Engine Architecture

## 개요

`learning-engine`은 런타임 에피소드와 메트릭을 학습 가능한 feature 세트로 변환하고, 이를 바탕으로 RL/DL/진화/메타 분석 기능을 제공한다.

## 패키지 구조

| 경로 | 역할 |
|---|---|
| `learning_engine/cli.py` | 모든 서브커맨드 진입점 |
| `learning_engine/data_loader.py` | 에피소드/메트릭 로더 |
| `learning_engine/feature_extractor.py` | feature/reward 생성 |
| `learning_engine/parquet_writer.py` | parquet/summary 저장 |
| `learning_engine/rl/` | 오케스트레이션 정책 학습/추론 |
| `learning_engine/dl/` | 품질 예측 모델 학습/추론 |
| `learning_engine/evo/` | 프롬프트 genome 진화 |
| `learning_engine/meta/` | 병목 감지, Self-Directive, A/B 상태 |

## 데이터 흐름

1. `data_loader.py`가 에피소드와 메트릭 이벤트를 읽는다.
2. `feature_extractor.py`가 공통 feature 딕셔너리와 reward를 만든다.
3. `parquet_writer.py`가 `features.parquet`, `rewards.parquet`, `summary.json`을 기록한다.
4. `rl/`, `dl/`, `evo/`, `meta/`가 같은 feature/episode 데이터를 재사용한다.

## 출력 디렉터리

기본 출력 루트는 `{workdir}/.agentCompany/learning-data/`다.

| 경로 | 내용 |
|---|---|
| `features.parquet` | 학습용 feature 테이블 |
| `rewards.parquet` | reward 테이블 |
| `summary.json` | 통계 요약 |
| `models/orchestrator/` | RL 모델 + ONNX |
| `models/quality/` | DL 품질 모델 + ONNX |
| `meta/self-directives.json` | 메타 분석 결과 |

## 의존성 계층

- 기본 명령은 `pyarrow`, `rich`, `typer` 수준에서 동작한다.
- ML 계열 명령은 `learning-engine[ml]` 설치를 전제로 한다.
- ML 의존성이 없을 때는 가능한 경우 heuristic/fallback을 유지한다.
