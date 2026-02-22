# docs/ → knowledge-base/ 경로 매핑

이 문서는 `docs/` 기존 파일들이 `knowledge-base/`의 어느 경로로 복사되었는지 매핑한다.
기존 `docs/` 파일은 **변경 없이 원본 유지**되며, `knowledge-base/`는 RAG 최적화 미러다.

---

## 파일 경로 매핑 테이블

| 기존 경로 (`docs/`) | 새 경로 (`knowledge-base/`) | RAG 도메인 |
|--------------------|-----------------------------|-----------|
| `docs/AGENTS.md` | *(이동 없음 — 메타 문서)* | — |
| `docs/agents/README.md` | `knowledge-base/agents/README.md` | `agents.protocols` |
| `docs/agents/communication-protocol.md` | `knowledge-base/agents/communication-protocol.md` | `agents.protocols` |
| `docs/agents/goal-lifecycle.md` | `knowledge-base/agents/goal-lifecycle.md` | `agents.protocols` |
| `docs/agents/registry.md` | `knowledge-base/agents/registry.md` | `agents.protocols` |
| `docs/agents/personas/README.md` | `knowledge-base/agents/personas/README.md` | `agents.personas` |
| `docs/agents/personas/claude-strategist.md` | `knowledge-base/agents/personas/claude-strategist.md` | `agents.personas` |
| `docs/agents/personas/codex-builder.md` | `knowledge-base/agents/personas/codex-builder.md` | `agents.personas` |
| `docs/agents/personas/gemini-analyst.md` | `knowledge-base/agents/personas/gemini-analyst.md` | `agents.personas` |
| `docs/agents/personas/persona-template.md` | `knowledge-base/agents/personas/persona-template.md` | `agents.personas` |
| `docs/agents/personas/rag-data-engineer.md` | `knowledge-base/agents/personas/rag-data-engineer.md` | `agents.personas` |
| `docs/agents/roles/README.md` | `knowledge-base/agents/roles/README.md` | `agents.roles` |
| `docs/agents/roles/data-analyst.md` | `knowledge-base/agents/roles/data-analyst.md` | `agents.roles` |
| `docs/agents/roles/delivery-lead.md` | `knowledge-base/agents/roles/delivery-lead.md` | `agents.roles` |
| `docs/agents/roles/implementation-engineer.md` | `knowledge-base/agents/roles/implementation-engineer.md` | `agents.roles` |
| `docs/agents/roles/rag-engineer.md` | `knowledge-base/agents/roles/rag-engineer.md` | `agents.roles` |
| `docs/agents/roles/role-template.md` | `knowledge-base/agents/roles/role-template.md` | `agents.roles` |
| `docs/agents/roles/strategy-chief.md` | `knowledge-base/agents/roles/strategy-chief.md` | `agents.roles` |
| `docs/chief/chief-operating-charter.md` | `knowledge-base/governance/charters/chief-operating-charter.md` | `governance.charters` |
| `docs/lead/lead-operating-charter.md` | `knowledge-base/governance/charters/lead-operating-charter.md` | `governance.charters` |
| `docs/member/member-operating-charter.md` | `knowledge-base/governance/charters/member-operating-charter.md` | `governance.charters` |
| `docs/chiefs/README.md` | `knowledge-base/governance/chiefs/README.md` | `governance.chiefs` |
| `docs/chiefs/business/README.md` | `knowledge-base/governance/chiefs/business/README.md` | `governance.chiefs` |
| `docs/chiefs/design/README.md` | `knowledge-base/governance/chiefs/design/README.md` | `governance.chiefs` |
| `docs/chiefs/growth/README.md` | `knowledge-base/governance/chiefs/growth/README.md` | `governance.chiefs` |
| `docs/chiefs/platform/README.md` | `knowledge-base/governance/chiefs/platform/README.md` | `governance.chiefs` |
| `docs/chiefs/product/README.md` | `knowledge-base/governance/chiefs/product/README.md` | `governance.chiefs` |
| `docs/chiefs/shared/README.md` | `knowledge-base/governance/chiefs/shared/README.md` | `governance.chiefs` |
| `docs/chiefs/tech/README.md` | `knowledge-base/governance/chiefs/tech/README.md` | `governance.chiefs` |
| `docs/organization/chief-lead-member-raci.md` | `knowledge-base/governance/organization/chief-lead-member-raci.md` | `governance.organization` |
| `docs/operations/terminal-session-management.md` | `knowledge-base/operations/terminal-session-management.md` | `operations` |
| `docs/operations/workdir-guideline-resolution.md` | `knowledge-base/operations/workdir-guideline-resolution.md` | `operations` |
| `docs/plans/README.md` | `knowledge-base/history/plans/README.md` | `history.plans` |
| `docs/reviews/README.md` | `knowledge-base/history/reviews/README.md` | `history.reviews` |
| `docs/solutions/README.md` | `knowledge-base/history/solutions/README.md` | `history.solutions` |

---

## 신규 추가 파일 (docs/에 없던 것)

| 새 파일 | 설명 |
|---------|------|
| `knowledge-base/README.md` | KB 전체 구조 및 RAG 검색 가이드 |
| `knowledge-base/_rag-config/domain-taxonomy.yaml` | 도메인 분류 체계 |
| `knowledge-base/_rag-config/chunking-rules.yaml` | 도메인별 청킹 파라미터 |
| `knowledge-base/_rag-config/index-manifest.yaml` | 인덱스 메타데이터 매니페스트 |
| `knowledge-base/history/README.md` | Compound Engineering 기록 지침 |

---

## 주의사항

- `docs/` 원본 파일은 **삭제하지 않는다** (점진적 이전).
- 에이전트는 RAG 전환 이후 `knowledge-base/`를 우선 검색하되,
  KB에 없는 최신 파일은 `docs/`에서 직접 참조한다.
- 양쪽 경로에서 내용이 다를 경우 `knowledge-base/`를 최신본으로 간주한다.
