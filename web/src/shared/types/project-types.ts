// === Project ===

export interface Project {
  id: string;
  name: string;
  description: string | null;
  created_at: string; // ISO 8601
  updated_at: string;
  settings: ProjectSettings;
}

export interface ModelRoutingRule {
  preferred_model: string;
  fallback_model?: string;
}

export interface ShadowModeConfig {
  enabled: boolean;
  shadow_model_id: string;
  shadow_provider_config?: {
    endpoint?: string;
    api_key?: string;
  };
  sample_rate?: number;
}

export interface OpportunityScanConfig {
  enabled: boolean;
  interval_sec: number;
  include_runtime_events: boolean;
  include_shared_contexts: boolean;
  include_learning_insights: boolean;
}

export interface ProjectSettings {
  auto_approve_proposals: boolean;
  cross_department_sharing: boolean;
  notification_level: NotificationLevel;
  orchestrator: OrchestratorConfig;
  autonomy_level: AutonomyLevel;
  risk_score_threshold: number;
  model_routing?: Record<string, ModelRoutingRule>;
  auto_execution_policy?: AutoExecutionPolicy;
  auto_apply_recommendations?: boolean;
  optimizer_enabled?: boolean;
  shadow_mode?: ShadowModeConfig;
  auto_apply_learning_feedback?: boolean;
  escalation_policy?: EscalationPolicy;
  opportunity_scan?: OpportunityScanConfig;
}

export interface AutoExecutionPolicy {
  max_auto_risk: number;
  allowed_categories: string[];
}

/** 0=Manual, 1=Result-only approval, 2=Threshold, 3=Auto-with-review, 4=Full-auto */
export type AutonomyLevel = 0 | 1 | 2 | 3 | 4;

export interface OrchestratorConfig {
  enabled: boolean;
  agent_type: AgentType;
  model_override: string | null;
}

export type NotificationLevel = "all" | "important" | "critical" | "none";

// === Department ===

export interface Department {
  id: string;
  project_id: string;
  name: string;
  description: string | null;
  category: DepartmentCategory;
  workdir: string;
  created_at: string;
  updated_at: string;
  settings: DepartmentSettings;
}

export type DepartmentCategory =
  | "backend"
  | "frontend"
  | "mobile"
  | "ml"
  | "devops"
  | "qa"
  | "finance"
  | "business"
  | "design"
  | "marketing"
  | "legal"
  | "hr"
  | { custom: string };

export interface DepartmentSettings {
  tech_stack: string[];
  rag_enabled: boolean;
  max_agents: number;
  execution_timeout_sec: number;
  enable_code_search?: boolean;
  domain_config?: DomainConfig;
}

// === Domain Configuration (E-3) ===

export interface DomainConfig {
  domain_type: string;
  tool_definitions: ToolDefinition[];
  persona_templates: PersonaTemplate[];
  safety_policy: SafetyPolicy;
  knowledge_domains: string[];
  system_prompt_addendum?: string;
}

export interface ToolDefinition {
  name: string;
  description: string;
  parameters?: Record<string, unknown>;
  requires_confirmation: boolean;
  risk_level: number;
}

export interface PersonaTemplate {
  name: string;
  role_description: string;
  capabilities: string[];
  default_system_prompt?: string;
}

export interface SafetyPolicy {
  max_auto_risk: number;
  allow_network_access: boolean;
  allow_external_writes: boolean;
  review_required_categories: string[];
  max_cost_per_task_usd?: number;
}

// === Escalation Policy (E-1) ===

export interface EscalationPolicy {
  enabled: boolean;
  max_retries_before_escalation: number;
  escalation_model_tier?: string;
  cross_department_escalation: boolean;
  target_department_id?: string;
}

// === Circuit Breaker (E-1) ===

export type CircuitState = 'closed' | 'open' | 'half_open';

export interface CircuitBreakerStatus {
  provider_name: string;
  consecutive_failures: number;
  is_circuit_open: boolean;
  state: CircuitState;
  disabled_until?: string;
  reopen_count: number;
}

// === Agent ===

export interface Agent {
  id: string;
  department_id: string;
  project_id: string;
  name: string;
  agent_type: AgentType;
  role: AgentRole;
  model_override: string | null;
  is_active: boolean;
  created_at: string;
  settings: AgentSettings;
}

