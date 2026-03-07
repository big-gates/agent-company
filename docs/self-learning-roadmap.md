# Self-Learning Evolution Roadmap

> agentCompany 프로젝트에 ML/DL/RL을 통합하여 자가 학습 시스템으로 진화시키는 로드맵

## 현재 vs 목표

| 현재 (Rule-based) | 목표 (Learning-based) |
|---|---|
| 고정 휴리스틱 라우팅 | RL 기반 에이전트 배정 |
| 키워드 기반 리뷰 점수 | 학습된 코드 품질 예측 |
| 수동 Top-K RAG | Fine-tuned 임베딩 검색 |
| 고정 프롬프트 템플릿 | 강화학습 프롬프트 최적화 |
| 단순 에피소드 기록 | 시계열 패턴 학습 |

---

## Layer 1: 데이터 파이프라인 (기반) [IMPLEMENTED]

ML의 핵심은 데이터. 현재 쌓이는 에피소드/메트릭 데이터를 학습 가능한 feature 테이블로 변환한다.

### 1-1. 데이터 소스

| 소스 | 경로 | 포맷 |
|---|---|---|
| 에피소드 기록 | `{workdir}/.agentCompany/experience-store/*.json` | EpisodeRecord JSON |
| 메트릭 이벤트 | `{workdir}/.agentCompany/logs/metrics/*.ndjson` | NDJSON (work.file_accuracy, stage.input.tokens 등) |
| 전문성 점수 | `{workdir}/.agentCompany/experience-store/expertise-scores.json` | AgentDomainScore JSON |
| 학습 검증 명령 | `{workdir}/.agentCompany/experience-store/learned-verifications.json` | JSON array |

### 1-2. Feature 추출

에피소드 + 메트릭을 결합하여 ML-ready feature 테이블을 생성한다:

- **State features**: complexity, file_count, agent_type, org_level, has_rag_context, plan_quality, past_failures, confidence
- **Action features**: timeout, member_count, retry_count, execution_mode
- **Reward signals**: success/failure, file_accuracy, review_score, cycle_time

### 1-3. 출력

| 파일 | 내용 |
|---|---|
| `learning-data/features.parquet` | 에피소드별 feature 테이블 |
| `learning-data/rewards.parquet` | 보상 신호 (성공률, 품질, 시간) |
| `learning-data/summary.json` | 데이터셋 통계 요약 |

### 1-4. 실행

```bash
cd learning-engine && uv sync
uv run --project learning-engine learning-engine/cli.py extract --workdir /path/to/project
uv run --project learning-engine learning-engine/cli.py stats
```

---

## Layer 2: 강화학습 - 에이전트 오케스트레이션 [IMPLEMENTED]

에이전트 배정, 타임아웃, 재시도 전략을 RL Agent가 학습한다.

### 2-1. RL 환경 (Gymnasium)

- **State**: 10-dim continuous [0,1] — agent_type, org_level, execution_mode, file_count, has_rag_context, pre_confidence, past_failure_count, past_success_rate, member_count, retry_count
- **Action**: MultiDiscrete([3,3,3,3]) — agent_type(claude/gemini/codex), member_count(1/2/3), timeout_tier(5m/10m/20m), retry_strategy(2/3/4)
- **Reward**: success(+10/-5) + file_accuracy(*3) + review_score(*2/100) + verification(+1) - time_penalty(t/600) + resource_efficiency(0~1)

### 2-2. 학습

- PPO (Proximal Policy Optimization) via stable-baselines3
- 오프라인: 과거 에피소드 리플레이로 학습
- ONNX 내보내기: `orchestrator_policy.onnx` (Rust/Python 양쪽 추론 가능)
- 자동 재학습: 에피소드 10개마다 자동 feature 추출 → 수동 `train` 호출로 재학습

### 2-3. Rust 통합

- `query_rl_orchestrator()`: Python subprocess로 ONNX/SB3 추론
- 모델 없으면 heuristic_fallback (기존 규칙 기반 동작 유지)
- REST API: `POST /api/runtime/learning/train`, `POST /api/runtime/learning/predict`

### 2-4. 실행

```bash
# 학습 (최소 5 에피소드 필요)
uv run --project learning-engine python -m learning_engine train --workdir /path --timesteps 10000

# 추론 (최신 에피소드 기반)
uv run --project learning-engine python -m learning_engine predict --workdir /path

# 커스텀 state로 추론
uv run --project learning-engine python -m learning_engine predict --workdir /path --state-json '{"file_count":8,"pre_confidence":60}'
```

### 2-5. 산출물

| 파일 | 크기 | 용도 |
|---|---|---|
| `ppo_orchestrator.zip` | ~150KB | SB3 학습 모델 (Python 전용) |
| `orchestrator_policy.onnx` | ~24KB | ONNX 추론 모델 (크로스 플랫폼) |
| `training_meta.json` | ~400B | 학습 하이퍼파라미터 기록 |

---

## Layer 3: 딥러닝 - 품질 예측 & 실패 예방 [IMPLEMENTED]

