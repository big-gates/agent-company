import { useCallback, useMemo, useState } from "react";
import { useParams, Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import {
  ReactFlow,
  Background,
  Controls,
  MiniMap,
  type Node,
  type Edge,
  type NodeTypes,
  Handle,
  Position,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";

import { getProjectGraph } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  GraphNode,
  GraphEdge,
  NodeAssessment,
  ExpansionPrediction,
  TrendDirection,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

// ---------------------------------------------------------------------------
// Health helpers
// ---------------------------------------------------------------------------

function healthColor(score: number): string {
  if (score >= 70) return "#4caf50";
  if (score >= 40) return "#ff9800";
  return "#f44336";
}

function trendArrow(trend: TrendDirection): string {
  if (trend === "up") return "\u2191";
  if (trend === "down") return "\u2193";
  return "\u2192";
}

function trendColor(trend: TrendDirection): string {
  if (trend === "up") return "#4caf50";
  if (trend === "down") return "#f44336";
  return "#9e9e9e";
}

function confidenceBar(confidence: number): string {
  const pct = Math.round(confidence * 100);
  return `${String(pct)}%`;
}

const impactColors: Record<string, string> = {
  high: "#f44336",
  medium: "#ff9800",
  low: "#2196f3",
};

// ---------------------------------------------------------------------------
// Custom Nodes
// ---------------------------------------------------------------------------

interface ProjectNodeData {
  label: string;
  assessment: NodeAssessment;
  metadata: Record<string, string>;
  onSelect: (id: string) => void;
  nodeId: string;
}

function ProjectNodeComponent({ data }: { data: ProjectNodeData }) {
  return (
    <div
      onClick={() => data.onSelect(data.nodeId)}
      style={{
        padding: "16px 24px",
        borderRadius: "16px",
        background: "linear-gradient(135deg, #1a237e 0%, #283593 100%)",
        color: "#fff",
        minWidth: "200px",
        textAlign: "center",
        cursor: "pointer",
        border: "2px solid #3949ab",
      }}
    >
      <div style={{ fontSize: "1.1rem", fontWeight: 700, marginBottom: "8px" }}>
        {data.label}
      </div>
      <div style={{ display: "flex", justifyContent: "center", gap: "16px", fontSize: "0.8rem" }}>
        <span>
          Health:{" "}
          <strong style={{ color: healthColor(data.assessment.health_score) }}>
            {Math.round(data.assessment.health_score)}
          </strong>
        </span>
        <span style={{ color: trendColor(data.assessment.trend) }}>
          {trendArrow(data.assessment.trend)}
        </span>
        <span>
          {String(data.assessment.total_completed)}/{String(data.assessment.total_completed + data.assessment.total_failed)} tasks
        </span>
      </div>
      <Handle type="source" position={Position.Bottom} style={{ opacity: 0 }} />
    </div>
  );
}

interface DepartmentNodeData {
  label: string;
  assessment: NodeAssessment;
  metadata: Record<string, string>;
  onSelect: (id: string) => void;
  nodeId: string;
}

function DepartmentNodeComponent({ data }: { data: DepartmentNodeData }) {
  const category = data.metadata.category ?? "unknown";
  const agentCount = data.metadata.agent_count ?? "0";
  const activeTasks = data.metadata.active_tasks ?? "0";
  const score = data.assessment.health_score;

  return (
    <div
      onClick={() => data.onSelect(data.nodeId)}
      style={{
        padding: "12px 16px",
        borderRadius: "12px",
        background: "var(--md-sys-color-surface, #fff)",
        border: `2px solid ${healthColor(score)}`,
        minWidth: "180px",
        cursor: "pointer",
      }}
    >
      <Handle type="target" position={Position.Top} style={{ opacity: 0 }} />
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "6px" }}>
        <strong style={{ fontSize: "0.9rem" }}>{data.label}</strong>
        <span
          style={{
            fontSize: "0.65rem",
            padding: "1px 6px",
            borderRadius: "6px",
            background: "#e8e0f0",
            color: "#333",
          }}
        >
          {category}
        </span>
      </div>
      <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.75rem", color: "#666" }}>
        <span>{agentCount} agents</span>
        <span>{activeTasks} active</span>
      </div>
      <div style={{ marginTop: "8px" }}>
        <div
          style={{
            height: "4px",
            borderRadius: "2px",
            background: "#e0e0e0",
            overflow: "hidden",
          }}
        >
          <div
            style={{
              width: `${Math.min(100, Math.round(score))}%`,
              height: "100%",
              background: healthColor(score),
              transition: "width 0.3s",
            }}
          />
        </div>
        <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.65rem", marginTop: "2px" }}>
          <span style={{ color: trendColor(data.assessment.trend) }}>
            {trendArrow(data.assessment.trend)} {data.assessment.velocity.toFixed(1)}/day
          </span>
          <span style={{ color: healthColor(score) }}>
            {Math.round(score)}
          </span>
        </div>
      </div>
      <Handle type="source" position={Position.Bottom} style={{ opacity: 0 }} />
    </div>
  );
}