export type AgentType = "claude" | "codex" | "gemini";

export interface AgentRole {
  name: string;
  description: string;
  capabilities: string[];
}

export interface AgentSettings {
  extra_cli_args: string | null;
  custom_system_prompt: string | null;
  auto_execute: boolean;
  max_concurrent_tasks: number;
}

// === Proposal ===

export interface Proposal {
  id: string;
  project_id: string;
  source_department_id: string;
  source_agent_id: string;
  target_department_ids: string[];
  title: string;
  description: string;
  reason: string;
  estimated_impact: Impact;
  proposal_kind?: ProposalKind;
  category?: ProposalCategory;
  origin?: ProposalOrigin;
  confidence_score?: number;
  risk_score?: number;
  estimated_effort?: EstimatedEffort;
  source_signals?: OpportunitySignal[];
  execution_plan_summary?: string | null;
  suggested_task_count?: number;
  requires_user_review?: boolean;
  cli_enriched?: boolean;
  fingerprint?: string;
  status: ProposalStatus;
  user_comment: string | null;
  created_at: string;
  reviewed_at: string | null;
}

export type ProposalKind = "task" | "epic";

export type ProposalCategory =
  | "general"
  | "bugfix"
  | "test_gap"
  | "refactor"
  | "docs"
  | "dependency"
  | "performance"
  | "reliability"
  | "cross_dept_follow_up"
  | "product_improvement"
  | "ops_optimization";

export type ProposalOrigin =
  | "manual"
  | "patrol"
  | "task_failure"
  | "task_completion"
  | "shared_context"
  | "runtime_monitoring"
  | "learning_insight"
  | "user_exploration";

export type EstimatedEffort = "small" | "medium" | "large";

export interface OpportunitySignal {
  signal_type: string;
  severity: Impact;
  summary: string;
  origin: ProposalOrigin;
  suggested_category: ProposalCategory;
  metric_value?: number | null;
  threshold?: number | null;
  related_department_id?: string | null;
  related_task_id?: string | null;
  related_proposal_id?: string | null;
}

export type ProposalStatus =
  | "pending"
  | "approved"
  | "rejected"
  | "in_progress"
  | "completed"
  | "failed";

export type Impact = "low" | "medium" | "high" | "critical";

// === Task ===

export type TaskPriority = "low" | "normal" | "high" | "critical";

export interface Task {
  id: string;
  project_id: string;
  department_id: string;
  proposal_id: string | null;
  assigned_agent_id: string;
  title: string;
  description: string;
  status: TaskStatus;
  priority: TaskPriority;
  result: TaskResult | null;
  created_at: string;
  started_at: string | null;
  completed_at: string | null;
  retry_count: number;
  max_retries: number;
  retry_context: RetryContext | null;
  interactions?: InteractionRecord[];
  continuation_count?: number;
  tags?: string[];
  category?: string;
  depends_on?: string[];
  blocked_reason?: string;
  blocked_at?: string;
  block_timeout_minutes?: number;
}

export interface RetryContext {
  previous_error: string;
  previous_files_changed: string[];
  attempt: number;
  max_attempts: number;
  retry_strategy?: RetryStrategy;
}

export interface RetryStrategy {
  approach_hint: string;
  suggest_model_change: boolean;
  relevant_insights: string[];
}

export interface InteractionRecord {
  question: string;
  options?: string[];
  response: string | null;
  agent_output_before_question: string;
  asked_at: string;
  responded_at: string | null;
  auto_resolved?: boolean;
}

export type TaskStatus =
  | "queued"
  | "running"
  | "waiting_for_input"
  | "blocked"
  | "completed"
  | "failed"
  | "cancelled";

export interface TaskResult {
  summary: string;
  files_changed: string[];
  stdout_excerpt: string | null;
  duration_sec: number;
}

// === Enriched Task (for Kanban) ===

export interface EnrichedTask extends Task {
  department_name: string;
  agent_name: string;
}

// === SharedContext ===

export interface SharedContext {
  id: string;
  project_id: string;
  source_department_id: string;
  context_type: ContextType;
  title: string;
  content: string;
  relevant_files: string[];
  created_at: string;
  consumed_by: string[];
}

export type ContextType =
  | "api_change"
  | "schema_change"
  | "dependency_update"
  | "design_change"
  | "business_rule"
  | "announcement"
  | { custom: string };

