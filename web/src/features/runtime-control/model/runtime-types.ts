export type RuntimeTransitionEventSchema = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
  requiresUserApproval: boolean;
};

export type RuntimeEvent = {
  timestamp: string;
  level: string;
  stage: string;
  agent: string;
  workdir: string;
  workId: string;
  operatingMode: RuntimeOperatingMode;
  riskLevel: RuntimeRiskLevel;
  policyHash: string;
  title?: string;
  message: string;
  source?: string;
  // Backward compatibility: runtime snapshot events can omit structured transition fields.
  fromStage?: string;
  toStage?: string;
  transitionKey?: string;
  requiresUserApproval?: boolean;
  // Some runtime emitters still use snake_case keys.
  from_stage?: string;
  to_stage?: string;
  transition_key?: string;
  requires_user_approval?: boolean;
};

export type WorkTask = {
  workId: string;
  title: string;
  dod: string[];
  goal?: string;
  targetFiles?: string[];
  verificationCommands?: string[];
  nonGoals?: string[];
  assignee: string;
  status: string;
  directiveId?: string;
  riskLevel?: string;
  dueBy?: string;
  executionMode?: "solo" | "standard" | "full";
};

export type CycleReport = {
  workId: string;
  title: string;
  content: string;
  savedAt: string;
  hasReport: boolean;
  fileName: string;
  followUpSuggested?: boolean;
  followUpSummary?: string;
  followUpDirectiveDraft?: string;
  reportPhase?: string;
  reportPhaseMessage?: string;
  reportPhaseUpdatedAt?: string;
  /** Phase 50: REVIEW 달성도 0-100%. review-report.md의 계획 대비 달성도 테이블에서 파싱됨. */
  completionPct?: number;
};

export type EpisodeSummary = {
  workId: string;
  taskTitle: string;
  outcome: string;
  fileAccuracy: number | null;
  insightsCount: number;
  createdAt: string;
  executionMode?: "solo" | "standard" | "full";
};

export type AgentExperienceSummary = {
  agentId: string;
  episodeCount: number;
  avgFileAccuracy: number;
  successRate: number;
  experienceScore: number;
};

export type ExperienceStats = {
  totalEpisodes: number;
  avgFileAccuracy: number | null;
  recentAccuracyTrend: number[];
  topInsights: string[];
  recentEpisodes: EpisodeSummary[];
  topAgents: AgentExperienceSummary[];
  consecutiveFailures: number;
  mostFrequentFailureKind: string | null;
  successRateAll: number;
  successRate7d: number | null;
  totalFailures: number;
  healthScore: number;
  /** Phase 54: 최근 에피소드 REVIEW 달성률 평균 0-100 */
  avgReviewCompletionPct?: number;
  /** Phase R5: 평균 보정 계수 (1.0=정확, <1.0=과신, >1.0=과소평가) */
  avgCalibrationFactor?: number;
};

export type EpisodeDayItem = {
  date: string;
  successCount: number;
  failureCount: number;
  totalCount: number;
};

export type ExperienceTimeline = {
  workdir: string;
  days: number;
  items: EpisodeDayItem[];
};

export type NextDirectiveSuggestion = {
  workdir: string;
  hasSuggestion: boolean;
  suggestedNextDirective: string | null;
  reason: string | null;
  basedOnWorkId: string | null;
  generatedAt: string | null;
};

// Learning Engine
export type LearningExtractResponse = {
  success: boolean;
  message: string;
  summary?: Record<string, unknown>;
};

export type LearningStatsResponse = {
  hasLearningEngine: boolean;
  hasData: boolean;
  summary?: Record<string, unknown>;
  featuresSizeBytes?: number;
  rewardsSizeBytes?: number;
};

export type LearningTrainResponse = {
  success: boolean;
  message: string;
  modelPath?: string;
};

export type LearningPredictResponse = {
  recommendation: Record<string, unknown>;
  source?: string;
};

