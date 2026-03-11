import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useNavigate } from "react-router-dom";

import { listProjects, createProject } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { CreateProjectRequest, ProjectSummary } from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

function formatRelativeTime(isoDate: string): string {
  const diff = Date.now() - new Date(isoDate).getTime();
  const minutes = Math.floor(diff / 60_000);

  if (minutes < 1) {
    return "just now";
  }

  if (minutes < 60) {
    return `${String(minutes)}m ago`;
  }

  const hours = Math.floor(minutes / 60);

  if (hours < 24) {
    return `${String(hours)}h ago`;
  }

  const days = Math.floor(hours / 24);
  return `${String(days)}d ago`;
}

interface ProjectCardProps {
  project: ProjectSummary;
  onClick: () => void;
}

function ProjectCard({ project, onClick }: ProjectCardProps) {
  return (
    <button
      className="section-card"
      onClick={onClick}
      style={{
        cursor: "pointer",
        textAlign: "left",
        width: "100%",
        border: "1px solid var(--md-sys-color-outline-variant, #ccc)",
        borderRadius: "12px",
        padding: "20px",
        background: "var(--md-sys-color-surface, #fff)",
      }}
    >
      <h3 style={{ margin: "0 0 12px 0" }}>{project.name}</h3>
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "1fr 1fr",
          gap: "8px",
          fontSize: "0.875rem",
          color: "var(--md-sys-color-on-surface-variant, #666)",
        }}
      >
        <span>Departments: {String(project.department_count)}</span>
        <span>Agents: {String(project.agent_count)}</span>
        <span>Active tasks: {String(project.active_tasks)}</span>
        <span>
          Pending proposals: {String(project.pending_proposals)}
        </span>
      </div>
      <p
        style={{
          margin: "12px 0 0 0",
          fontSize: "0.75rem",
          color: "var(--md-sys-color-on-surface-variant, #999)",
        }}
      >
        Updated {formatRelativeTime(project.updated_at)}
      </p>
    </button>
  );
}

interface CreateProjectFormProps {
  onCancel: () => void;
}

function CreateProjectForm({ onCancel }: CreateProjectFormProps) {
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");

  const createMutation = useMutation({
    mutationFn: (data: CreateProjectRequest) => createProject(data),
    onSuccess: (created) => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
      navigate(`/projects/${encodeURIComponent(created.id)}`);
    },
  });

  function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    const trimmedName = name.trim();
    if (!trimmedName) {
      return;
    }

    createMutation.mutate({
      name: trimmedName,
      description: description.trim() || undefined,
    });
  }

  return (
    <form onSubmit={handleSubmit} className="section-card form-grid">
      <div className="form-field">
        <label htmlFor="project-name">Project Name</label>
        <input
          id="project-name"
          placeholder="Enter project name"
          value={name}
          onChange={(event) => setName(event.target.value)}
          required
        />
      </div>
      <div className="form-field">
        <label htmlFor="project-description">Description (optional)</label>
        <input
          id="project-description"
          placeholder="Brief description"
          value={description}
          onChange={(event) => setDescription(event.target.value)}
        />
      </div>
      <div style={{ display: "flex", gap: "8px", marginTop: "8px" }}>
        <button
          className="button"
          type="submit"
          disabled={!name.trim() || createMutation.isPending}
        >
          {createMutation.isPending ? "Creating..." : "Create Project"}
        </button>
        <button
          className="button secondary"
          type="button"
          onClick={onCancel}
        >
          Cancel
        </button>
      </div>
      {createMutation.isError ? (
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to create project:{" "}
          {createMutation.error instanceof Error
            ? createMutation.error.message
            : "Unknown error"}
        </p>
      ) : null}
    </form>
  );
}

export function ProjectListPage() {
  usePageTitle("Projects");

  const [showCreateForm, setShowCreateForm] = useState(false);
  const navigate = useNavigate();

  const projectsQuery = useQuery({
    queryKey: projectQueryKeys.projects.all,
    queryFn: listProjects,
  });

  const projects = projectsQuery.data?.projects ?? [];

  return (
    <PageShell
      title="Projects"
      description="Manage your multi-project agent organization."
      actions={
        <button
          className="button"
          onClick={() => setShowCreateForm(!showCreateForm)}
        >
          {showCreateForm ? "Cancel" : "New Project"}
        </button>
      }
    >
      {showCreateForm ? (
        <CreateProjectForm onCancel={() => setShowCreateForm(false)} />
      ) : null}

      <section>
        {projectsQuery.isPending ? <p>Loading projects...</p> : null}
        {projectsQuery.isError ? (
          <p style={{ color: "var(--md-sys-color-error, red)" }}>
            Failed to load projects.
          </p>
        ) : null}

        {projectsQuery.isSuccess && projects.length === 0 ? (
          <div
            className="section-card"
            style={{ textAlign: "center", padding: "40px 20px" }}
          >
            <p style={{ fontSize: "1.125rem", marginBottom: "12px" }}>
              No projects yet
            </p>
            <p
              style={{
                color: "var(--md-sys-color-on-surface-variant, #666)",
              }}
            >
              Create your first project to get started.
            </p>
          </div>
        ) : null}

        {projects.length > 0 ? (
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(300px, 1fr))",
              gap: "16px",
            }}
          >
            {projects.map((project) => (
              <ProjectCard
                key={project.id}
                project={project}
                onClick={() =>
                  navigate(
                    `/projects/${encodeURIComponent(project.id)}`,
                  )
                }
              />
            ))}
          </div>
        ) : null}
      </section>
    </PageShell>
  );
}
