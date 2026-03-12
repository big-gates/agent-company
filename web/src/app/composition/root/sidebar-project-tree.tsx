import { useCallback, useState } from "react";
import { useNavigate, useLocation } from "react-router-dom";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";

import {
  listProjects,
  listDepartments,
  listAgents,
  deleteProject,
  deleteDepartment,
  deleteAgent,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  Agent,
  Department,
  ProjectSummary,
} from "@/shared/types/project-types";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function extractDirName(path: string) {
  const normalized = path.replace(/\\/g, "/").replace(/\/+$/, "");
  const segments = normalized.split("/").filter(Boolean);
  return segments[segments.length - 1] ?? path;
}

const CATEGORY_ICON: Record<string, string> = {
  backend: "B",
  frontend: "F",
  mobile: "M",
  ml: "ML",
  devops: "D",
  qa: "QA",
  design: "Ds",
  finance: "Fi",
  business: "Bz",
  marketing: "Mk",
  legal: "Lg",
  hr: "HR",
};

function categoryBadge(category: string): string {
  if (typeof category === "object" && category !== null) {
    return "C";
  }
  return CATEGORY_ICON[category] ?? "C";
}

const AGENT_TYPE_LABEL: Record<string, string> = {
  claude: "CL",
  codex: "CO",
  gemini: "GE",
};

// ---------------------------------------------------------------------------
// Agent leaf node
// ---------------------------------------------------------------------------

interface AgentNodeProps {
  agent: Agent;
  projectId: string;
  deptId: string;
  isActive: boolean;
  onClick: () => void;
}