export type QualityPredictResponse = {
  prediction: {
    p_success: number;
    quality_score: number;
    failure_kind: string;
    failure_confidence: number;
    est_time_sec: number;
    risk_level: 'low' | 'medium' | 'high';
    recommendation: string;
    source?: string;
  };
};

// Layer 4: Prompt Evolution
export type EvoInitResponse = {
  status: string;
  generation: number;
  populationSize: number;
};

export type EvoSelectResponse = {
  genomeId: string;
  generation: number;
  genes: Record<string, string>;
  modifiers: Record<string, string>;
  fitness: number;
  episodeCount: number;
};

export type EvoEvolveResponse = {
  status: string;
  generation: number;
  prevBestFitness?: number;
  prevBestGenomeId?: string;
  newBestGenomeId?: string;
  elitePreserved?: number;
  populationSize?: number;
  message?: string;
};

export type EvoGenomeSummary = {
  genomeId: string;
  fitness: number;
  episodeCount: number;
  generation: number;
};

export type EvoStatusResponse = {
  initialized: boolean;
  generation: number;
  populationSize: number;
  totalAssignments?: number;
  bestGenomeId?: string;
  bestFitness?: number;
  avgFitness?: number;
  bestGenes?: Record<string, string>;
  genomes?: EvoGenomeSummary[];
};

// Layer 5: Meta-Learning (Self-Improvement Loop)
export type MetaBottleneck = {
  category: string;
  severity: 'critical' | 'warning' | 'info';
  title: string;
  description: string;
  evidence: Record<string, unknown>;
  suggestedAction: string;
};

export type MetaSelfDirective = {
  directiveId: string;
  title: string;
  hypothesis: string;
  targetArea: string;
  targetFiles: string[];
  dod: string[];
  verificationCommands: string[];
  priority: 'high' | 'medium' | 'low';
  sourceBottleneck: string;
  autoApproved: boolean;
  createdAt: string;
  status: 'pending_approval' | 'approved' | 'executed' | 'rejected';
};

export type MetaAnalyzeResponse = {
  bottleneckCount: number;
  bottlenecks: MetaBottleneck[];
  directiveCount: number;
  directives: MetaSelfDirective[];
};

export type MetaStatusResponse = {
  totalDirectives: number;
  pending: number;
  approved: number;
  executed: number;
  rejected: number;
  directives: MetaSelfDirective[];
  abTests: MetaABTestResult[];
};

export type MetaApproveResponse = {
  status: string;
  directiveId: string;
  directiveText?: string;
  title?: string;
  targetFiles?: string[];
  dod?: string[];
  verificationCommands?: string[];
};

export type MetaABTestResult = {
  testId: string;
  directiveId: string;
  status: string;
  baselineEpisodes: number;
  treatmentEpisodes: number;
  baselineSuccessRate: number;
  treatmentSuccessRate: number;
  improvement: number;
  verdict: 'merge' | 'rollback' | 'inconclusive' | '';
  reason: string;
};

export type MetaABResponse = {
  result: MetaABTestResult;
};

// Phase 33: Agent Heatmap
export type AgentHeatmapRow = {
  agentId: string;
  stageSuccessRates: Record<string, number>;
  stageTotalCounts: Record<string, number>;
};

export type AgentHeatmap = {
  workdir: string;
  rows: AgentHeatmapRow[];
  stages: string[];
};

// Phase 42: 사이클 완료율
export type CycleCompletionDayItem = {
  date: string;
  success: number;
  failure: number;
};

export type CycleCompletion = {
  workdir: string;
  totalCycles: number;
  successCount: number;
  failureCount: number;
  successRate: number;
  recentTrend: CycleCompletionDayItem[];
};

// Phase 49: CEO 지시 이력
export type DirectiveHistoryItem = {
  directiveId: string;
  instructionPreview: string;
  createdAt: string;
  episodeCount: number;
  successCount: number;
  failureCount: number;
  lastOutcome: string;
};