// === Comms ===

export interface CommsMessage {
  id: string;
  message_type: "share" | "propose" | "suggest";
  direction: "outgoing" | "incoming";
  targets: string[];
  impact: "low" | "medium" | "high";
  title: string;
  content: string;
  source_department: string;
}

// === API Request/Response types ===

export interface CreateProjectRequest {
  name: string;
  description?: string;
  settings?: Partial<ProjectSettings>;
}

export interface ProjectResponse {
  project: Project;
  stats: ProjectStats;
}

export interface ProjectStats {
  department_count: number;
  agent_count: number;
  active_tasks: number;
  pending_proposals: number;
}

export interface ProjectListResponse {
  projects: ProjectSummary[];
}

export interface ProjectSummary {
  id: string;
  name: string;
  department_count: number;
  agent_count: number;
  active_tasks: number;
  pending_proposals: number;
  updated_at: string;
}

export interface CreateDepartmentRequest {
  name: string;
  category: DepartmentCategory;
  workdir: string;
  description?: string;
  settings?: Partial<DepartmentSettings>;
}

export interface CreateAgentRequest {
  name: string;
  agent_type: AgentType;
  role: AgentRole;
  model_override?: string;
  settings?: Partial<AgentSettings>;
}

export interface CreateTaskRequest {
  title: string;
  description: string;
  assigned_agent_id: string;
  priority?: TaskPriority;
  max_retries?: number;
  tags?: string[];
  category?: string;
  depends_on?: string[];
}

export interface ApproveProposalRequest {
  comment?: string;
}

export interface DashboardSummary {
  project: { id: string; name: string; settings?: ProjectSettings };
  departments: DepartmentOverview[];
  pending_proposals: number;
  active_tasks: number;
  completed_tasks_today: number;
  total_tasks?: number;
  failed_tasks?: number;
  total_agents?: number;
  working_agents?: number;
  success_rate?: number;
  department_analytics?: DepartmentAnalytics[];
  opportunity_scan_status?: OpportunityScanStatus;
}

export interface OpportunityScanStatus {
  project_id: string;
  last_scanned_at?: string | null;
  last_scan_candidates: number;
  last_scan_created: number;
}

export interface DepartmentAnalytics {
  department_id: string;
  department_name: string;
  total_tasks: number;
  completed: number;
  failed: number;
  success_rate: number;
  avg_duration_sec: number;
}

export interface DepartmentOverview {
  id: string;
  name: string;
  category: DepartmentCategory;
  agents: AgentOverview[];
  recent_activity: ActivityItem[];
}

export interface AgentOverview {
  id: string;
  name: string;
  agent_type: AgentType;
  status: "idle" | "working" | "error";
  current_task: string | null;
  tasks_completed_today: number;
}

export interface ActivityItem {
  type:
    | "task_completed"
    | "task_started"
    | "task_failed"
    | "proposal_created"
    | "context_shared";
  title: string;
  agent: string | null;
  department: string;
  at: string;
}

// === Learning / Episode ===

export interface Episode {
  id: string;
  project_id: string;
  department_id: string;
  agent_id: string;
  task_id: string;
  task_title: string;
  outcome: EpisodeOutcome;
  files_changed: string[];
  duration_sec: number;
  created_at: string;
  insights: string[];
  trajectory?: TrajectoryEvent[];
  patch_accepted?: boolean;
  feedback_reason?: string;
  reviewer_decision?: "approved" | "rejected" | "needs_revision";
  task_category?: string;
}

export interface TrajectoryEvent {
  event_type: "file_read" | "file_write" | "command_execute" | "thinking" | "question" | "response";
  detail: string;
  timestamp: string;
}

export type EpisodeOutcome =
  | { status: "success"; summary: string }
  | { status: "failed"; reason: string };

export interface AgentMemory {
  agent_id: string;
  project_id: string;
  department_id: string;
  conventions: Convention[];
  familiar_files: string[];
  task_summaries: TaskMemorySummary[];
  preferred_approaches: string[];
  total_completed: number;
  total_failed: number;
  updated_at: string | null;
}

export interface Convention {
  pattern: string;
  description: string;
  frequency: number;
}

export interface TaskMemorySummary {
  task_title: string;
  outcome: string;
  files_changed: string[];
  completed_at: string;
}

