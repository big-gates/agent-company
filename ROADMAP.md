# Roadmap

See [roadmap/README.md](./roadmap/README.md) for the full pivot roadmap.

## Progress: Phase 0-7 Complete

Phase 0-7 핵심 구현 완료. 전체 피벗 로드맵 완료.

Pivoting from single-workspace hierarchical cycles to multi-project, department-based autonomous agent collaboration.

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
