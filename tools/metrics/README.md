# Runtime Benchmark Metrics

## 1) A/B KPI 집계

```bash
node tools/metrics/benchmark-ab-kpi.mjs \
  --baseline /path/to/baseline-metrics.ndjson \
  --candidate /path/to/candidate-metrics.ndjson \
  --baseline-changes /path/to/baseline-work-changes.json \
  --candidate-changes /path/to/candidate-work-changes.json \
  --out /tmp/benchmark-report.json
```

- `--baseline`, `--candidate`: 필수. `metrics.ndjson` 경로
- `--*-changes`: 선택. `workId -> changed paths` 매핑
- 산출 KPI:
  - `taskSuccessRate`
  - `firstPassSuccessRate`
  - `medianTimeToGreenSec`
  - `blockedRate` + `blockedRateByReason`
  - `avgManualUserInterventionsPerTask`
  - `productCodeChangeRatio` (`web/src`, `mcp-server/src` 비중)

## 2) 템플릿

- Task set 템플릿: `tools/metrics/benchmark-taskset.template.json`
- 50-run 샘플 세트(20/10/10/10): `tools/metrics/benchmark-taskset.sample-50.json`
- 변경 파일 매핑 템플릿: `tools/metrics/work-changes.template.json`
- 모드 집계(기존): `tools/metrics/aggregate-mode-kpi.mjs`

## 3) 벤치마크 세트 검증 (20/10/10/10)

```bash
node tools/metrics/validate-benchmark-set.mjs tools/metrics/benchmark-taskset.sample-50.json
```

## 4) A/B 러너 (자동 제출/반복/집계)

```bash
node tools/metrics/run-benchmark-ab.mjs \
  --taskset tools/metrics/benchmark-taskset.template.json \
  --baseline-config tools/metrics/benchmark-variant.template.json \
  --candidate-config /path/candidate.variant.json \
  --repeats 3 \
  --reset-mode hard \
  --out-dir /tmp/benchmark-runs
```

- 결과 파일:
  - `baseline-run-results.json`, `candidate-run-results.json`
  - `baseline-summary.json`, `candidate-summary.json`
  - `baseline-metrics.ndjson`, `candidate-metrics.ndjson`
  - `baseline-work-changes.json`, `candidate-work-changes.json`
  - `ab-kpi-report.json`

## 5) 승자 판정 기준

- 최소 run 수: 변형별 `30` 이상
- `candidate` 승자 조건:
  - `taskSuccessRate` 증가
  - `medianTimeToGreenSec` 감소
  - `avgManualUserInterventionsPerTask` 감소
