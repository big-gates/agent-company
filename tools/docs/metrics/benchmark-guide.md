# Benchmark Guide

## 입력 포맷

| 포맷 | 용도 |
|---|---|
| `metrics.ndjson` | 런타임 이벤트 스트림 |
| `changes.json` | `workId -> changed paths` 매핑 |
| `benchmark-taskset*.json` | 태스크셋 정의 |
| `benchmark-variant*.json` | benchmark variant 설정 |

## 주요 KPI

- `taskSuccessRate`
- `firstPassSuccessRate`
- `medianTimeToGreenSec`
- `blockedRate`
- `avgManualUserInterventionsPerTask`
- `productCodeChangeRatio`

## 러너 출력

`run-benchmark-ab.mjs`는 baseline/candidate 각각의 run 결과와 summary, metrics, changes, 최종 `ab-kpi-report.json`을 만든다.

## 변경 규칙

- KPI 정의를 추가하거나 수정하면 README와 이 문서를 함께 갱신한다.
- 템플릿 필드를 변경하면 검증 스크립트와 사용 예시도 함께 갱신한다.