export interface LearningInsight {
  id: string;
  project_id: string;
  department_id: string;
  insight_type:
    | "failure_pattern"
    | "success_pattern"
    | "file_hotspot"
    | "duration_anomaly"
    | "cross_department_correlation";
  description: string;
  evidence_count: number;
  created_at: string;
}

export interface LearningStats {
  total_episodes: number;
  successes: number;
  failures: number;
  success_rate: number;
  avg_duration_sec: number;
  insights_count: number;
}

// === Direction Graph ===

export type GraphNodeType = "project" | "department" | "agent";
export type TrendDirection = "up" | "stable" | "down";
export type GraphEdgeType = "hierarchy" | "context_sharing" | "task_flow";
export type PredictionImpact = "high" | "medium" | "low";

export interface NodeAssessment {
  health_score: number;
  velocity: number;
  trend: TrendDirection;
  strengths: string[];
  risks: string[];
  success_rate: number;
  total_completed: number;
  total_failed: number;
}

export interface GraphNode {
  id: string;
  label: string;
  node_type: GraphNodeType;
  assessment: NodeAssessment;
  metadata: Record<string, string>;
}

export interface GraphEdge {
  id: string;
  source: string;
  target: string;
  edge_type: GraphEdgeType;
  weight: number;
  label: string | null;
}

export interface ExpansionPrediction {
  direction: string;
  confidence: number;
  reasoning: string;
  impact: PredictionImpact;
  suggested_category: DepartmentCategory | null;
  estimated_agents_needed: number;
}

export interface ProjectDirectionGraph {
  project_id: string;
  project_name: string;
  nodes: GraphNode[];
  edges: GraphEdge[];
  predictions: ExpansionPrediction[];
  overall_assessment: NodeAssessment;
  computed_at: string;
}

// === Patrol ===

export interface PatrolSuggestion {
  title: string;
  description: string;
  estimated_impact: Impact;
  suggestion_type: string;
}

export interface PatrolResult {
  suggestions_count: number;
  proposals_created: number;
}

export interface OpportunityScanResponse {
  candidates_detected: number;
  proposals_created: number;
  opportunities: Proposal[];
  signals: OpportunitySignal[];
  scan_status: OpportunityScanStatus;
}

// === Integration (Plugin System) ===

export type IntegrationKind =
  | "github"
  | "gitlab"
  | "slack"
  | "jira"
  | "linear"
  | "discord"
  | string;

export type IntegrationStatus = "installed" | "active" | "paused" | "error";

export interface Integration {
  id: string;
  project_id: string;
  kind: IntegrationKind;
  display_name: string;
  status: IntegrationStatus;
  config: Record<string, unknown>;
  error_message: string | null;
  installed_at: string;
  updated_at: string;
}

export interface IntegrationCatalogEntry {
  kind: IntegrationKind;
  display_name: string;
  description: string;
  icon: string;
  config_schema: Record<string, unknown>;
}

// === Webhook ===

export interface WebhookPayload {
  source: string;
  event_type: string;
  payload: Record<string, unknown>;
}

// === WebSocket Events ===

