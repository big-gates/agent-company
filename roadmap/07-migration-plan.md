# Phase 6: Migration & Cleanup

## 목표

기존 코드를 새 아키텍처로 점진적으로 마이그레이션하고,
더 이상 사용하지 않는 레거시 코드를 정리한다.

---

## 1. 마이그레이션 전략

### 원칙: **점진적 교체 (Strangler Fig Pattern)**

기존 코드를 한 번에 삭제하지 않고, 새 코드와 병행 운영하면서 점진적으로 교체한다.

```
Phase 0-1: 새 데이터 모델 + API 추가 (기존과 병행)
Phase 2-4: 새 실행 엔진 + 제안 시스템 추가 (기존과 병행)
Phase 5:   새 대시보드 추가 (기존과 병행)
Phase 6:   기존 코드 제거 ← 이 단계
```

---

## 2. 삭제 대상 모듈

### 2-1. 완전 삭제 (더 이상 불필요)

| 모듈/파일 | 이유 |
|----------|------|
| `runtime_control.rs` (15,000줄) | 새 usecase 모듈들로 완전 대체 |
| `runtime_loop.rs` | department_execution_loop로 대체 |
| `stage_prompting.rs` | prompt_builder.rs로 대체 |
| `auto_stage_executor.rs` | task_executor.rs로 대체 |
| `approval.rs` | 고정 사이클 승인 → 제안 시스템으로 대체 |
| `directive_parser.rs` | directive 개념 삭제 |
| `directive_routing.rs` | directive 개념 삭제 |
| `scaling_management.rs` | 고정 계층 스케일링 → 사용자 수동 배치 |
| `organization_routing.rs` | Chief/Lead/Member 라우팅 → 부서별 에이전트 매칭 |
| `team_templates.rs` | 고정 팀 템플릿 → 사용자 자유 구성 |
| `workstream_agent.rs` | 워크스트림 개념 삭제 |
| `cycle_reporting.rs` | 사이클 보고서 → 태스크 결과로 대체 |
| `knowledge_manifest.rs` | KB 매니페스트 → 프로젝트별 지식으로 대체 |

### 2-2. 리팩터링 후 유지

| 모듈/파일 | 변경 내용 |
|----------|----------|
| `cli_resolution.rs` | 부서별 workdir 지원 추가 (대부분 유지) |
| `command_execution.rs` | cwd 파라미터 추가 (대부분 유지) |
| `experience_store.rs` | 스코프를 부서 단위로 변경 |
| `reflection_engine.rs` | 제안 시스템에 통합 |
| `project_analyzer.rs` | 부서 workdir 분석으로 확장 |
| `failure_detection.rs` | 태스크 실패 감지로 스코프 변경 |
| `progress_tracking.rs` | 태스크 진행률 추적으로 유지 |
| `quality_scoring.rs` | 제안 품질 평가로 확장 |

### 2-3. 완전 삭제 (프론트엔드)

| 모듈/디렉토리 | 이유 |
|-------------|------|
| `web/src/features/runtime-control/` | 새 프로젝트 대시보드로 대체 |
| `web/src/features/organization/` | 고정 조직도 → 부서 구성으로 대체 |
| `web/src/features/goal-board/` | directive 목표 → 제안/태스크로 대체 |
| 기존 runtime WebSocket 로직 | 프로젝트별 WebSocket으로 대체 |

---

## 3. 데이터 마이그레이션

### 3-1. 기존 데이터 구조

```
~/.agentCompany/
├── settings.json
├── agents.json
└── {workdir}/.agentCompany/
    ├── AGENTS.md
    ├── knowledge-base/
    ├── rag-agent-core/
    └── rag-engine-data/
```

### 3-2. 신규 데이터 구조

```
~/.agentCompany/
├── config.json                      # 글로벌 설정 (마이그레이션 버전 포함)
├── projects/
│   └── {project-id}/
│       ├── project.json
│       ├── departments/
│       │   └── {dept-id}/
│       │       ├── department.json
│       │       ├── agents/{agent-id}.json
│       │       ├── tasks/
│       │       └── episodes/
│       ├── proposals/
│       ├── shared-contexts/
│       └── knowledge/
└── templates/
```

### 3-3. 마이그레이션 스크립트

