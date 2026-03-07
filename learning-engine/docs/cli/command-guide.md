# Learning Engine CLI Command Guide

## 명령 분류

| 그룹 | 커맨드 | 설명 |
|---|---|---|
| 데이터 추출 | `extract`, `stats`, `inspect` | 에피소드 적재, 요약, feature 미리보기 |
| RL | `train`, `predict` | PPO 오케스트레이션 학습/추천 |
| DL | `train-quality`, `predict-quality` | 품질/성공 확률 모델 |
| Evolution | `evo-init`, `evo-select`, `evo-evolve`, `evo-status` | 프롬프트 genome 관리 |
| Meta | `meta-analyze`, `meta-status` | 병목 감지와 Self-Directive 상태 |

총 13개 서브커맨드를 제공한다.

## 공통 규칙

- 대부분의 명령은 `--workdir`를 필수로 받는다.
- 출력 경로는 항상 `{workdir}/.agentCompany/learning-data/` 기준으로 계산한다.
- 사람이 읽는 표와 파이프라인용 JSON/파일 출력을 동시에 제공할 수 있다.

## 대표 실행 예시

```bash
uv run --project learning-engine python -m learning_engine extract --workdir /path/to/workdir
uv run --project learning-engine python -m learning_engine train --workdir /path/to/workdir
uv run --project learning-engine python -m learning_engine evo-status --workdir /path/to/workdir
uv run --project learning-engine python -m learning_engine meta-analyze --workdir /path/to/workdir
```

## 커맨드 추가 규칙

1. Typer `@app.command()` 또는 `@app.command(name=\"...\")`를 사용한다.
2. 새 명령이 만드는 파일은 이 문서와 아키텍처 문서에 함께 등록한다.
3. 실패 조건은 `typer.Exit`로 명확히 반환한다.
4. ML 선택 의존성이 필요한 명령은 missing dependency 메시지를 명시한다.