export type DirectiveHistory = {
  workdir: string;
  items: DirectiveHistoryItem[];
  total: number;
};

export type RuntimeSnapshot = {
  workdir: string | null;
  initialized: boolean;
  isRunning: boolean;
  runtimeState: Record<string, unknown> | null;
  liveState: Record<string, unknown> | null;
  events: RuntimeEvent[];
  stdout: string[];
  stderr: string[];
  tasks: WorkTask[];
};

export type RuntimeProviderItem = {
  provider: "claude" | "gemini" | "codex";
  binary: string;
  installed: boolean;
  creatable: boolean;
  reason?: string;
};

export type RuntimeProvidersResponse = {
  providers: RuntimeProviderItem[];
};

export type RuntimeAgentGuidelineRole = {
  roleName: string;
  orgLevel: "orchestrator" | "worker";
  sourcePath: string;
};

export type RuntimeAgentGuidelinesResponse = {
  workdir: string;
  docsRoot: string;
  orgLevels: Array<"orchestrator" | "worker">;
  roles: RuntimeAgentGuidelineRole[];
};

export type RuntimeApprovalRule = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
  requiredOrgLevels: Array<"orchestrator" | "worker">;
  requiresUserApproval: boolean;
};

export type RuntimeOperatingMode = "adaptive";
export type RuntimePriority = "low" | "medium" | "high";
export type RuntimeRiskLevel = "low" | "high" | "unknown";

export type RuntimeOrgChartNode = {
  agentId: string;
  displayName: string;
  agentType: "claude" | "gemini" | "codex";
  orgLevel: "orchestrator" | "worker";
  roleName: string;
  primaryGoal: string;
  groupId: string;
  teamId?: string | null;
  reportsTo: string | null;
  approvableTransitions: string[];
};

export type RuntimeOrgChartGroup = {
  groupId: string;
  groupName: string;
  rootAgentId: string;
  chiefAgentId?: string | null;
  workerAgentIds: string[];
  agentIds: string[];
};

export type RuntimeOrgChartResponse = {
  workdir: string;
  generatedAt: string;
  operatingMode: RuntimeOperatingMode;
  orgLevels: Array<"orchestrator" | "worker">;
  nodes: RuntimeOrgChartNode[];
  groups: RuntimeOrgChartGroup[];
  approvalRules: RuntimeApprovalRule[];
};

export type RuntimeApprovalValidateRequest = {
  workdir: string;
  workId: string;
  fromStage: string;
  toStage: string;
  approverAgentId: string;
  riskLevel?: RuntimeRiskLevel;
};

export type RuntimeAgentMessageRequest = {
  workdir: string;
  workId: string;
  fromAgent: string;
  toAgent: string;
  channel: "plan" | "work" | "review" | "risk";
  operatingMode: RuntimeOperatingMode;
  riskLevel: RuntimeRiskLevel;
  summary: string;
  requiredAction: string;
  requiredApprover: string;
  dueBy: string;
};

export type RuntimeAgentMessageResponse = {
  ok: boolean;
  requestId: string;
  message: string;
};

export type RuntimeApprovalValidateResult = {
  ok: boolean;
  allowed: boolean;
  transitionKey: string;
  operatingMode: RuntimeOperatingMode;
  requiredOrgLevels: Array<"orchestrator" | "worker">;
  requiresUserApproval: boolean;
  approver?: {
    agentId: string;
    displayName: string;
    orgLevel: "orchestrator" | "worker";
    roleName: string;
  };
  reason: string;
};

export type RuntimeUserApprovalRequest = {
  workdir: string;
  workId: string;
  transitionKey: string;
  approved: boolean;
  note?: string;
};

export type RuntimeUserApprovalAuth = {
  userId: string;
  token: string;
};

export type RuntimeUserApprovalResponse = {
  ok: boolean;
  requestId: string;
  transitionKey: string;
  message: string;
};