interface AgentNodeData {
  label: string;
  assessment: NodeAssessment;
  metadata: Record<string, string>;
  onSelect: (id: string) => void;
  nodeId: string;
}

function AgentNodeComponent({ data }: { data: AgentNodeData }) {
  const agentType = data.metadata.agent_type ?? "unknown";
  const role = data.metadata.role ?? "";
  const score = data.assessment.health_score;

  return (
    <div
      onClick={() => data.onSelect(data.nodeId)}
      style={{
        padding: "8px 12px",
        borderRadius: "20px",
        background: "var(--md-sys-color-surface, #fff)",
        border: `1.5px solid ${healthColor(score)}`,
        fontSize: "0.75rem",
        cursor: "pointer",
        textAlign: "center",
        minWidth: "120px",
      }}
    >
      <Handle type="target" position={Position.Top} style={{ opacity: 0 }} />
      <div style={{ fontWeight: 600 }}>{data.label}</div>
      <div style={{ color: "#666", fontSize: "0.65rem" }}>
        {agentType} {role ? `\u00b7 ${role}` : ""}
      </div>
      <div
        style={{
          display: "inline-block",
          width: "8px",
          height: "8px",
          borderRadius: "50%",
          background: healthColor(score),
          marginTop: "4px",
        }}
      />
    </div>
  );
}

const nodeTypes: NodeTypes = {
  projectNode: ProjectNodeComponent,
  departmentNode: DepartmentNodeComponent,
  agentNode: AgentNodeComponent,
};

// ---------------------------------------------------------------------------
// Layout helper
// ---------------------------------------------------------------------------

function layoutNodes(
  graphNodes: GraphNode[],
  graphEdges: GraphEdge[],
): Node[] {
  const projectNodes = graphNodes.filter((n) => n.node_type === "project");
  const deptNodes = graphNodes.filter((n) => n.node_type === "department");
  const agentNodes = graphNodes.filter((n) => n.node_type === "agent");

  // Build parent map for agents: agent_id → dept_id
  const agentParent: Record<string, string> = {};
  for (const e of graphEdges) {
    if (e.edge_type === "hierarchy" && e.source.startsWith("dept-") && e.target.startsWith("agent-")) {
      agentParent[e.target] = e.source;
    }
  }

  const nodes: Node[] = [];
  const DEPT_SPACING = 280;
  const AGENT_SPACING = 160;

  // Project node at top center
  const totalWidth = Math.max(1, deptNodes.length) * DEPT_SPACING;
  for (const pn of projectNodes) {
    nodes.push({
      id: pn.id,
      type: "projectNode",
      position: { x: totalWidth / 2 - 100, y: 0 },
      data: { label: pn.label, assessment: pn.assessment, metadata: pn.metadata, nodeId: pn.id, onSelect: () => {} },
    });
  }

  // Department nodes in a row
  deptNodes.forEach((dn, i) => {
    nodes.push({
      id: dn.id,
      type: "departmentNode",
      position: { x: i * DEPT_SPACING, y: 160 },
      data: { label: dn.label, assessment: dn.assessment, metadata: dn.metadata, nodeId: dn.id, onSelect: () => {} },
    });
  });

  // Agent nodes under their department
  const deptAgentCounts: Record<string, number> = {};
  for (const an of agentNodes) {
    const parentDeptId = agentParent[an.id];
    if (!parentDeptId) continue;
    const deptIndex = deptNodes.findIndex((d) => d.id === parentDeptId);
    if (deptIndex < 0) continue;

    const agentIndex = deptAgentCounts[parentDeptId] ?? 0;
    deptAgentCounts[parentDeptId] = agentIndex + 1;

    const deptX = deptIndex * DEPT_SPACING;
    const offsetX = agentIndex * AGENT_SPACING - ((deptAgentCounts[parentDeptId] - 1) * AGENT_SPACING) / 2;

    nodes.push({
      id: an.id,
      type: "agentNode",
      position: { x: deptX + offsetX + 30, y: 340 },
      data: { label: an.label, assessment: an.assessment, metadata: an.metadata, nodeId: an.id, onSelect: () => {} },
    });
  }

  // Second pass to center agents
  for (const deptId of Object.keys(deptAgentCounts)) {
    const count = deptAgentCounts[deptId] ?? 0;
    const deptIndex = deptNodes.findIndex((d) => d.id === deptId);
    if (deptIndex < 0) continue;
    const deptX = deptIndex * DEPT_SPACING;
    const deptAgents = nodes.filter(
      (n) => n.type === "agentNode" && agentParent[n.id] === deptId,
    );
    deptAgents.forEach((node, idx) => {
      node.position.x = deptX + idx * AGENT_SPACING - ((count - 1) * AGENT_SPACING) / 2 + 30;
    });
  }

  return nodes;
}

