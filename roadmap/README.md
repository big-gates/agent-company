# Roadmap

## 피벗 로드맵 (Phase 0-7 완료)

See [pivot-roadmap.md](./pivot-roadmap.md) for the pivot roadmap details.

Phase 0-7 핵심 구현 완료. 단일 워크스페이스 → 멀티 프로젝트/부서 기반 자율 에이전트 협업 전환 완료.

## 24개월 장기 로드맵

See [external-to-own-llm-24month-roadmap.md](./external-to-own-llm-24month-roadmap.md) for the full 24-month roadmap.

자율 멀티 에이전트 협업 플랫폼 → 멀티 도메인 확장 → 자체 모델(회사 자산) 구축 → 사람 개입 최소화.

| Phase | 이름 | 시기 | 핵심 목표 |
|-------|------|------|----------|
| A | Web 기반 자율 에이전트 플랫폼 | 0~3개월 | Web Dashboard 관제 센터 확장, 자율성 Level 0→1 |
| B | 벤치마크 + 데이터 플라이휠 | 3~6개월 | 사내 벤치마크, 데이터 축적, 자율성 Level 1→2 |
| C | 검색 고도화 + 외부 연동 | 6~9개월 | RAG 코드 검색 강화, 이슈 트래커/CI/CD 연동, 자율성 Level 2→3 |
| D | 자체 모델 구축 + 서빙 | 9~18개월 | 오픈소스 모델 SFT, vLLM 서빙, 비용 절감 |
| E | 자기 진화 + 멀티 도메인 | 18~24개월 | 비개발 도메인 확장, 자기 진화 루프, 자율성 Level 4 |

### Phase 6 구현 내역
- Data migration module (`migration.rs`) — legacy settings.json/agents.json to new project structure
- Auto-migration on server startup
- Department execution loop — background task runner per department
- Project WebSocket (`/ws/projects/:projectId`) — real-time event streaming
- Frontend default route changed to `/projects`
- Migration & execution API endpoints (`/api/v1/system/migration/*`, `/api/v1/projects/:id/execution/start`)

### Phase 7 구현 내역
- Episode domain model (`domain::project::episode`) — Episode, EpisodeOutcome, AgentMemory, LearningInsight
- Episode store (`persistence::episode_store`) — episodes, agent memory, insights persistence
- Learning service (`infrastructure::learning_service`) — episode recording, agent memory updates, pattern extraction
- Integrated into ProjectService — auto-records episodes after task execution (success/failure)
- Insight extraction — failure patterns, file hotspots, duration anomalies (every 5 episodes)
- Learning API endpoints — insights, stats, episodes, agent memory (`/api/v1/projects/:id/learning/*`)
- Frontend TypeScript types + API functions for learning features