function AgentNode({ agent, projectId, deptId, isActive, onClick }: AgentNodeProps) {
  const queryClient = useQueryClient();

  const mutation = useMutation({
    mutationFn: () => deleteAgent(projectId, deptId, agent.id),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.agents.all(projectId, deptId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
    },
  });

  function handleDelete(e: React.MouseEvent) {
    e.stopPropagation();
    if (!window.confirm(`Delete agent "${agent.name}"?`)) return;
    mutation.mutate();
  }

  return (
    <div className={`tree-leaf${isActive ? " active" : ""}`}>
      <button
        type="button"
        className="tree-leaf-btn"
        onClick={onClick}
        title={`${agent.name} (${agent.agent_type})`}
      >
        <span className="tree-indent" />
        <span className="tree-icon agent-type-badge">
          {AGENT_TYPE_LABEL[agent.agent_type] ?? "?"}
        </span>
        <span className="tree-label">{agent.name}</span>
        {!agent.is_active && <span className="tree-tag muted">off</span>}
      </button>
      <button
        type="button"
        className="tree-delete-btn"
        onClick={handleDelete}
        disabled={mutation.isPending}
        title="Delete agent"
      >
        {mutation.isPending ? "..." : "x"}
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Department branch node (lazy-loads agents)
// ---------------------------------------------------------------------------

interface DepartmentBranchProps {
  projectId: string;
  department: Department;
  isActive: boolean;
  onNavigate: (path: string) => void;
  onCloseMobile: () => void;
}

function DepartmentBranch({
  projectId,
  department,
  isActive,
  onNavigate,
  onCloseMobile,
}: DepartmentBranchProps) {
  const [expanded, setExpanded] = useState(false);
  const location = useLocation();
  const queryClient = useQueryClient();

  const agentsQuery = useQuery({
    queryKey: projectQueryKeys.agents.all(projectId, department.id),
    queryFn: () => listAgents(projectId, department.id),
    enabled: expanded,
    staleTime: 60_000,
  });

  const deleteMutation = useMutation({
    mutationFn: () => deleteDepartment(projectId, department.id),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.all(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
    },
  });

  function handleDelete(e: React.MouseEvent) {
    e.stopPropagation();
    if (!window.confirm(`Delete department "${department.name}"? All agents and tasks will be lost.`)) return;
    deleteMutation.mutate();
  }

  const agents: Agent[] = agentsQuery.data ?? [];
  const deptPath = `/projects/${encodeURIComponent(projectId)}/departments/${encodeURIComponent(department.id)}`;
  const categoryStr =
    typeof department.category === "string"
      ? department.category
      : (department.category as { custom: string }).custom;

  return (
    <div className="tree-branch">
      <div className={`tree-row${isActive ? " active" : ""}`}>
        <button
          type="button"
          className="tree-toggle"
          onClick={() => setExpanded((prev) => !prev)}
          aria-label={expanded ? "접기" : "펼치기"}
        >
          <span className={`tree-chevron${expanded ? " open" : ""}`} />
        </button>
        <button
          type="button"
          className="tree-row-label"
          onClick={() => {
            onNavigate(deptPath);
            onCloseMobile();
          }}
        >
          <span className="tree-icon dept-badge">{categoryBadge(categoryStr)}</span>
          <span className="tree-label">{department.name}</span>
        </button>
        <button
          type="button"
          className="tree-delete-btn"
          onClick={handleDelete}
          disabled={deleteMutation.isPending}
          title="Delete department"
        >
          {deleteMutation.isPending ? "..." : "x"}
        </button>
      </div>

      {/* Workdir display */}
      {department.workdir && (
        <div className="tree-meta-row" title={department.workdir}>
          <span className="tree-indent" />
          <span className="tree-meta-icon">dir</span>
          <span className="tree-meta-text">{extractDirName(department.workdir)}</span>
        </div>
      )}

      {expanded && (
        <div className="tree-children">
          {agentsQuery.isPending && (
            <span className="tree-loading">Loading...</span>
          )}
          {agents.map((agent) => (
            <AgentNode
              key={agent.id}
              agent={agent}
              projectId={projectId}
              deptId={department.id}
              isActive={location.pathname.includes(agent.id)}
              onClick={() => {
                onNavigate(deptPath);
                onCloseMobile();
              }}
            />
          ))}
          {!agentsQuery.isPending && agents.length === 0 && (
            <span className="tree-empty">No agents</span>
          )}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Project branch node (lazy-loads departments)
// ---------------------------------------------------------------------------

interface ProjectBranchProps {
  project: ProjectSummary;
  onNavigate: (path: string) => void;
  onCloseMobile: () => void;
}

function ProjectBranch({ project, onNavigate, onCloseMobile }: ProjectBranchProps) {
  const [expanded, setExpanded] = useState(false);
  const location = useLocation();
  const queryClient = useQueryClient();
  const projectPath = `/projects/${encodeURIComponent(project.id)}`;
  const isActive = location.pathname === projectPath;

  const deptsQuery = useQuery({
    queryKey: projectQueryKeys.departments.all(project.id),
    queryFn: () => listDepartments(project.id),
    enabled: expanded,
    staleTime: 60_000,
  });

  const deleteMutation = useMutation({
    mutationFn: () => deleteProject(project.id),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
    },
  });

  function handleDelete(e: React.MouseEvent) {
    e.stopPropagation();
    if (!window.confirm(`Delete project "${project.name}"? This cannot be undone.`)) return;
    deleteMutation.mutate();
  }

  const departments: Department[] = deptsQuery.data ?? [];

  return (
    <div className="tree-branch project-branch">
      <div className={`tree-row project-row${isActive ? " active" : ""}`}>
        <button
          type="button"
          className="tree-toggle"
          onClick={() => setExpanded((prev) => !prev)}
          aria-label={expanded ? "접기" : "펼치기"}
        >
          <span className={`tree-chevron${expanded ? " open" : ""}`} />
        </button>
        <button
          type="button"
          className="tree-row-label"
          onClick={() => {
            onNavigate(projectPath);
            onCloseMobile();
          }}
        >
          <span className="tree-label project-name">{project.name}</span>
        </button>
        <span className="tree-stats">
          {project.department_count > 0 && (
            <span title="Departments">{String(project.department_count)}d</span>
          )}
          {project.agent_count > 0 && (
            <span title="Agents">{String(project.agent_count)}a</span>
          )}
          {project.active_tasks > 0 && (
            <span className="tree-stats-active" title="Active tasks">
              {String(project.active_tasks)}
            </span>
          )}
        </span>
        <button
          type="button"
          className="tree-delete-btn"
          onClick={handleDelete}
          disabled={deleteMutation.isPending}
          title="Delete project"
        >
          {deleteMutation.isPending ? "..." : "x"}
        </button>
      </div>

      {expanded && (
        <div className="tree-children">
          {deptsQuery.isPending && (
            <span className="tree-loading">Loading...</span>
          )}
          {departments.map((dept) => (
            <DepartmentBranch
              key={dept.id}
              projectId={project.id}
              department={dept}
              isActive={location.pathname.includes(dept.id)}
              onNavigate={onNavigate}
              onCloseMobile={onCloseMobile}
            />
          ))}
          {!deptsQuery.isPending && departments.length === 0 && (
            <span className="tree-empty">No departments</span>
          )}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Root tree component
// ---------------------------------------------------------------------------

interface SidebarProjectTreeProps {
  onCloseMobile: () => void;
}

export function SidebarProjectTree({ onCloseMobile }: SidebarProjectTreeProps) {
  const navigate = useNavigate();

  const projectsQuery = useQuery({
    queryKey: projectQueryKeys.projects.all,
    queryFn: listProjects,
    staleTime: 30_000,
    refetchInterval: 30_000,
  });

  const projects: ProjectSummary[] = projectsQuery.data?.projects ?? [];

  const handleNavigate = useCallback(
    (path: string) => {
      navigate(path);
    },
    [navigate],
  );

  return (
    <section className="sidebar-tree">
      <div className="sidebar-tree-header">
        <h2>Projects</h2>
        <span>{String(projects.length)}</span>
      </div>

      {projectsQuery.isPending && (
        <p className="tree-loading">Loading projects...</p>
      )}

      {projectsQuery.isError && (
        <p className="tree-error">Failed to load projects</p>
      )}

      {projects.length === 0 && !projectsQuery.isPending && (
        <p className="tree-empty-root">
          No projects yet.
          <button
            type="button"
            className="tree-create-link"
            onClick={() => {
              navigate("/projects");
              onCloseMobile();
            }}
          >
            Create one
          </button>
        </p>
      )}

      <div className="tree-root">
        {projects.map((project) => (
          <ProjectBranch
            key={project.id}
            project={project}
            onNavigate={handleNavigate}
            onCloseMobile={onCloseMobile}
          />
        ))}
      </div>
    </section>
  );
}