export type WsEvent =
  | {
      type: "agent:status_changed";
      department_id: string;
      agent_id: string;
      status: "idle" | "working" | "error";
    }
  | {
      type: "task:started";
      projectId: string;
      departmentId: string;
      taskId: string;
      agentId: string;
      title?: string;
    }
  | { type: "task:progress"; taskId: string; percent: number; message: string }
  | { type: "task:completed"; projectId: string; departmentId: string; taskId: string; agentId: string; result: TaskResult }
  | { type: "task:failed"; projectId: string; departmentId: string; taskId: string; agentId: string; error: string }
  | { type: "task:cancelled"; projectId: string; departmentId: string; taskId: string }
  | {
      type: "task:retrying";
      projectId: string;
      departmentId: string;
      taskId: string;
      retryCount: number;
      maxRetries: number;
      nextRetryMs: number;
      previousError: string;
    }
  | { type: "proposal:created"; proposal: Proposal }
  | { type: "opportunity:detected"; proposal: Proposal; signals: OpportunitySignal[] }
  | { type: "context:shared"; context: SharedContext }
  | {
      type: "execution:started";
      projectId: string;
      departments: number;
      queuedTasks: number;
    }
  | {
      type: "agent:stdout";
      projectId: string;
      departmentId: string;
      taskId: string;
      agentId: string;
      line: string;
    }
  | {
      type: "agent:stderr";
      projectId: string;
      departmentId: string;
      taskId: string;
      agentId: string;
      line: string;
    }
  | {
      type: "task:activity";
      projectId: string;
      departmentId: string;
      taskId: string;
      agentId: string;
      agentName: string;
      activity: "file" | "action" | "thinking";
      message: string;
    }
  | {
      type: "chat:response";
      projectId: string;
      message: string;
      summary: string;
      tasksCreated: number;
    }
  | { type: "department:paused"; projectId: string; departmentId: string }
  | { type: "department:resumed"; projectId: string; departmentId: string }
  | {
      type: "impact:detected";
      projectId: string;
      sourceDepartmentId: string;
      description: string;
      affectedFiles: string[];
    }
  | {
      type: "task:waiting_for_input";
      projectId: string;
      departmentId: string;
      taskId: string;
      agentId: string;
      question: string;
      options?: string[];
    }
  | {
      type: "task:resumed";
      projectId: string;
      departmentId: string;
      taskId: string;
      continuationCount: number;
    }
  | {
      type: "task:auto_resolved";
      projectId: string;
      departmentId: string;
      taskId: string;
      agentId: string;
      question: string;
      autoResponse: string;
      autonomyLevel: number;
    }
  | {
      type: "task:blocked";
      projectId: string;
      departmentId: string;
      taskId: string;
      reason?: string;
    }
  | {
      type: "task:unblocked";
      projectId: string;
      departmentId: string;
      taskId: string;
    }
  | {
      type: "learning:routing_feedback_applied";
      projectId: string;
      suggestions: number;
    }
  | {
      type: "alert:new";
      projectId: string;
      alertId: string;
      alertType: string;
      severity: string;
      title: string;
    }
  | {
      type: "task:timeout";
      projectId: string;
      departmentId: string;
      taskId: string;
    }
  | {
      type: "deadlock:detected";
      projectId: string;
      cycles: string[][];
    }
  | {
      type: "provider:circuit_open";
      projectId: string;
      providerName: string;
    }
  | {
      type: "provider:circuit_closed";
      projectId: string;
      providerName: string;
    }
  | {
      type: "suggestion:new";
      projectId: string;
      suggestion: Suggestion;
    }
  | {
      type: "suggestion:auto_executed";
      projectId: string;
      suggestionId: string;
      action: string;
    };

// === Suggestion ===

export type SuggestionSource = 'anomaly_detection' | 'performance_analysis' | 'learning_insight' | 'stale_task' | 'health_check' | 'patrol_scan';
export type SuggestionPriority = 'critical' | 'high' | 'medium' | 'low';
export type SuggestionStatus = 'pending' | 'accepted' | 'dismissed' | 'expired' | 'auto_executed';
export type SuggestedAction = 'create_task' | 'change_routing' | 'run_patrol' | 'review_config' | 'investigate_agent';

export interface Suggestion {
  id: string;
  project_id: string;
  source: SuggestionSource;
  category: string;
  title: string;
  description: string;
  priority: SuggestionPriority;
  suggested_action: SuggestedAction;
  action_payload: Record<string, unknown>;
  status: SuggestionStatus;
  dedup_key: string;
  department_id?: string;
  agent_id?: string;
  created_at: string;
  resolved_at?: string;
  executed_at?: string;
  execution_result?: string;
  auto_executed: boolean;
  confidence?: number;
  dismiss_reason?: string;
}

export interface SuggestionStats {
  total: number;
  pending: number;
  accepted: number;
  dismissed: number;
  auto_executed: number;
  expired: number;
  acceptance_rate: number;
  auto_execution_rate: number;
  by_source: Record<string, number>;
  by_priority: Record<string, number>;
  avg_confidence: number;
  avg_improvement_pct: number;
  impact_measured_count: number;
}

export interface SuggestionImpact {
  suggestion_id: string;
  project_id: string;
  action: SuggestedAction;
  before_metrics: Record<string, unknown>;
  after_metrics: Record<string, unknown>;
  measured_at: string;
  improvement_pct: number;
}

// === Timeline ===

