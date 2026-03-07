# AGENTS.md -- learning-engine

> 이 문서는 `learning-engine` 모듈의 운영 기준이다.
> 프로젝트 루트의 [AGENTS.md](../AGENTS.md)가 상위 SoT이며, 이 문서는 자기 학습 엔진의 세부 규칙을 정의한다.

---

## 1) 목적

`learning-engine`은 에피소드 데이터를 학습 데이터로 변환하고, RL/DL/진화/메타 분석 파이프라인을 제공하는 Python 모듈이다.

| 항목 | 값 |
|---|---|
| 언어 | Python >= 3.10 |
| 패키지 관리 | uv + hatchling |
| CLI 진입점 | `python -m learning_engine` / `learning_engine/cli.py` |
| 기본 의존성 | `typer`, `rich`, `pyarrow`, `pyyaml` |
| 선택 의존성 | `stable-baselines3`, `gymnasium`, `torch`, `onnx`, `onnxruntime` |
| 출력 루트 | `{workdir}/.agentCompany/learning-data/` |

---

## 2) 에이전트 문서 라우팅

| 파일 패턴 | 참고 문서 | 비고 |
|---|---|---|
| `learning_engine/cli.py` | `docs/cli/command-guide.md`, `docs/architecture/README.md` | 서브커맨드 추가/변경 |
| `learning_engine/data_loader.py` | `docs/architecture/README.md` | 에피소드/메트릭 적재 |
| `learning_engine/feature_extractor.py` | `docs/ml/training-guide.md` | feature/reward 추출 |
| `learning_engine/parquet_writer.py` | `docs/architecture/README.md` | parquet/summary 출력 |
| `learning_engine/rl/**` | `docs/ml/training-guide.md` | RL 환경, 학습, 추론 |
| `learning_engine/dl/**` | `docs/ml/training-guide.md` | 품질 예측 모델 |
| `learning_engine/evo/**` | `docs/ml/training-guide.md` | 프롬프트 진화 로직 |
| `learning_engine/meta/**` | `docs/ml/training-guide.md` | 병목 감지, Self-Directive |
| `learning_engine/**/*.py` | `docs/python/naming-guide.md` | Python 네이밍/구조 규칙 |
| `pyproject.toml`, `uv.lock` | `docs/architecture/README.md` | 의존성/패키징 변경 |

---

## 3) 프로젝트 전반 원칙

### 3-1. 출력 경로 고정

- 모든 산출물은 `{workdir}/.agentCompany/learning-data/` 하위에 기록한다.
- 모델 산출물은 `models/orchestrator`, `models/quality` 하위로 분리한다.
- 메타 분석 결과는 `learning-data/meta/` 하위에 기록한다.

### 3-2. 파이프라인 분리

| 영역 | 책임 |
|---|---|
| `data_loader.py` | 에피소드/메트릭 원본 적재 |
| `feature_extractor.py` | 공통 feature/reward 벡터 생성 |
| `parquet_writer.py` | parquet + summary 직렬화 |
| `rl/` | PPO 기반 오케스트레이션 추천 |
| `dl/` | 품질/성공 확률 예측 |
| `evo/` | 프롬프트 genome 선택/진화 |
| `meta/` | 병목 감지, Self-Directive/A/B 테스트 |

- CLI는 오케스트레이션만 담당하고, 계산 로직은 하위 모듈로 내려보낸다.
- 공통 입력 스키마는 feature 딕셔너리 하나로 유지한다.

### 3-3. 의존성 원칙

- 기본 명령(`extract`, `stats`, `inspect`)은 ML 선택 의존성 없이 동작해야 한다.
- `train`, `predict`, `train-quality`, `predict-quality`는 ML 의존성이 없을 때 폴백 또는 명확한 오류를 반환해야 한다.
- 새 의존성 추가 시 `pyproject.toml`의 optional dependency 그룹을 먼저 검토한다.

---

## 4) 에이전트 판단 규칙

### 새 기능 추가 시 배치 기준

| 대상 | 위치 |
|---|---|
| 새 CLI 서브커맨드 | `learning_engine/cli.py` |
| 원본 로그/에피소드 적재 | `learning_engine/data_loader.py` |
| feature/reward 계산 | `learning_engine/feature_extractor.py` |
| 직렬화 포맷 추가 | `learning_engine/parquet_writer.py` |
| RL 정책/환경 | `learning_engine/rl/` |
| DL 예측기 | `learning_engine/dl/` |
| 진화 연산자/집단 관리 | `learning_engine/evo/` |
| 메타 분석/지시 생성 | `learning_engine/meta/` |

### 변경 시 동반 갱신

- 서브커맨드 추가/삭제 시 `docs/cli/command-guide.md`를 갱신한다.
- 출력 파일 구조가 바뀌면 `docs/architecture/README.md`를 갱신한다.
- 모델 입력 feature가 바뀌면 `docs/ml/training-guide.md`를 갱신한다.

---

## 5) 세부 지침 문서 위치

| 문서 | 경로 | 설명 |
|---|---|---|
| 아키텍처 개요 | `docs/architecture/README.md` | 패키지 구조, 데이터 흐름, 출력 경로 |
| CLI 커맨드 가이드 | `docs/cli/command-guide.md` | 13개 서브커맨드와 인자 규칙 |
| 학습/추론 가이드 | `docs/ml/training-guide.md` | RL/DL/Evolution/Meta 설계와 출력 |
| Python 네이밍 가이드 | `docs/python/naming-guide.md` | 파일/함수/클래스 네이밍 규칙 |

---

## 6) 문서 운영 규칙

1. 코드 변경과 문서 변경을 분리하지 않는다.
2. CLI, 출력 포맷, feature 스키마 변경은 반드시 해당 가이드를 함께 갱신한다.
3. 새 문서를 추가하면 이 파일의 2번, 5번 테이블도 함께 갱신한다.
4. 루트 [AGENTS.md](../AGENTS.md)와 충돌 시 루트 문서를 우선한다.
