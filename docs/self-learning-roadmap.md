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

## Layer 4: 프롬프트 진화 (Evolutionary Optimization)

프롬프트를 유전자로 취급하여, 성과 기반으로 자동 진화시킨다.

### 4-1. Prompt Genome

- sections: role_framing, constraint_style, context_position, plan_format, verification_emphasis, example_count
- fitness: 실제 사이클 review_score x 0.5 + success x 30 + file_accuracy x 20

### 4-2. 진화 전략

- Population: 10개 프롬프트 변형
- Selection: 상위 30% 보존 (elite)
- Crossover + Mutation: 다음 세대 생성
- 세대 전환: 10 에피소드마다

---

## Layer 5: 자기 개선 루프 (Meta-Learning)

시스템이 자기 자신의 병목을 감지하고 개선 Directive를 자동 생성한다.

### 5-1. 병목 감지

- 단계별 실패율 분석
- 에이전트별 성과 편차 감지
- 시계열 성과 추세 하락 감지

### 5-2. Self-Directive 생성

- 병목 → 가설 → 수정 대상 파일/함수 → Directive 텍스트 자동 생성
- CEO 승인 후 실행 (Human-in-the-loop)

### 5-3. A/B 테스트

- 변경 전/후 동일 Directive 5회 실행
- 성공률 70% 이상이면 merge, 아니면 rollback

---

## 구현 순서

| Phase | 기간 | 내용 | 의존성 |
|---|---|---|---|
| **Layer 1** | 1-2주 | 데이터 파이프라인: feature 추출, parquet 저장 | 없음 |
| **Layer 2** | 2-3주 | RL 오케스트레이터: PPO 학습 + ONNX 추론 | Layer 1 |
| **Layer 3** | 2-3주 | 품질 예측 모델: MLP 학습 + 서빙 | Layer 1 |
| **Layer 4** | 2-3주 | 프롬프트 진화: 유전 알고리즘 + A/B 테스트 | Layer 1, 3 |
| **Layer 5** | 3-4주 | 자기 개선: 병목 감지 + Self-Directive | Layer 1-4 |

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
4. **Budget cap**: 일일 토큰/API 비용 상한선
5. **Guardrail**: 수정 가능 파일 화이트리스트 (core 로직 보호)
