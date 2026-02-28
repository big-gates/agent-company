---
domain: technical
audience: [chief, lead]
keywords: [mode,data,collection]
last-updated: 2026-03-01
---
# Mode Data Collection

## 목적

- 모드 비교(`governed` vs `silicon-valley`)를 위한 근거 데이터를 운영 중 자동 누적한다.

## 수집 경로

- `WORK_DIR/.agentCompany/logs/events.ndjson`
  - stage 진행 이벤트 원본
- `WORK_DIR/.agentCompany/logs/metrics.ndjson`
  - 모드 변경/전결 검증 이벤트 원본

## 실시간 적재 규칙

1. 운영 모드 변경 시 `mode.changed`를 기록한다.
2. 전결 검증 호출 시 `approval.validated`를 기록한다.
3. 가능하면 전결 검증 요청에 `workId`, `riskLevel`을 포함한다.
4. 고위험(`riskLevel=high`) 이벤트는 별도 태그로 분류한다.

## 롤링 보관 정책 (상용 권장)

- `events.ndjson`은 기본적으로 최대 1000줄 롤링된다.
- `metrics.ndjson`은 기본적으로 최대 20000줄 롤링된다.
- `metrics.ndjson` 롤링 임계값은 최소 5000줄보다 작게 설정할 수 없다.
- 서버 실행 시 아래 환경변수로 임계값을 조정한다.
  - `AGENT_COMPANY_EVENTS_MAX_ENTRIES=<n>`
  - `AGENT_COMPANY_METRICS_MAX_ENTRIES=<n>` (최소 5000 보장)
- 산정식 권장:
  - `AGENT_COMPANY_METRICS_MAX_ENTRIES >= (최근 7일 일평균 approval.validated 건수) * 42일 * 1.2`
  - 계산값이 5000 미만이면 5000을 사용한다.

## 수집 품질 가드레일

- `workId` 누락 비율 주간 5% 이하 유지
- `riskLevel=unknown` 비율 주간 10% 이하 유지
- 타임스탬프는 UTC ISO-8601 고정

## 적재 파이프라인 (권장)

1. 수집: 워크디렉터리별 `metrics.ndjson`/`events.ndjson` 스냅샷 수집
2. 정규화: JSON 라인 파싱 후 공통 컬럼 정규화
3. 적재: `fact_approval_validations`, `fact_mode_changes`, `fact_stage_events`
4. 집계: 일간 KPI 테이블 생성
5. 리포팅: 주간 `Mode Impact Report` 생성

## API 기반 수집 (MVP)

- `GET /api/runtime/metrics?workdir=<path>&limit=200`
  - 최근 계측 이벤트를 원시 JSON으로 반환
- `POST /api/runtime/approval/validate`
  - `riskLevel`, `workId`를 요청 필드로 전달 가능

## 오프라인 집계 도구 (MVP)

```bash
node tools/metrics/aggregate-mode-kpi.mjs \
  "/absolute/path/to/workdir/.agentCompany/logs/metrics.ndjson"
```

- 출력: 모드별 승인 통과율, 리스크 분포, `workId` 누락 건수

## 운영 체크리스트

- [ ] 모든 workdir에 `.agentCompany/logs/metrics.ndjson` 생성 확인
- [ ] 모드 전환 이벤트 기록 확인
- [ ] 승인 검증 이벤트 기록 확인
- [ ] 주간 리포트 자동 생성 파이프라인 확인
