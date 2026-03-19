import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import {
  listWorkflowTemplates,
  createWorkflowTemplate,
  deleteWorkflowTemplate,
  executeWorkflowTemplate,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  WorkflowTemplate,
  CreateWorkflowTemplateRequest,
  DepartmentOverview,
} from "@/shared/types/project-types";

interface WorkflowTemplatePanelProps {
  projectId: string;
  departments: DepartmentOverview[];
}

export function WorkflowTemplatePanel({
  projectId,
  departments,
}: WorkflowTemplatePanelProps) {
  const queryClient = useQueryClient();
  const [showCreate, setShowCreate] = useState(false);
  const [execTemplate, setExecTemplate] = useState<WorkflowTemplate | null>(null);
  const [variables, setVariables] = useState<Record<string, string>>({});

  const templatesQuery = useQuery({
    queryKey: projectQueryKeys.workflowTemplates.all(projectId),
    queryFn: () => listWorkflowTemplates(projectId),
  });

  const createMutation = useMutation({
    mutationFn: (body: CreateWorkflowTemplateRequest) =>
      createWorkflowTemplate(projectId, body),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.workflowTemplates.all(projectId),
      });
      setShowCreate(false);
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (templateId: string) =>
      deleteWorkflowTemplate(projectId, templateId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.workflowTemplates.all(projectId),
      });
    },
  });

  const executeMutation = useMutation({
    mutationFn: ({
      templateId,
      vars,
    }: {
      templateId: string;
      vars: Record<string, string>;
    }) => executeWorkflowTemplate(projectId, templateId, vars),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.kanban.tasks(projectId),
      });
      setExecTemplate(null);
      setVariables({});
    },
  });

  const templates = templatesQuery.data?.templates ?? [];

  function openExecute(template: WorkflowTemplate) {
    setExecTemplate(template);
    const vars: Record<string, string> = {};
    for (const v of template.variables) {
      vars[v] = "";
    }
    setVariables(vars);
  }

  return (
    <div style={{ border: "1px solid #e5e7eb", borderRadius: 8, padding: 16 }}>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: 12,
        }}
      >
        <h3 style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>
          Workflow Templates ({templates.length})
        </h3>
        <button
          onClick={() => setShowCreate(true)}
          style={{
            padding: "4px 12px",
            fontSize: 12,
            borderRadius: 4,
            border: "1px solid #6366f1",
            background: "#6366f1",
            color: "#fff",
            cursor: "pointer",
          }}
        >
          + New Template
        </button>
      </div>

      {templatesQuery.isLoading && (
        <p style={{ fontSize: 13 }}>Loading templates...</p>
      )}

      {templates.length === 0 && !templatesQuery.isLoading && (
        <p style={{ fontSize: 13, color: "#6b7280" }}>
          No workflow templates yet. Create one to automate repeating task
          patterns.
        </p>
      )}

      {templates.map((tmpl) => (
        <div
          key={tmpl.id}
          style={{
            padding: 10,
            marginBottom: 8,
            border: "1px solid #e5e7eb",
            borderRadius: 6,
            background: "#fafafa",
          }}
        >
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "flex-start",
            }}
          >
            <div>
              <div style={{ fontWeight: 500, fontSize: 14 }}>{tmpl.name}</div>
              <div style={{ fontSize: 12, color: "#6b7280", marginTop: 2 }}>
                {tmpl.description}
              </div>
              <div style={{ fontSize: 11, color: "#9ca3af", marginTop: 4 }}>
                {tmpl.steps.length} steps
                {tmpl.variables.length > 0 &&
                  ` \u00b7 Variables: ${tmpl.variables.join(", ")}`}
              </div>
            </div>
            <div style={{ display: "flex", gap: 4 }}>
              <button
                onClick={() => openExecute(tmpl)}
                style={{
                  padding: "3px 10px",
                  fontSize: 11,
                  borderRadius: 4,
                  border: "1px solid #10b981",
                  background: "#10b981",
                  color: "#fff",
                  cursor: "pointer",
                }}
              >
                Run
              </button>
              <button
                onClick={() => deleteMutation.mutate(tmpl.id)}
                disabled={deleteMutation.isPending}
                style={{
                  padding: "3px 10px",
                  fontSize: 11,
                  borderRadius: 4,
                  border: "1px solid #ef4444",
                  background: "#fff",
                  color: "#ef4444",
                  cursor: "pointer",
                }}
              >
                Delete
              </button>
            </div>
          </div>

          <div style={{ marginTop: 8 }}>
            {tmpl.steps.map((step, idx) => (
              <div
                key={idx}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  fontSize: 12,
                  marginTop: 2,
                }}
              >
                <span
                  style={{
                    background: "#e5e7eb",
                    borderRadius: "50%",
                    width: 18,
                    height: 18,
                    display: "inline-flex",
                    alignItems: "center",
                    justifyContent: "center",
                    fontSize: 10,
                    flexShrink: 0,
                  }}
                >
                  {idx + 1}
                </span>
                <span>{step.title_pattern}</span>
                {step.depends_on_step != null && (
                  <span style={{ color: "#9ca3af", fontSize: 10 }}>
                    (after step {step.depends_on_step + 1})
                  </span>
                )}
              </div>
            ))}
          </div>
        </div>
      ))}

      {/* Execute dialog */}
      {execTemplate && (
        <div
          style={{
            marginTop: 12,
            padding: 12,
            border: "1px solid #10b981",
            borderRadius: 6,
            background: "#f0fdf4",
          }}
        >
          <h4 style={{ margin: "0 0 8px 0", fontSize: 14 }}>
            Execute: {execTemplate.name}
          </h4>
          {execTemplate.variables.length === 0 ? (
            <p style={{ fontSize: 12, color: "#6b7280" }}>
              No variables needed.
            </p>
          ) : (
            execTemplate.variables.map((v) => (
              <div key={v} style={{ marginBottom: 6 }}>
                <label
                  style={{ fontSize: 12, display: "block", marginBottom: 2 }}
                >
                  {`{{${v}}}`}
                </label>
                <input
                  type="text"
                  value={variables[v] ?? ""}
                  onChange={(e) =>
                    setVariables((prev) => ({ ...prev, [v]: e.target.value }))
                  }
                  style={{
                    width: "100%",
                    padding: "4px 8px",
                    fontSize: 12,
                    border: "1px solid #d1d5db",
                    borderRadius: 4,
                    boxSizing: "border-box",
                  }}
                />
              </div>
            ))
          )}
          <div style={{ display: "flex", gap: 8, marginTop: 8 }}>
            <button
              onClick={() =>
                executeMutation.mutate({
                  templateId: execTemplate.id,
                  vars: variables,
                })
              }
              disabled={executeMutation.isPending}
              style={{
                padding: "4px 12px",
                fontSize: 12,
                borderRadius: 4,
                border: "1px solid #10b981",
                background: "#10b981",
                color: "#fff",
                cursor: "pointer",
              }}
            >
              {executeMutation.isPending ? "Executing..." : "Execute"}
            </button>
            <button
              onClick={() => setExecTemplate(null)}
              style={{
                padding: "4px 12px",
                fontSize: 12,
                borderRadius: 4,
                border: "1px solid #d1d5db",
                background: "#fff",
                cursor: "pointer",
              }}
            >
              Cancel
            </button>
          </div>
          {executeMutation.isSuccess && executeMutation.data && (
            <div
              style={{
                marginTop: 8,
                fontSize: 12,
                color: "#059669",
              }}
            >
              Created {executeMutation.data.tasks_created.length} tasks.
            </div>
          )}
        </div>
      )}

      {/* Create form */}
      {showCreate && (
        <CreateTemplateForm
          departments={departments}
          onSubmit={(body) => createMutation.mutate(body)}
          onCancel={() => setShowCreate(false)}
          isPending={createMutation.isPending}
        />
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Create Template Form
// ---------------------------------------------------------------------------

interface CreateFormProps {
  departments: DepartmentOverview[];
  onSubmit: (body: CreateWorkflowTemplateRequest) => void;
  onCancel: () => void;
  isPending: boolean;
}

function CreateTemplateForm({
  departments,
  onSubmit,
  onCancel,
  isPending,
}: CreateFormProps) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [steps, setSteps] = useState([
    {
      title_pattern: "",
      description_pattern: "",
      department_id: departments[0]?.id ?? "",
      depends_on_step: undefined as number | undefined,
    },
  ]);

  function addStep() {
    setSteps((prev) => [
      ...prev,
      {
        title_pattern: "",
        description_pattern: "",
        department_id: departments[0]?.id ?? "",
        depends_on_step: undefined,
      },
    ]);
  }

  function updateStep(
    idx: number,
    field: string,
    value: string | number | undefined,
  ) {
    setSteps((prev) => {
      const copy = [...prev];
      copy[idx] = { ...copy[idx], [field]: value };
      return copy;
    });
  }

  function handleSubmit() {
    onSubmit({ name, description, steps });
  }

  return (
    <div
      style={{
        marginTop: 12,
        padding: 12,
        border: "1px solid #6366f1",
        borderRadius: 6,
        background: "#eef2ff",
      }}
    >
      <h4 style={{ margin: "0 0 8px", fontSize: 14 }}>
        Create Workflow Template
      </h4>
      <input
        placeholder="Template name"
        value={name}
        onChange={(e) => setName(e.target.value)}
        style={{
          width: "100%",
          padding: "4px 8px",
          fontSize: 12,
          border: "1px solid #d1d5db",
          borderRadius: 4,
          marginBottom: 6,
          boxSizing: "border-box",
        }}
      />
      <input
        placeholder="Description"
        value={description}
        onChange={(e) => setDescription(e.target.value)}
        style={{
          width: "100%",
          padding: "4px 8px",
          fontSize: 12,
          border: "1px solid #d1d5db",
          borderRadius: 4,
          marginBottom: 8,
          boxSizing: "border-box",
        }}
      />

      <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>
        Steps
      </div>
      {steps.map((step, idx) => (
        <div
          key={idx}
          style={{
            padding: 8,
            marginBottom: 6,
            background: "#fff",
            border: "1px solid #e5e7eb",
            borderRadius: 4,
          }}
        >
          <div style={{ fontSize: 11, color: "#6b7280", marginBottom: 4 }}>
            Step {idx + 1}
          </div>
          <input
            placeholder="Title pattern (e.g. Build {{service}})"
            value={step.title_pattern}
            onChange={(e) => updateStep(idx, "title_pattern", e.target.value)}
            style={{
              width: "100%",
              padding: "3px 6px",
              fontSize: 11,
              border: "1px solid #d1d5db",
              borderRadius: 3,
              marginBottom: 4,
              boxSizing: "border-box",
            }}
          />
          <input
            placeholder="Description pattern"
            value={step.description_pattern}
            onChange={(e) =>
              updateStep(idx, "description_pattern", e.target.value)
            }
            style={{
              width: "100%",
              padding: "3px 6px",
              fontSize: 11,
              border: "1px solid #d1d5db",
              borderRadius: 3,
              marginBottom: 4,
              boxSizing: "border-box",
            }}
          />
          <div style={{ display: "flex", gap: 6 }}>
            <select
              value={step.department_id}
              onChange={(e) =>
                updateStep(idx, "department_id", e.target.value)
              }
              style={{ flex: 1, padding: "3px", fontSize: 11 }}
            >
              {departments.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
            {idx > 0 && (
              <select
                value={
                  step.depends_on_step !== undefined
                    ? String(step.depends_on_step)
                    : ""
                }
                onChange={(e) =>
                  updateStep(
                    idx,
                    "depends_on_step",
                    e.target.value ? Number(e.target.value) : undefined,
                  )
                }
                style={{ flex: 1, padding: "3px", fontSize: 11 }}
              >
                <option value="">No dependency</option>
                {steps.slice(0, idx).map((_, i) => (
                  <option key={i} value={i}>
                    After step {i + 1}
                  </option>
                ))}
              </select>
            )}
          </div>
        </div>
      ))}

      <button
        onClick={addStep}
        style={{
          padding: "3px 10px",
          fontSize: 11,
          borderRadius: 4,
          border: "1px solid #d1d5db",
          background: "#fff",
          cursor: "pointer",
          marginBottom: 8,
        }}
      >
        + Add Step
      </button>

      <div style={{ display: "flex", gap: 8 }}>
        <button
          onClick={handleSubmit}
          disabled={isPending || !name.trim()}
          style={{
            padding: "4px 12px",
            fontSize: 12,
            borderRadius: 4,
            border: "1px solid #6366f1",
            background: "#6366f1",
            color: "#fff",
            cursor: "pointer",
          }}
        >
          {isPending ? "Creating..." : "Create"}
        </button>
        <button
          onClick={onCancel}
          style={{
            padding: "4px 12px",
            fontSize: 12,
            borderRadius: 4,
            border: "1px solid #d1d5db",
            background: "#fff",
            cursor: "pointer",
          }}
        >
          Cancel
        </button>
      </div>
    </div>
  );
}
