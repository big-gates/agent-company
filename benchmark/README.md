# Benchmark Framework

Benchmark task sets and runner for evaluating AI agent performance.

## Structure

```
benchmark/
  tasks/          YAML task definitions (001-*.yaml through 010-*.yaml)
  results/        Output from benchmark runs
  taxonomy.yaml   Failure type classification
  run.mjs         Benchmark runner
```

## Usage

### Prerequisites

```bash
npm install js-yaml
```

### List tasks (dry run)

```bash
node benchmark/run.mjs --dry-run
```

### Run benchmarks

```bash
node benchmark/run.mjs
```

### Filter by category

```bash
node benchmark/run.mjs --filter bugfix
```

### Custom task directory and output

```bash
node benchmark/run.mjs --taskset path/to/tasks/ --out-dir path/to/output/
```

## Task YAML Format

```yaml
id: "001-bugfix-null-check"
title: "Fix null pointer in request handler"
difficulty: easy          # easy | medium | hard
category: bugfix          # bugfix | test-writing | refactoring | docs | api-addition | ...
problem_statement: |
  Description of the problem to solve.
acceptance_criteria:
  - "Criterion 1"
  - "Criterion 2"
expected_department: backend
tags: ["tag1", "tag2"]
```

## Taxonomy

`taxonomy.yaml` defines failure types with severity levels (critical, high, medium, low) used to classify agent errors during benchmark evaluation.

## Integration with A/B Runner

The existing `tools/metrics/run-benchmark-ab.mjs` uses JSON tasksets. To convert YAML tasks for use with the A/B runner, load them with `js-yaml` and pass as the tasks array.
