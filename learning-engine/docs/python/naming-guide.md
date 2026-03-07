# Learning Engine Python Naming Guide

## 기본 규칙

- 파일명과 모듈명은 `snake_case.py`를 사용한다.
- 함수명은 `snake_case`, 클래스명은 `PascalCase`, 상수명은 `UPPER_SNAKE_CASE`를 사용한다.
- CLI 커맨드 함수는 동사 중심 이름을 사용하고, 필요하면 Typer의 `name=`으로 외부 명령명을 고정한다.

## 모듈 네이밍 기준

| 대상 | 규칙 | 예시 |
|---|---|---|
| 데이터 적재 | 입력 소스 기준 | `data_loader.py` |
| 변환/가공 | 수행 동작 기준 | `feature_extractor.py`, `parquet_writer.py` |
| 학습기 | 목적 기준 | `trainer.py`, `model.py`, `inference.py` |
| 진화 로직 | 도메인 명사 기준 | `genome.py`, `population.py`, `operators.py` |
| 메타 분석 | 결과/행위 기준 | `bottleneck_detector.py`, `directive_generator.py` |

## 상태/출력 키

- feature 딕셔너리 키는 `snake_case`를 유지한다.
- CLI JSON 출력 키와 내부 feature 키는 가능한 한 동일하게 맞춘다.
- 축약어를 새로 만들기보다 기존 키(`work_id`, `agent_type`, `file_count`)를 재사용한다.