사이클 실행 전에 성공 확률을 예측하여 사전 조치한다.

### 3-1. 모델

- **CycleOutcomePredictor**: Multi-task MLP (20-dim input → 4 heads)
  - `success_head`: P(success) — BCE loss ×2.0
  - `quality_head`: quality_score (0-100) — MSE/10000
  - `failure_head`: 15-class failure kind — CE loss ×1.5
  - `time_head`: estimated cycle time (sec) — MSE/1M ×0.5
- **Architecture**: Shared backbone (2× Linear+ReLU+Dropout(0.2)) → 4 독립 head
- **Input features (20-dim)**: agent_type, org_level, execution_mode, file_count, has_rag_context, pre_confidence, past_failure_count, past_success_rate, member_count, retry_count, plan_quality, review_score, domain classification (backend/frontend/test/infra), health_score, complexity, prev_cycle_success, agent_experience_score, verification_count, is_multi_agent, rag_result_count

### 3-2. 학습

```bash
# 학습 (에피소드 데이터 필요)
uv run --project learning-engine --extra ml python -m learning_engine train-quality --workdir /path

# 추론
uv run --project learning-engine --extra ml python -m learning_engine.dl.inference \
  --model-dir /path/.agentCompany/learning-data/models/quality \
  --state-json '{"file_count":5,"pre_confidence":65,"past_failure_count":1}'
```

### 3-3. 산출물

| 파일 | 용도 |
|---|---|
| `quality_predictor.pt` | PyTorch 학습 모델 |
| `quality_predictor.onnx` | ONNX 추론 모델 (크로스 플랫폼) |
| `quality_predictor_meta.json` | 학습 메타데이터 |

### 3-4. Rust 통합

- `predict_quality()`: Python subprocess로 ONNX/PyTorch 추론
- 모델 없으면 heuristic_fallback (규칙 기반 예측 유지)
- REST API: `POST /api/runtime/learning/predict-quality`
- 출력: `{p_success, quality_score, failure_kind, failure_confidence, est_time_sec, risk_level, recommendation}`

### 3-5. 활용

- `risk_level == "high"` (P(success) < 0.4): "Directive 분할 또는 단계별 실행 권장" 경고
- `risk_level == "low"` (P(success) ≥ 0.7): 정상 실행
- 예측 failure_kind에 따라 실패 유형별 구체적 힌트 제공 (예: PlanArtifactMissing → "PLAN 재시도 허용")

---

## Layer 4: 프롬프트 진화 (Evolutionary Optimization) [IMPLEMENTED]

프롬프트를 유전자로 취급하여, 성과 기반으로 자동 진화시킨다.

### 4-1. Prompt Genome (10개 유전자)

| Gene | 가능한 값 | 제어 대상 |
|---|---|---|
| `role_framing` | strict_hierarchy / collaborative / autonomous | 역할 프레이밍 스타일 |
| `constraint_emphasis` | minimal / moderate / strict | 제약 조건 강조 수준 |
| `context_ordering` | plan_first / goal_first / context_first | 핵심 컨텍스트 배치 순서 |
| `plan_detail_level` | concise / standard / verbose | PLAN 산출물 상세도 |
| `verification_emphasis` | light / moderate / thorough | 검증 명령 강조 수준 |
| `example_style` | none / brief / detailed | 예시 포함 수준 |
| `exploration_depth` | minimal / standard / deep | PLAN 전 파일 탐색 깊이 |
| `failure_avoidance_weight` | low / medium / high | 과거 실패 회피 강조 |
| `dod_strictness` | flexible / standard / strict | DoD 준수 엄격도 |
| `reporting_verbosity` | brief / standard / detailed | 산출물 보고 상세도 |

- **Fitness**: success × 30 + file_accuracy × 20 + review_score × 0.5 + verification_bonus(3) - time_penalty(t/600)

### 4-2. 진화 전략

- **Population**: 10개 프롬프트 변형 (기본 genome 1개 + 랜덤 9개)
- **Selection**: 토너먼트 선택 (k=3) + 상위 30% 보존 (elite)
- **Crossover**: 균일 교차 (각 유전자 50% 확률로 부모 선택)
- **Mutation**: 점 돌연변이 (mutation_rate=0.15)
- **Genome 선택**: epsilon-greedy (ε=0.2) — 80% 최고 fitness, 20% under-explored genome
- **세대 전환**: 에피소드 10개마다 자동 진화

### 4-3. 실행

```bash
# 초기 집단 생성
uv run --project learning-engine python -m learning_engine evo-init --workdir /path

# genome 선택 (실행 전)
uv run --project learning-engine python -m learning_engine evo-select --workdir /path --work-id work-123

# 진화 실행
uv run --project learning-engine python -m learning_engine evo-evolve --workdir /path

# 상태 조회
uv run --project learning-engine python -m learning_engine evo-status --workdir /path
```

### 4-4. Rust 통합