export type RuntimeMetricsResponse = {
  workdir: string;
  count: number;
  sourcePath: string;
  stageInputTokens: Array<{
    stage: string;
    samples: number;
    p50InputTokens: number;
    p95InputTokens: number;
    latestInputTokens: number;
  }>;
  stageTokenCalibration: Array<{
    stage: string;
    samples: number;
    p50Scale: number;
    p95Scale: number;
    latestScale: number;
    avgAbsErrorTokens: number;
  }>;
  contextWarnings: Array<{
    timestamp: string;
    stage: string;
    agent: string;
    reasonCodes: string[];
    reasons: string[];
  }>;
  memberScoreTuning?: RuntimeMemberScoreTuningSummary;
  events: Array<Record<string, unknown>>;
};

export type RuntimeMemberScorePolicy = {
  baseImplementationProfileBonus: number;
  backendMatchBonus: number;
  backendFallbackBonus: number;
  ragMatchBonus: number;
  ragFallbackBonus: number;
  frontendMatchBonus: number;
  frontendFallbackBonus: number;
  qualityMatchBonus: number;
  qualityFallbackBonus: number;
  highRiskBonus: number;
};

export type RuntimeMemberScorePolicyApplyRequest = {
  workdir: string;
  policy?: RuntimeMemberScorePolicy;
  approvalId?: string;
  force?: boolean;
};

export type RuntimeMemberScorePolicyApplyResponse = {
  ok: boolean;
  requestId: string;
  message: string;
  workdir: string;
  policyPath: string;
  applied: RuntimeMemberScorePolicy;
  before: RuntimeMemberScoreTuningSummary;
  after: RuntimeMemberScoreTuningSummary;
  recommendationDistanceBefore: number;
  recommendationDistanceAfter: number;
};

export type RuntimeMemberScorePolicyPreviewRequest = {
  workdir: string;
  policy?: RuntimeMemberScorePolicy;
};

export type RuntimeMemberScorePolicyPreviewResponse = {
  ok: boolean;
  requestId: string;
  message: string;
  workdir: string;
  current: RuntimeMemberScorePolicy;
  proposed: RuntimeMemberScorePolicy;
  before: RuntimeMemberScoreTuningSummary;
  projectedAfter: RuntimeMemberScoreTuningSummary;
  recommendationDistanceBefore: number;
  recommendationDistanceAfter: number;
  requiresApproval: boolean;
};

export type RuntimeMemberScorePolicyApproveRequest = {
  workdir: string;
  policy?: RuntimeMemberScorePolicy;
};

export type RuntimeMemberScorePolicyApproveResponse = {
  ok: boolean;
  requestId: string;
  message: string;
  workdir: string;
  approvalId: string;
  approvalExpiresAt: string;
  proposed: RuntimeMemberScorePolicy;
  before: RuntimeMemberScoreTuningSummary;
  projectedAfter: RuntimeMemberScoreTuningSummary;
  recommendationDistanceBefore: number;
  recommendationDistanceAfter: number;
};

export type RuntimeMemberScorePolicyRollbackRequest = {
  workdir: string;
  note?: string;
};

export type RuntimeMemberScorePolicyRollbackResponse = {
  ok: boolean;
  requestId: string;
  message: string;
  workdir: string;
  policyPath: string;
  rolledBackTo: RuntimeMemberScorePolicy;
  before: RuntimeMemberScoreTuningSummary;
  after: RuntimeMemberScoreTuningSummary;
  recommendationDistanceBefore: number;
  recommendationDistanceAfter: number;
};

export type RuntimeMemberScoreTuningSummary = {
  sampleCount: number;
  blockedRate: number;
  avgFileAccuracy: number;
  reworkRate: number;
  confidence: string;
  recommendationReason: string;
  current: RuntimeMemberScorePolicy;
  recommended: RuntimeMemberScorePolicy;
};

export type RuntimeOperatingModeResponse = {
  workdir: string;
  operatingMode: RuntimeOperatingMode;
  availableModes: RuntimeOperatingMode[];
  initialized: boolean;
  configPath: string;
};