export type TimelineEventType =
  | "task_created"
  | "task_queued"
  | "task_blocked"
  | "task_unblocked"
  | "task_started"
  | "question_asked"
  | "question_answered"
  | "question_auto_resolved"
  | "task_completed"
  | "task_failed"
  | "task_cancelled"
  | "retry_started";

export interface TimelineEvent {
  event_type: TimelineEventType;
  timestamp: string;
  detail: string;
  metadata?: Record<string, unknown>;
}

// === Agent Profile ===

export interface AgentProfile {
  agent_id: string;
  department_id: string;
  project_id: string;
  success_rate_by_category: Record<string, number>;
  avg_duration_by_category: Record<string, number>;
  total_tasks_by_category: Record<string, number>;
  strengths: string[];
  weaknesses: string[];
  overall_success_rate: number;
  updated_at: string | null;
}

// === Routing Feedback ===

export interface RoutingFeedback {
  project_id: string;
  computed_at: string;
  model_performance: ModelPerformanceEntry[];
  suggestions: RoutingSuggestion[];
  episode_count: number;
}

export interface ModelPerformanceEntry {
  model_id: string;
  category: string;
  success_rate: number;
  avg_quality: number;
  avg_duration_sec: number;
  task_count: number;
}

export interface RoutingSuggestion {
  category: string;
  current_model: string;
  suggested_model: string;
  reason: string;
  confidence: number;
  evidence_tasks: number;
}

// === Alerts ===

export type AlertSeverity = "info" | "warning" | "critical";
export type AlertType =
  | "failure_rate_spike"
  | "duration_anomaly"
  | "budget_burn_rate"
  | "agent_degradation";

export interface ProjectAlert {
  id: string;
  project_id: string;
  alert_type: AlertType;
  severity: AlertSeverity;
  title: string;
  description: string;
  department_id: string | null;
  agent_id: string | null;
  created_at: string;
  acknowledged: boolean;
  acknowledged_at: string | null;
}

// === Workflow Templates ===

export interface WorkflowTemplate {
  id: string;
  project_id: string;
  name: string;
  description: string;
  steps: TemplateStep[];
  created_at: string;
  updated_at: string;
  variables: string[];
}

export interface TemplateStep {
  title_pattern: string;
  description_pattern: string;
  department_id: string;
  category: string | null;
  priority: TaskPriority;
  depends_on_step: number | null;
}

export interface CreateWorkflowTemplateRequest {
  name: string;
  description: string;
  steps: {
    title_pattern: string;
    description_pattern: string;
    department_id: string;
    category?: string;
    priority?: TaskPriority;
    depends_on_step?: number;
  }[];
}

export interface ExecuteWorkflowRequest {
  variables: Record<string, string>;
}

// === Health Reports ===

export interface HealthReport {
  id: string;
  project_id: string;
  generated_at: string;
  metrics: OverallMetrics;
  trends: TrendComparison;
  top_agents: AgentRanking[];
  problematic_categories: CategoryIssue[];
  active_alerts_count: number;
  recommendations: string[];
}

export interface OverallMetrics {
  total_tasks: number;
  completed: number;
  failed: number;
  success_rate: number;
  avg_duration_sec: number;
  total_agents: number;
  total_departments: number;
}

export interface TrendComparison {
  current_period_tasks: number;
  previous_period_tasks: number;
  current_success_rate: number;
  previous_success_rate: number;
  current_avg_duration: number;
  previous_avg_duration: number;
  tasks_direction: "up" | "stable" | "down";
  success_direction: "up" | "stable" | "down";
  duration_direction: "up" | "stable" | "down";
}

export interface AgentRanking {
  agent_id: string;
  department_id: string;
  success_rate: number;
  total_tasks: number;
}

export interface CategoryIssue {
  category: string;
  success_rate: number;
  avg_duration_sec: number;
  task_count: number;
  issue: string;
}

// === Agent Workload (D-12) ===

export interface AgentWorkloadEntry {
  agent_id: string;
  agent_name: string;
  is_busy: boolean;
  queue_depth: number;
  success_rate: number;
}

export interface DepartmentWorkloadResponse {
  agents: AgentWorkloadEntry[];
}

// === Deadlock Detection (D-12) ===

export interface DeadlockReport {
  cycles: string[][];
  timed_out: string[];
}

// === Circuit Breaker (D-12) — updated with Half-Open state in E-1 ===
// (Consolidated into the CircuitBreakerStatus at the top of this file)