- Directive 생성 시 `select_prompt_genome()` → genome 자동 할당 (비차단)
- auto_stage_executor: `load_evo_modifiers()` → genome genes → 프롬프트 수정 지시문 주입
- `build_auto_stage_command()` param 25: `evo_modifiers` — `[프롬프트 최적화 지침]` 블록
- 에피소드 10개마다 `evolve` 자동 실행 (백그라운드 tokio::spawn)
- REST API: `POST /api/runtime/evo/init`, `POST /api/runtime/evo/select`, `POST /api/runtime/evo/evolve`, `GET /api/runtime/evo/status`

### 4-5. 산출물

| 파일 | 용도 |
|---|---|
| `prompt-evo/population.json` | 현재 세대 집단 (genome × 10) |
| `prompt-evo/generation-NNNN.json` | 세대별 스냅샷 |
| `prompt-evo/genome-assignments.json` | work_id → genome_id 매핑 |
| `prompt-evo/evolution-history.jsonl` | 진화 이력 로그 |

---

## Layer 5: 자기 개선 루프 (Meta-Learning) [IMPLEMENTED]

시스템이 자기 자신의 병목을 감지하고 개선 Directive를 자동 생성한다.

### 5-1. 병목 감지 (5가지 detector)

| Detector | 감지 대상 | Severity 기준 |
|---|---|---|
| `stage_failure` | 단계별 실패율 (PLAN/WORK/RAG) | ≥ 80% → critical, ≥ 60% → warning |
| `agent_underperform` | 에이전트별 성과 편차 | 전체 평균 대비 gap > 0.4 → critical |
| `trend_decline` | 시계열 성과 추세 하락 (최근 절반 vs 이전 절반) | > 30%p 하락 → critical |
| `recurring_failure` | 같은 failure_kind 반복 | ≥ 50% 비율 → critical |
| `low_accuracy` | 도메인별 파일 정확도 | < 30% → critical |

### 5-2. Self-Directive 생성

- 병목 → 가설(hypothesis) → 수정 대상(target_area: prompt/config/code/system) → Directive 구조체 자동 생성
- `target_files`, `dod`, `verification_commands` 포함
- **CEO 승인 필수** (Human-in-the-loop): `POST /api/runtime/meta/approve` 로 승인
- 거부: `POST /api/runtime/meta/reject`

### 5-3. A/B 테스트

- `POST /api/runtime/meta/ab-create`: 최근 10건 에피소드를 baseline으로 기록
- Directive 적용 후 `POST /api/runtime/meta/ab-eval`: treatment 에피소드와 비교
- **판정 기준**: treatment 성공률 ≥ 70% → merge, 아니면 rollback
- baseline 대비 10%p 이상 개선 시 기준 미달이어도 merge 허용

### 5-4. 실행

```bash
# 병목 분석 + Self-Directive 생성
uv run --project learning-engine python -m learning_engine meta-analyze --workdir /path

# 현황 조회
uv run --project learning-engine python -m learning_engine meta-status --workdir /path
```

### 5-5. Rust 통합

- 에피소드 20개마다 `analyze` 자동 실행 (백그라운드 tokio::spawn)
- 병목 감지 시 WebSocket `runtime:log` 로 대시보드 알림
- REST API:
  - `POST /api/runtime/meta/analyze` — 병목 감지 + directive 생성
  - `GET /api/runtime/meta/status` — Self-Directive / A/B 테스트 현황
  - `POST /api/runtime/meta/approve` — directive 승인
  - `POST /api/runtime/meta/reject` — directive 거부
  - `POST /api/runtime/meta/ab-create` — A/B 테스트 baseline 생성
  - `POST /api/runtime/meta/ab-eval` — A/B 테스트 평가

### 5-6. 산출물

| 파일 | 용도 |
|---|---|
| `meta/self-directives.json` | 생성된 Self-Directive 목록 |
| `meta/ab-tests.json` | A/B 테스트 결과 |

---

## 구현 순서

| Phase | 내용 | 상태 |
|---|---|---|
| **Layer 1** | 데이터 파이프라인: feature 추출, parquet 저장 | IMPLEMENTED |
| **Layer 2** | RL 오케스트레이터: PPO 학습 + ONNX 추론 | IMPLEMENTED |
| **Layer 3** | 품질 예측 모델: MLP 학습 + 서빙 | IMPLEMENTED |
| **Layer 4** | 프롬프트 진화: 유전 알고리즘 + genome 선택 | IMPLEMENTED |
| **Layer 5** | 자기 개선: 병목 감지 + Self-Directive + A/B 테스트 | IMPLEMENTED |

---

## 기술 스택

| 영역 | 도구 |
|---|---|
| RL | stable-baselines3, gymnasium |
| DL | PyTorch |
| Feature Store | Parquet (pyarrow), DuckDB |
| 모델 서빙 | ONNX Runtime (Rust: ort crate) |
| 실험 추적 | MLflow (로컬) |
| 프롬프트 진화 | 자체 구현 (evolutionary) |

---

## 안전장치

1. **Human-in-the-loop**: 자기 수정 Directive는 CEO 승인 필수
2. **Sandbox**: 자기 코드 수정은 별도 branch에서만 실행
3. **Rollback**: 성과 하락 시 자동 git revert