export type RuntimeOperatingModeRequest = {
  workdir: string;
  operatingMode: RuntimeOperatingMode;
};

export type RuntimeDirectiveRequest = {
  workdir: string;
  instruction: string;
  priority: RuntimePriority;
  operatingMode: RuntimeOperatingMode;
  riskLevel: RuntimeRiskLevel;
  targetChiefs?: string[];
  dueBy?: string;
};

export type RuntimeDirectiveDraftRequest = {
  workdir: string;
  instruction: string;
  operatingMode?: RuntimeOperatingMode;
  riskLevel?: RuntimeRiskLevel;
};

export type RuntimeDirectiveDraftResponse = {
  ok: boolean;
  sourceInstruction: string;
  draftInstruction: string;
  goal?: string;
  targetFiles: string[];
  verificationCommands: string[];
  nonGoals: string[];
  previewSummary?: string;
  estimatedMinutes?: number;
  checklistItems?: string[];
  notices?: string[];
  /** Phase 18: 유사 에피소드 기반 예상 사이클 수 */
  estimatedCycles?: number;
  /** Phase 18: 유사 에피소드 수 */
  similarEpisodesCount?: number;
  /** Phase 18: 유사 에피소드 실패율 0~1 */
  similarFailureRate?: number;
};

export type RuntimeDirectiveResponse = {
  ok: boolean;
  directiveId: string;
  status: string;
  requestId: string;
  message: string;
  /** Phase 54: Present when the directive instruction is flagged as complex */
  complexityWarning?: string;
};

export type RuntimeScalingPolicy = {
  minMembers: number;
  maxMembers: number;
  targetThroughputPerMember: number;
  evaluationIntervalSec: number;
  cooldownSec: number;
};

export type RuntimeScalingPolicyResponse = {
  workdir: string;
  policy: RuntimeScalingPolicy;
};

export type RuntimeScalingPolicySaveResponse = {
  ok: boolean;
  requestId: string;
  message: string;
};

export type RuntimeScalingStatus = {
  workdir: string;
  chiefGroupId: string;
  queueDepth: number;
  inProgressWorkOrders: number;
  riskHighCount: number;
  workers: {
    desired: number;
    active: number;
    draining: number;
  };
  controllerState: "evaluate" | "drain" | "apply" | string;
  lastEvaluatedAt?: string;
};

export type RuntimeScalingDecision = {
  roleType: "orchestrator" | "worker" | string;
  action: "up" | "down" | "activate" | "deactivate" | string;
  delta: number;
  reason: string;
};

export type RuntimeScalingReconcileRequest = {
  workdir: string;
  chiefGroupId?: string;
  reason?: string;
};

export type RuntimeScalingReconcileResponse = {
  ok: boolean;
  requestId: string;
  state: "evaluate" | "drain" | "apply" | string;
  appliedDecisions: RuntimeScalingDecision[];
  status: RuntimeScalingStatus;
};

export type RuntimeDirectiveSocketPayload = {
  directiveId: string;
  status: string;
  eventType: string;
  message: string;
  workdir: string;
  timestamp: string;
};

export type RuntimeScalingSocketPayload = {
  workdir: string;
  chiefGroupId: string;
  state: "evaluate" | "drain" | "apply" | string;
  eventType: string;
  reason: string;
  timestamp: string;
  decisions: RuntimeScalingDecision[];
  status: RuntimeScalingStatus;
};

export type RuntimeSettings = {
  workdir: string | null;
  workdirs: string[];
  settingsPath: string;
  execution: RuntimeExecutionSettings;
};

export type RuntimeExecutionSettings = {
  cliTimeoutMs: number;
  baseBranch: string;
  directiveAutoApprove: boolean;
  codexExtraArgs: string;
  claudeExtraArgs: string;
  geminiExtraArgs: string;
  reasoningProvider?: string;
  reasoningModel?: string;
  reasoningThinkingBudget?: number;
};

