// === Project ===

export interface Project {
  id: string;
  name: string;
  description: string | null;
  created_at: string; // ISO 8601
  updated_at: string;
  settings: ProjectSettings;
}

export interface ProjectSettings {
  auto_approve_proposals: boolean;
  cross_department_sharing: boolean;
  notification_level: NotificationLevel;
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
  status: ProposalStatus;
  user_comment: string | null;
  created_at: string;
  reviewed_at: string | null;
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

export interface Task {
  id: string;
  project_id: string;
  department_id: string;
  proposal_id: string | null;
  assigned_agent_id: string;
  title: string;
  description: string;
  status: TaskStatus;
  result: TaskResult | null;
  created_at: string;
  started_at: string | null;
  completed_at: string | null;
}

export type TaskStatus =
  | "queued"
  | "running"
  | "completed"
  | "failed"
  | "cancelled";

export interface TaskResult {
  summary: string;
  files_changed: string[];
  stdout_excerpt: string | null;
  duration_sec: number;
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

// === API Request/Response types ===

export interface CreateProjectRequest {
  name: string;
  description?: string;
  settings?: Partial<ProjectSettings>;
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
}

export interface ApproveProposalRequest {
  comment?: string;
}

export interface DashboardSummary {
  project: { id: string; name: string };
  departments: DepartmentOverview[];
  pending_proposals: number;
  active_tasks: number;
  completed_tasks_today: number;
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
      task_id: string;
      department_id: string;
      agent_id: string;
    }
  | { type: "task:progress"; task_id: string; percent: number; message: string }
  | { type: "task:completed"; task_id: string; result: TaskResult }
  | { type: "task:failed"; task_id: string; error: string }
  | { type: "proposal:created"; proposal: Proposal }
  | { type: "context:shared"; context: SharedContext }
  | {
      type: "agent:stdout";
      task_id: string;
      agent_id: string;
      line: string;
    };
