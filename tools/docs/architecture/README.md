# Tools Architecture

## 개요

`tools`는 벤치마크/메트릭 처리용 보조 CLI 집합이다. 현재는 `tools/metrics/`가 중심이며, 실행 결과 집계와 벤치마크 셋 검증을 담당한다.

## 구조

| 경로 | 역할 |
|---|---|
| `tools/metrics/benchmark-ab-kpi.mjs` | baseline/candidate KPI 비교 |
| `tools/metrics/run-benchmark-ab.mjs` | 반복 실행, 결과 수집, 요약 생성 |
| `tools/metrics/validate-benchmark-set.mjs` | 태스크셋 형식/분포 검증 |
| `tools/metrics/aggregate-mode-kpi.mjs` | 기존 모드 집계 |
| `tools/metrics/*.json` | taskset, variant, changes 템플릿 |
| `tools/metrics/README.md` | 사용자용 요약 사용법 |

## 운영 원칙

- 입력 파일 경로는 CLI 인자로 명시한다.
- 산출물은 사람이 읽는 요약 JSON과 후속 자동화가 읽을 수 있는 기계형 JSON을 함께 고려한다.
- 런너 계열 도구는 런타임 API 호출과 로컬 git 상태 수집을 수행할 수 있다.
