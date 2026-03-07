# AGENTS.md -- tools

> 이 문서는 `tools` 모듈의 운영 기준이다.
> 프로젝트 루트의 [AGENTS.md](../AGENTS.md)가 상위 SoT이며, 이 문서는 벤치마크/메트릭 유틸리티의 세부 규칙을 정의한다.

---

## 1) 목적

`tools`는 벤치마크 실행 결과를 검증하고 KPI를 집계하는 CLI 및 JSON 템플릿 모듈이다. 현재 중심 영역은 `tools/metrics/`다.

| 항목 | 값 |
|---|---|
| 런타임 | Node.js ESM |
| 주요 디렉터리 | `tools/metrics/` |
| 입력 | `metrics.ndjson`, changes JSON, taskset/variant JSON |
| 출력 | 요약 JSON, KPI 리포트, 벤치마크 실행 산출물 |

---

## 2) 에이전트 문서 라우팅

| 파일 패턴 | 참고 문서 | 비고 |
|---|---|---|
| `tools/metrics/*.mjs` | `docs/metrics/benchmark-guide.md`, `docs/node/cli-guide.md` | KPI 계산/러너/검증 로직 |
| `tools/metrics/*.json` | `docs/metrics/benchmark-guide.md` | taskset/variant/changes 템플릿 |
| `tools/metrics/README.md` | `docs/architecture/README.md` | 사용법, 카탈로그 |

---

## 3) 프로젝트 전반 원칙

- 입력 포맷(`ndjson`, `changes.json`, taskset JSON)은 가능한 한 후방 호환성을 유지한다.
- CLI는 배치 실행을 전제로 하므로 사용법/검증 오류를 명확히 출력한다.
- KPI 정의가 바뀌면 관련 템플릿, README, 문서를 함께 갱신한다.

---

## 4) 에이전트 판단 규칙

| 대상 | 위치 |
|---|---|
| KPI 집계 로직 | `tools/metrics/benchmark-ab-kpi.mjs`, `aggregate-mode-kpi.mjs` |
| 벤치마크 오케스트레이션 | `tools/metrics/run-benchmark-ab.mjs` |
| 입력 검증 | `tools/metrics/validate-benchmark-set.mjs` |
| 템플릿 | `tools/metrics/*.template.json`, `*.sample*.json` |

- 새 KPI를 추가하면 계산 로직과 문서 정의를 동시에 갱신한다.
- 새 템플릿 필드를 추가하면 관련 CLI의 입력 검증도 함께 갱신한다.

---

## 5) 세부 지침 문서 위치

| 문서 | 경로 | 설명 |
|---|---|---|
| 아키텍처 개요 | `docs/architecture/README.md` | `tools/metrics/` 범위와 파일 맵 |
| 벤치마크 가이드 | `docs/metrics/benchmark-guide.md` | 입력/출력 포맷, KPI 정의 |
| Node CLI 가이드 | `docs/node/cli-guide.md` | 인자 파싱, fs/spawn 패턴, 오류 처리 |

---

## 6) 문서 운영 규칙

1. CLI 입력/출력 포맷 변경 시 관련 템플릿과 문서를 함께 수정한다.
2. 새 유틸리티를 추가하면 이 파일의 2번, 5번 테이블을 함께 갱신한다.
3. 루트 [AGENTS.md](../AGENTS.md)와 충돌 시 루트 문서를 우선한다.