function layoutEdges(graphEdges: GraphEdge[]): Edge[] {
  return graphEdges.map((ge) => ({
    id: ge.id,
    source: ge.source,
    target: ge.target,
    type: ge.edge_type === "hierarchy" ? "smoothstep" : "default",
    animated: ge.edge_type === "context_sharing",
    style: {
      stroke:
        ge.edge_type === "context_sharing"
          ? "#ff9800"
          : ge.edge_type === "task_flow"
            ? "#2196f3"
            : "#bdbdbd",
      strokeWidth: ge.edge_type === "hierarchy" ? 1.5 : Math.max(1, ge.weight),
      strokeDasharray: ge.edge_type === "context_sharing" ? "5 5" : undefined,
    },
    label: ge.label ?? undefined,
    labelStyle: { fontSize: "0.65rem", fill: "#666" },
  }));
}

// ---------------------------------------------------------------------------
// Detail panel
// ---------------------------------------------------------------------------

interface DetailPanelProps {
  node: GraphNode | null;
  onClose: () => void;
}

function DetailPanel({ node, onClose }: DetailPanelProps) {
  if (!node) return null;

  const a = node.assessment;

  return (
    <div
      style={{
        position: "absolute",
        top: 0,
        right: 0,
        width: "320px",
        height: "100%",
        background: "var(--md-sys-color-surface, #fff)",
        borderLeft: "1px solid var(--md-sys-color-outline-variant, #ccc)",
        padding: "20px",
        overflowY: "auto",
        zIndex: 10,
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", marginBottom: "16px" }}>
        <h3 style={{ margin: 0 }}>{node.label}</h3>
        <button
          onClick={onClose}
          style={{ background: "none", border: "none", cursor: "pointer", fontSize: "1.2rem" }}
        >
          x
        </button>
      </div>

      <div style={{ marginBottom: "16px" }}>
        <div style={{ fontSize: "0.75rem", color: "#666", marginBottom: "4px" }}>Health Score</div>
        <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
          <div
            style={{
              flex: 1,
              height: "8px",
              borderRadius: "4px",
              background: "#e0e0e0",
              overflow: "hidden",
            }}
          >
            <div
              style={{
                width: `${Math.round(a.health_score)}%`,
                height: "100%",
                background: healthColor(a.health_score),
              }}
            />
          </div>
          <strong style={{ color: healthColor(a.health_score) }}>
            {Math.round(a.health_score)}
          </strong>
        </div>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "12px", marginBottom: "16px" }}>
        <div
          style={{
            padding: "8px",
            borderRadius: "8px",
            background: "#f5f5f5",
            textAlign: "center",
          }}
        >
          <div style={{ fontSize: "0.65rem", color: "#666" }}>Velocity</div>
          <div style={{ fontSize: "1.1rem", fontWeight: 700 }}>
            {a.velocity.toFixed(1)}
            <span style={{ fontSize: "0.65rem", fontWeight: 400 }}>/day</span>
          </div>
        </div>
        <div
          style={{
            padding: "8px",
            borderRadius: "8px",
            background: "#f5f5f5",
            textAlign: "center",
          }}
        >
          <div style={{ fontSize: "0.65rem", color: "#666" }}>Success Rate</div>
          <div style={{ fontSize: "1.1rem", fontWeight: 700 }}>
            {Math.round(a.success_rate * 100)}%
          </div>
        </div>
        <div
          style={{
            padding: "8px",
            borderRadius: "8px",
            background: "#f5f5f5",
            textAlign: "center",
          }}
        >
          <div style={{ fontSize: "0.65rem", color: "#666" }}>Completed</div>
          <div style={{ fontSize: "1.1rem", fontWeight: 700, color: "#4caf50" }}>
            {String(a.total_completed)}
          </div>
        </div>
        <div
          style={{
            padding: "8px",
            borderRadius: "8px",
            background: "#f5f5f5",
            textAlign: "center",
          }}
        >
          <div style={{ fontSize: "0.65rem", color: "#666" }}>Failed</div>
          <div style={{ fontSize: "1.1rem", fontWeight: 700, color: "#f44336" }}>
            {String(a.total_failed)}
          </div>
        </div>
      </div>

      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: "6px",
          marginBottom: "16px",
          fontSize: "0.85rem",
        }}
      >
        <span>Trend:</span>
        <span
          style={{
            color: trendColor(a.trend),
            fontWeight: 700,
            fontSize: "1.2rem",
          }}
        >
          {trendArrow(a.trend)}
        </span>
        <span style={{ color: trendColor(a.trend) }}>{a.trend}</span>
      </div>

      {a.strengths.length > 0 && (
        <div style={{ marginBottom: "12px" }}>
          <div style={{ fontSize: "0.75rem", fontWeight: 600, marginBottom: "4px", color: "#4caf50" }}>
            Strengths
          </div>
          <ul style={{ margin: 0, paddingLeft: "16px", fontSize: "0.8rem" }}>
            {a.strengths.map((s, i) => (
              <li key={i}>{s}</li>
            ))}
          </ul>
        </div>
      )}

      {a.risks.length > 0 && (
        <div>
          <div style={{ fontSize: "0.75rem", fontWeight: 600, marginBottom: "4px", color: "#f44336" }}>
            Risks
          </div>
          <ul style={{ margin: 0, paddingLeft: "16px", fontSize: "0.8rem" }}>
            {a.risks.map((r, i) => (
              <li key={i}>{r}</li>
            ))}
          </ul>
        </div>
      )}

      {Object.keys(node.metadata).length > 0 && (
        <div style={{ marginTop: "16px", borderTop: "1px solid #eee", paddingTop: "12px" }}>
          <div style={{ fontSize: "0.75rem", fontWeight: 600, marginBottom: "4px" }}>Metadata</div>
          {Object.entries(node.metadata).map(([k, v]) => (
            <div key={k} style={{ fontSize: "0.75rem", display: "flex", justifyContent: "space-between", marginBottom: "2px" }}>
              <span style={{ color: "#666" }}>{k}</span>
              <span>{v}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Predictions panel
// ---------------------------------------------------------------------------

interface PredictionsPanelProps {
  predictions: ExpansionPrediction[];
}

function PredictionsPanel({ predictions }: PredictionsPanelProps) {
  if (predictions.length === 0) return null;

  return (
    <div style={{ marginTop: "24px" }}>
      <h3 style={{ marginBottom: "12px" }}>Future Expansion Predictions</h3>
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fill, minmax(300px, 1fr))",
          gap: "12px",
        }}
      >
        {predictions.map((pred, i) => (
          <div
            key={i}
            style={{
              padding: "16px",
              borderRadius: "12px",
              border: `1px solid ${impactColors[pred.impact] ?? "#ccc"}`,
              background: "var(--md-sys-color-surface, #fff)",
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "8px" }}>
              <strong style={{ fontSize: "0.9rem" }}>{pred.direction}</strong>
              <span
                style={{
                  fontSize: "0.65rem",
                  padding: "2px 6px",
                  borderRadius: "6px",
                  background: impactColors[pred.impact] ?? "#ccc",
                  color: "#fff",
                }}
              >
                {pred.impact}
              </span>
            </div>
            <p style={{ fontSize: "0.8rem", color: "#666", margin: "0 0 8px" }}>
              {pred.reasoning}
            </p>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.75rem" }}>
              <span>
                Confidence:{" "}
                <strong style={{ color: pred.confidence >= 0.6 ? "#4caf50" : "#ff9800" }}>
                  {confidenceBar(pred.confidence)}
                </strong>
              </span>
              {pred.estimated_agents_needed > 0 && (
                <span>~{String(pred.estimated_agents_needed)} agents needed</span>
              )}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main Page
// ---------------------------------------------------------------------------

export function ProjectGraphPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";

  usePageTitle("Project Direction Graph");

  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);

  const graphQuery = useQuery({
    queryKey: projectQueryKeys.graph.detail(safeProjectId),
    queryFn: () => getProjectGraph(safeProjectId),
    enabled: safeProjectId.length > 0,
    refetchInterval: 30_000,
  });

  const handleNodeSelect = useCallback((nodeId: string) => {
    setSelectedNodeId((prev) => (prev === nodeId ? null : nodeId));
  }, []);

  const { flowNodes, flowEdges, selectedGraphNode } = useMemo(() => {
    if (!graphQuery.data) {
      return { flowNodes: [], flowEdges: [], selectedGraphNode: null };
    }
    const data = graphQuery.data;

    const rawNodes = layoutNodes(data.nodes, data.edges);
    // Inject onSelect callback
    const withCallbacks = rawNodes.map((n) => ({
      ...n,
      data: { ...n.data, onSelect: handleNodeSelect },
    }));

    const edges = layoutEdges(data.edges);
    const sel = selectedNodeId
      ? data.nodes.find((n) => n.id === selectedNodeId) ?? null
      : null;

    return { flowNodes: withCallbacks, flowEdges: edges, selectedGraphNode: sel };
  }, [graphQuery.data, selectedNodeId, handleNodeSelect]);

  if (!safeProjectId) {
    return (
      <PageShell title="Direction Graph">
        <p>Invalid project ID.</p>
      </PageShell>
    );
  }

  if (graphQuery.isPending) {
    return (
      <PageShell title="Direction Graph">
        <p>Loading graph...</p>
      </PageShell>
    );
  }

  if (graphQuery.isError) {
    return (
      <PageShell title="Direction Graph">
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to load graph data.
        </p>
      </PageShell>
    );
  }

  const data = graphQuery.data;

  return (
    <PageShell
      title={`${data.project_name} — Direction Graph`}
      actions={
        <Link
          to={`/projects/${encodeURIComponent(safeProjectId)}`}
          className="button secondary"
          style={{ textDecoration: "none" }}
        >
          Dashboard
        </Link>
      }
    >
      <div
        style={{
          position: "relative",
          height: "500px",
          border: "1px solid var(--md-sys-color-outline-variant, #ccc)",
          borderRadius: "12px",
          overflow: "hidden",
          background: "#fafafa",
        }}
      >
        <ReactFlow
          nodes={flowNodes}
          edges={flowEdges}
          nodeTypes={nodeTypes}
          fitView
          minZoom={0.3}
          maxZoom={2}
          proOptions={{ hideAttribution: true }}
        >
          <Background gap={20} size={1} color="#e0e0e0" />
          <Controls />
          <MiniMap
            nodeStrokeColor={(n) => {
              if (n.type === "projectNode") return "#1a237e";
              if (n.type === "departmentNode") return "#4caf50";
              return "#9e9e9e";
            }}
            nodeColor={(n) => {
              if (n.type === "projectNode") return "#283593";
              if (n.type === "departmentNode") return "#e8f5e9";
              return "#f5f5f5";
            }}
          />
        </ReactFlow>
        <DetailPanel
          node={selectedGraphNode}
          onClose={() => setSelectedNodeId(null)}
        />
      </div>

      <PredictionsPanel predictions={data.predictions} />
    </PageShell>
  );
}
