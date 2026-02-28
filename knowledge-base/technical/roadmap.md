---
domain: technical
audience: [chief, lead, member]
keywords: [roadmap]
last-updated: 2026-03-01
---
# Roadmap

## 목적

- 상용화 대비 지침 커스터마이징 구조를 단계적으로 도입한다.
- 현재 단계는 `MVP 빠른 검증`을 최우선으로 한다.

## 제품 원칙 (Mandatory)

- 내부 시스템 지침 원문은 UI/API로 노출하지 않는다.
- 사용자 커스터마이징은 `정의된 프로필 필드`만 허용한다.
- 최종 프롬프트 조합은 서버에서만 수행한다.
- 실행 로그에는 원문 대신 `policyVersion`, `policyHash`, `appliedProfileId`를 남긴다.

## 범위 / 비범위

### 범위

- 워킹 디렉터리 단위 지침 프로필 선택/적용
- 에이전트 생성 시 프로필 연결
- 런타임 실행 시 선택된 프로필을 일관 적용

### 비범위

- 사용자 자유 텍스트 기반 시스템 프롬프트 직접 편집
- 클라이언트 사이드 프롬프트 병합/렌더링
- 모델별 고급 튜닝 파라미터 전체 공개

## 단계별 로드맵

### Phase 0: MVP 검증 (현재 우선)

- 목표: 최소 기능으로 사용자 가치와 운영 리스크를 빠르게 검증
- 기능:
  - CEO Dashboard `directive` 입력/조회
  - `directive -> chief-brief -> work-order` 최소 라우팅 플로우
  - 기본 프로필 3종 제공: `strict`, `balanced`, `fast`
  - 노출 필드: `tone`, `verbosity`, `riskLevel`
  - 워킹 디렉터리별 기본 프로필 저장
  - 에이전트 생성 시 프로필 선택 가능
- 완료 기준(DoD):
  - CEO 지시가 Chief 경유 없이 팀에 직접 전달되지 않음
  - 프로필 선택/저장/적용이 한 사이클로 동작
  - 실행 로그에서 적용 프로필 식별 가능
  - 내부 지침 원문 비노출 보장

### Phase 1: 운영 안정화 (Beta)

- 목표: 조직/역할별 정책 차등 적용과 변경 통제 강화
- 기능:
  - `orgLevel(chief|lead|member)` 기반 기본 프로필 매핑
  - Draft/Publish 정책 버전 관리
  - 필드 단위 유효성 검증과 안전 가드레일 강화
- 완료 기준(DoD):
  - 게시 전/후 정책 추적 가능
  - 롤백 가능한 정책 배포 이력 확보

### Phase 2: 상용 확장 (GA)

- 목표: 멀티 테넌트/감사 대응/보안 운영 표준화
- 기능:
  - 테넌트 단위 정책 분리
  - 감사 로그 대시보드
  - 권한 기반 정책 편집 워크플로우
- 완료 기준(DoD):
  - 테넌트 간 정책 격리 검증 완료
  - 보안/감사 요구사항 충족

## 이중 운영 모드 확장 트랙

### Track A: 아키텍처 정합성 (현재 방식 + 실리콘밸리식 공존)

- 목표: workdir 단위로 `governed`/`silicon-valley` 모드를 선택해도 런타임 일관성을 유지한다.
- 기능:
  - `config.json`에 `operatingMode` 저장
  - 전결 검증 시 `operatingMode + riskLevel` 기반 규칙 해석
  - 이벤트 로그에 `operatingMode`, `approvalRuleVersion` 기록
- 완료 기준(DoD):
  - 동일 전환 요청이 모드별로 의도된 승인 결과를 반환
  - 모드 전환 이력이 추적 가능

### Track B: 실리콘밸리식 운영 검증 (MVP 실험)

- 목표: 속도 모드가 실제로 학습 속도를 높이는지 수치로 검증한다.
- 기능:
  - 1주 실험 사이클 템플릿 제공
  - 저위험 전환에 대한 `lead` 위임 적용
  - `continue | pivot | stop` 결론 기록 필수화
- 완료 기준(DoD):
  - 주간 실험 수 증가
  - 아이디어→검증 리드타임 단축
  - 고위험 승인 우회 0건

### Track C: 워킹 디렉터리 간 협업 확장 (중장기)

- 목표: 프로젝트 단위 팀 운영을 유지하면서, 프로젝트가 커질 때 workdir 간 협업을 안전하게 확장한다.
- 기능:
  - workdir 간 협업 메시지 계약(`sourceWorkdir`, `targetWorkdir`, `handoffWorkId`) 정의
  - 단일 workdir 승인 규칙을 유지한 상태에서 교차 협업 승인 게이트 추가
  - workdir별 이벤트 로그 + 교차 협업 로그를 함께 추적하는 감사 경로 구성
  - 기본 동기화 방식은 비동기 핸드오프(메시지/증빙 기반)로 시작
- 완료 기준(DoD):
  - 교차 협업 요청/승인/완료 이력이 재현 가능
  - 단일 workdir 격리 규칙을 깨지 않고 협업 흐름이 동작
  - 실패/중복 전송 상황에서 idempotency 보장

### Track D: CEO 지시 오케스트레이션 정식화 (우선)

- 목표: 사용자(CEO) 입력을 조직 계층(`chief -> lead -> member`)으로 강제 라우팅한다.
- 기능:
  - `POST /api/runtime/directives` 진입점 추가
  - `POST /api/runtime/command` 외부 직접 호출 차단
  - Directive Routing Board / Team Delegation Board UX 제공
- 완료 기준(DoD):
  - CEO direct-to-team 우회 0건
  - directiveId 기준 상하향 보고 추적률 100%
  - 지시 생성 후 첫 chief 응답 SLA(2시간) 준수율 측정 가능

### Track E: 역할 탄력 스케일링 자동화 (우선)

- 목표: `chief` 고정, `lead/member` 탄력 운영으로 처리량과 비용 효율을 동시에 확보한다.
- 기능:
  - `capacityPolicy` 저장/조회 API
  - `scaling status/reconcile` API
  - 대시보드 Team Capacity Panel + 스케일 이벤트 로그
- 완료 기준(DoD):
  - queue 대기 p95 개선
  - 스케일다운 시 drain 누락 0건
  - 고위험 작업 중 `lead` 비활성화 0건

## 검증 지표 (MVP)

- 첫 프로필 설정 완료 시간
- 에이전트 생성 후 첫 실행 성공률
- 정책 관련 오류율(적용 실패/검증 실패)
- 사용자 재방문 시 동일 설정 재현률

## 연계 문서

- 아키텍처 원칙: `knowledge-base/technical/architecture.md`
- API/이벤트 계약: `knowledge-base/technical/api-contract.md`
- 인증/실행 정책: `knowledge-base/technical/agent-communication-auth.md`
- 보안 기준: `knowledge-base/technical/security.md`
- 이중 모드 운영: `knowledge-base/governance/approval-rules/operating-modes.md`
- 속도 모드 지침: `knowledge-base/technical/silicon-valley-workstyle.md`
- workdir 간 협업 지침: `knowledge-base/technical/cross-workdir-collaboration.md`
- CEO 지시 체계: `knowledge-base/operations/ceo-command-orchestration.md`
- 역할 탄력 스케일링: `knowledge-base/governance/approval-rules/role-capacity-scaling.md`