```rust
/// 기존 데이터를 새 구조로 변환
async fn migrate_v1_to_v2(old_config_dir: &Path) -> Result<()> {
    // 1. 기존 settings.json 읽기
    let old_settings = read_old_settings(old_config_dir)?;

    // 2. 기본 프로젝트 생성
    let project = Project {
        id: generate_id(),
        name: "Migrated Project".to_string(),
        ..Default::default()
    };

    // 3. 기존 workdir → 단일 부서로 변환
    let department = Department {
        id: generate_id(),
        project_id: project.id.clone(),
        name: "Main".to_string(),
        category: DepartmentCategory::Custom("migrated".to_string()),
        workdir: old_settings.workdir.clone(),
        ..Default::default()
    };

    // 4. 기존 agents.json → 새 Agent로 변환
    let old_agents = read_old_agents(old_config_dir)?;
    for old_agent in old_agents {
        let agent = Agent {
            id: generate_id(),
            department_id: department.id.clone(),
            project_id: project.id.clone(),
            name: old_agent.display_name,
            agent_type: convert_agent_type(&old_agent.agent_type),
            role: AgentRole {
                name: convert_org_level_to_role(&old_agent.org_level),
                ..Default::default()
            },
            ..Default::default()
        };
        save_agent(&agent)?;
    }

    // 5. 기존 에피소드 데이터 복사
    copy_episodes(old_config_dir, &department)?;

    Ok(())
}
```

---

## 4. AGENTS.md / CLAUDE.md 정리

### 4-1. 삭제 대상 섹션

기존 AGENTS.md에서 새 아키텍처와 맞지 않는 섹션:

| 섹션 | 상태 |
|------|------|
| §4 에이전트 정의 최소 항목 (Chief/Lead/Member) | 삭제 — 자유 역할로 대체 |
| §5 협업 규칙 (PLAN→WORK→REVIEW→COMPOUND) | 삭제 — 태스크 기반으로 대체 |
| §7 RAG 컨텍스트 모델 (36 쿼리 패턴) | 대폭 축소 — 부서별 RAG로 단순화 |
| §8 전결 매트릭스 | 삭제 — 제안 승인으로 대체 |
| §9 Skill System (Core/Domain/MCP/Custom) | 재검토 — 필요 시 유지 |

### 4-2. 신규 AGENTS.md 구조

```markdown
# AGENTS.md

## 1. 프로젝트 목표
## 2. 기술 스택
## 3. 디렉토리 규칙
## 4. 부서 카테고리 정의
## 5. 에이전트 역할 가이드
## 6. 제안 시스템 규칙
## 7. 크로스 부서 협업 규칙
## 8. RAG 설정 (부서별)
```

---

## 5. 삭제할 모듈/디렉토리

| 경로 | 상태 | 비고 |
|------|------|------|
| `rag-agent-core/` | 삭제 또는 대폭 축소 | 36 쿼리 패턴 → 부서별 단순 검색으로 대체 |
| `knowledge-base/agents/` | 대폭 축소 | 고정 페르소나 → 사용자 정의 에이전트 |
| `knowledge-base/governance/` | 삭제 | 고정 계층 거버넌스 불필요 |
| `learning-engine/` | Phase 7로 이관 | 학습 기능은 Phase 7에서 재설계 |
| `scripts/` 중 레거시 | 선별 삭제 | 새 구조에 맞는 것만 유지 |

---

## 6. 마이그레이션 체크리스트

### 6-1. 사전 조건

- [ ] Phase 0-5의 모든 기능이 정상 동작
- [ ] 새 API로 프로젝트/부서/에이전트 생성/관리 가능
- [ ] 새 대시보드에서 모든 주요 기능 사용 가능

### 6-2. 실행 단계

- [ ] 기존 데이터 → 신규 구조 마이그레이션 스크립트 작성 및 테스트
- [ ] 기존 API 라우트에 deprecation 경고 추가
- [ ] 기존 프론트엔드 페이지에서 새 페이지로 리다이렉트
- [ ] 레거시 runtime_control.rs 서브모듈 순차 삭제
- [ ] 레거시 프론트엔드 feature 디렉토리 삭제
- [ ] AGENTS.md 신규 구조로 교체
- [ ] knowledge-base 정리

### 6-3. 롤백 계획

- 마이그레이션 전 git tag 생성 (`v1-legacy-final`)
- 신규 데이터 디렉토리는 기존과 분리 (`projects/` vs 기존 루트)
- 문제 발생 시 git checkout으로 즉시 롤백 가능

---

## 7. 구현 태스크

- [ ] 마이그레이션 스크립트 (`src/application/usecases/migration.rs`)
- [ ] 기존 데이터 변환 로직
- [ ] 레거시 모듈 순차 삭제 (의존성 역순)
- [ ] AGENTS.md 신규 버전 작성
- [ ] 통합 테스트 — 마이그레이션 후 전 기능 정상 동작 확인
