# project-guidelines/ → knowledge-base/technical/ 경로 매핑

이 문서는 `project-guidelines/` 기존 파일들이 `knowledge-base/`의 어느 경로로 복사되었는지 매핑한다.
기존 `project-guidelines/` 파일은 **변경 없이 원본 유지**되며, `knowledge-base/`는 RAG 최적화 미러다.

---

## 파일 경로 매핑 테이블

| 기존 경로 (`project-guidelines/`) | 새 경로 (`knowledge-base/`) | RAG 도메인 |
|----------------------------------|-----------------------------|-----------|
| `project-guidelines/README.md` | `knowledge-base/technical/README.md` | `technical` |
| `project-guidelines/advanced-rag-architecture.md` | `knowledge-base/rag-pipeline/advanced-rag-architecture.md` | `rag_pipeline` |
| `project-guidelines/agent-communication-auth.md` | `knowledge-base/technical/agent-communication-auth.md` | `technical.security` |
| `project-guidelines/api-contract.md` | `knowledge-base/technical/api-contract.md` | `technical.architecture` |
| `project-guidelines/approval-delegation.md` | `knowledge-base/governance/approval-rules/approval-delegation.md` | `governance.approval_rules` |
| `project-guidelines/architecture.md` | `knowledge-base/technical/architecture.md` | `technical.architecture` |
| `project-guidelines/ceo-command-orchestration.md` | `knowledge-base/operations/ceo-command-orchestration.md` | `operations` |
| `project-guidelines/cross-workdir-collaboration.md` | `knowledge-base/technical/cross-workdir-collaboration.md` | `technical` |
| `project-guidelines/data-model.md` | `knowledge-base/technical/data-model.md` | `technical.architecture` |
| `project-guidelines/deploy-ops.md` | `knowledge-base/technical/deploy-ops.md` | `technical.security` |
| `project-guidelines/design-system-material3.md` | `knowledge-base/technical/design-system-material3.md` | `technical` |
| `project-guidelines/frontend-architecture.md` | `knowledge-base/technical/frontend-architecture.md` | `technical.architecture` |
| `project-guidelines/frontend-ux.md` | `knowledge-base/technical/frontend-ux.md` | `technical` |
| `project-guidelines/mcp-server-rust-architecture.md` | `knowledge-base/technical/mcp-server-rust-architecture.md` | `technical.architecture` |
| `project-guidelines/mode-data-collection.md` | `knowledge-base/technical/experiments/mode-data-collection.md` | `technical.experiments` |
| `project-guidelines/mode-experiment-kpi-schema.md` | `knowledge-base/technical/experiments/mode-experiment-kpi-schema.md` | `technical.experiments` |
| `project-guidelines/mode-impact-report-template.md` | `knowledge-base/technical/experiments/mode-impact-report-template.md` | `technical.experiments` |
| `project-guidelines/operating-modes.md` | `knowledge-base/governance/approval-rules/operating-modes.md` | `governance.approval_rules` |
| `project-guidelines/principles.md` | `knowledge-base/technical/principles.md` | `technical` |
| `project-guidelines/program-composition.md` | `knowledge-base/technical/program-composition.md` | `technical` |
| `project-guidelines/rag-chunking-strategy.md` | `knowledge-base/rag-pipeline/rag-chunking-strategy.md` | `rag_pipeline` |
| `project-guidelines/rag-search-pipeline.md` | `knowledge-base/rag-pipeline/rag-search-pipeline.md` | `rag_pipeline` |
| `project-guidelines/roadmap.md` | `knowledge-base/technical/roadmap.md` | `technical` |
| `project-guidelines/role-capacity-scaling.md` | `knowledge-base/governance/approval-rules/role-capacity-scaling.md` | `governance.approval_rules` |
| `project-guidelines/security.md` | `knowledge-base/technical/security.md` | `technical.security` |
| `project-guidelines/silicon-valley-workstyle.md` | `knowledge-base/technical/silicon-valley-workstyle.md` | `technical` |
| `project-guidelines/testing.md` | `knowledge-base/technical/testing.md` | `technical` |

---

## 도메인 재분류 설명

### governance/approval-rules/ 로 이동한 파일

이 파일들은 기술 문서가 아닌 **거버넌스 규칙**이므로 재분류되었다:

| 파일 | 재분류 이유 |
|------|-----------|
| `approval-delegation.md` | 승인 위임 체계 — 조직 거버넌스 |
| `operating-modes.md` | 운영 모드(Auto/Supervised/Manual) — 거버넌스 정책 |
| `role-capacity-scaling.md` | 역할 확장 정책 — 거버넌스 규칙 |

### operations/ 로 이동한 파일

| 파일 | 재분류 이유 |
|------|-----------|
| `ceo-command-orchestration.md` | CEO 지휘 절차 — 운영 절차 |

### rag-pipeline/ 로 이동한 파일

| 파일 | 재분류 이유 |
|------|-----------|
| `advanced-rag-architecture.md` | RAG 파이프라인 설계 문서 |
| `rag-chunking-strategy.md` | RAG 청킹 전략 |
| `rag-search-pipeline.md` | RAG 검색 파이프라인 |

---

## 주의사항

- `project-guidelines/` 원본 파일은 **삭제하지 않는다** (점진적 이전).
- 신규 문서는 적절한 `knowledge-base/` 도메인에 직접 작성한다.
- 기술 규칙 갱신 시 `project-guidelines/`와 `knowledge-base/` 양쪽 모두 업데이트한다.