export type RuntimeWorktreeItem = {
  key: string;
  path: string;
  branch?: string | null;
  head?: string | null;
};

export type RuntimeWorktreesResponse = {
  workdir: string;
  root: string;
  items: RuntimeWorktreeItem[];
};

export type RuntimeWorktreeDeleteResponse = {
  ok: boolean;
  message: string;
  removed: string[];
  failed: string[];
};

export type RuntimeSocketMessage =
  | {
      type: "runtime:connected" | "runtime:subscribed";
      payload: { workdir: string | null };
    }
  | {
      type: "runtime:snapshot";
      payload: RuntimeSnapshot;
    }
  | {
      type: "runtime:log";
      payload: {
        workdir: string;
        /** Phase 60: "progress" stream added for WORK stdout progress events */
        stream: "stdout" | "stderr" | "progress";
        line: string;
        /** Phase 60: present on progress stream events */
        workId?: string;
        timestamp: string;
      };
    }
  | {
      type: "runtime:agent_stream";
      payload: {
        workdir: string;
        agent: string;
        stream: "stdout" | "stderr" | "system";
        content: string;
        requestId: string;
        timestamp: string;
      };
    }
  | {
      type: "runtime:error";
      payload: { message: string };
    }
  | {
      type: "runtime:org_chart";
      payload: RuntimeOrgChartResponse;
    }
  | {
      type: "runtime:directive";
      payload: RuntimeDirectiveSocketPayload;
    }
  | {
      type: "runtime:scaling";
      payload: RuntimeScalingSocketPayload;
    };

// --- Team Templates ---

export type TeamTemplateAgentPreview = {
  displayName: string;
  orgLevel: string;
  agentType: string;
  roleName: string;
  domain?: string;
};

export type TeamTemplateSummary = {
  id: string;
  name: string;
  nameKo?: string;
  category: string;
  description: string;
  icon?: string;
  agentCount: number;
  agentsPreview: TeamTemplateAgentPreview[];
};

export type TeamTemplateListResponse = {
  templates: TeamTemplateSummary[];
};

export type TeamRecommendation = {
  templateId: string;
  templateName: string;
  templateNameKo?: string;
  reason: string;
  confidence: number;
};

export type TeamRecommendationResponse = {
  recommendations: TeamRecommendation[];
  projectLanguages: string[];
  autoComposedTeam?: AutoComposePreviewResponse;
};

// --- Auto-compose ---

export type AutoComposeAnalysis = {
  stackSummary: string;
  detectedLanguages: string[];
  detectedFrameworks: string[];
  hasTesting: boolean;
  isPolyglot: boolean;
};

export type AutoComposeAgentPreview = {
  displayName: string;
  type: string;
  orgLevel: string;
  roleName: string;
  domain: string;
  personaSummary: string;
  reason: string;
};

export type AutoComposePreviewResponse = {
  analysis: AutoComposeAnalysis;
  agents: AutoComposeAgentPreview[];
};

export type AutoComposeDeployResponse = {
  ok: boolean;
  analysis: AutoComposeAnalysis;
  createdAgents: Array<{
    agentId: string;
    displayName: string;
    orgLevel: string;
    roleName: string;
  }>;
  totalCreated: number;
};

export type GenerateTeamResponse = {
  ok: boolean;
  instruction: string;
  generatedTemplate: {
    id: string;
    name: string;
    nameKo?: string;
    category: string;
    description: string;
    icon?: string;
    agents: Array<{
      type: string;
      displayName: string;
      personaSummary: string;
      orgLevel: string;
      roleName: string;
      primaryGoal: string;
      domain?: string;
    }>;
  };
  message: string;
};

export type TeamTemplateDeployResponse = {
  ok: boolean;
  templateId: string;
  templateName: string;
  createdAgents: Array<{
    agentId: string;
    displayName: string;
    orgLevel: string;
    roleName: string;
  }>;
  totalCreated: number;
};
