---
domain: technical
audience: [chief, lead, member]
keywords: [cross,workdir,collaboration]
last-updated: 2026-03-01
---
# Cross Workdir Collaboration

## 목적

- 프로젝트 단위(workdir) 팀 운영을 기본으로 유지한다.
- 프로젝트 규모 확장 시 workdir 간 협업을 안전하고 추적 가능하게 지원한다.
- 격리(독립 운영)와 연동(교차 협업)을 동시에 만족하는 확장 기준을 제공한다.

## 범위 / 비범위

### 범위

- workdir 간 핸드오프 요청/승인/완료 흐름 정의
- 교차 협업 이벤트 계약과 감사 로그 기준 정의
- 정책 충돌 시 차단/강등 규칙 정의

### 비범위

- 단일 전역 작업 큐로 모든 workdir 런타임을 즉시 통합
- 교차 workdir 자동 병합/자동 배포
- 승인 기록 없이 수행되는 직접 실행 위임

## 설계 원칙 (Mandatory)

1. `Isolation First`
   - 기본 실행/승인/로그는 workdir 경계를 유지한다.
   - 교차 협업은 명시적 핸드오프 이벤트로만 시작한다.
2. `Contract First`
   - 교차 협업 요청은 최소 필드를 강제한다.
   - 최소 필드: `sourceWorkdir`, `targetWorkdir`, `handoffWorkId`, `fromAgent`, `toAgent`, `requiredAction`, `riskLevel`, `dueBy`
3. `Approval First`
   - workdir 간 요청은 단일 workdir 내부 요청보다 높은 승인 강도를 기본값으로 사용한다.
   - `riskLevel=high` 또는 정책 충돌 시 `chief` + 사용자 승인으로 강등한다.
4. `Traceability First`
   - 요청/승인/실행/완료 모든 단계에 `requestId`를 부여한다.
   - source/target 양쪽 로그에서 동일 `requestId`를 조회할 수 있어야 한다.

## 협업 상태 모델

- `requested`: source workdir가 target workdir에 핸드오프 요청
- `accepted`: target workdir 승인자 승인 완료
- `in-progress`: target workdir에서 작업 수행 중
- `completed`: 결과 증빙과 함께 완료
- `rejected`: 승인 반려
- `blocked`: 정책 충돌/권한 부족/유효성 실패

## 정책 충돌 처리

- `operatingMode` 충돌:
  - 자동 진행 금지
  - 양쪽 정책 비교 결과와 차단 사유를 로그에 기록
- 전결 규칙 충돌:
  - 더 엄격한 규칙을 우선 적용
  - 해소 불가 시 사용자 최종 승인 요청
- 역할/권한 불일치:
  - `orgLevel` 검증 실패로 처리하고 `blocked` 기록

## 데이터/이벤트 기준

- 기존 workdir 로그(`events.ndjson`)는 유지한다.
- 교차 협업 이벤트는 아래 유형을 추가한다.
  - `handoff.requested`
  - `handoff.approved`
  - `handoff.rejected`
  - `handoff.started`
  - `handoff.completed`
  - `handoff.blocked`
- 필수 공통 필드:
  - `timestamp`, `requestId`, `sourceWorkdir`, `targetWorkdir`, `handoffWorkId`, `operatingMode`, `riskLevel`, `policyHash`, `reason`

## 단계별 도입 가이드

### Step 1 (MVP)

- 비동기 핸드오프만 지원한다.
- runtime 실행 루프는 workdir별 독립 실행을 유지한다.
- UI는 "요청/승인/상태 조회" 중심으로 최소 기능 제공

### Step 2 (Beta)

- 교차 협업 SLA(대기 시간, 승인 지연, 실패율) 측정
- 재시도/중복 방지(idempotency key) 정책 도입
- 교차 협업 대시보드(요청량, 승인율, 블로킹 사유) 제공

### Step 3 (GA)

- 멀티 프로젝트 프로그램(상위 initiative) 단위 의존성 그래프 지원
- 템플릿 기반 협업 플레이북(보안/플랫폼/제품) 제공
- 감사/컴플라이언스 리포트 자동 생성

## 구현 체크리스트 (Mandatory)

- [ ] 기존 단일 workdir 기능 회귀 없이 동작한다.
- [ ] 교차 협업 요청은 명시적 승인 없이는 실행되지 않는다.
- [ ] source/target 양쪽에서 같은 `requestId`로 추적 가능하다.
- [ ] 실패/중복 전송 시 idempotency가 보장된다.
- [ ] 정책 충돌 시 자동 성공 대신 `blocked`로 종료된다.
