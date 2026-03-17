import { useState } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import {
  getIntegrationCatalog,
  listIntegrations,
  installIntegration,
  uninstallIntegration,
  activateIntegration,
  pauseIntegration,
  updateIntegration,
} from "@/shared/api/project-api";
import type { Integration, IntegrationCatalogEntry } from "@/shared/types/project-types";

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface IntegrationsPageProps {
  projectId: string;
}

// ---------------------------------------------------------------------------
// Status badge
// ---------------------------------------------------------------------------

const STATUS_STYLES: Record<string, { bg: string; color: string; label: string }> = {
  active: { bg: "rgba(76, 175, 80, 0.15)", color: "#4caf50", label: "Active" },
  installed: { bg: "rgba(255, 152, 0, 0.15)", color: "#ff9800", label: "Installed" },
  paused: { bg: "rgba(158, 158, 158, 0.15)", color: "#9e9e9e", label: "Paused" },
  error: { bg: "rgba(244, 67, 54, 0.15)", color: "#f44336", label: "Error" },
};

function StatusBadge({ status }: { status: string }) {
  const style = STATUS_STYLES[status] ?? STATUS_STYLES.installed;
  return (
    <span
      style={{
        display: "inline-block",
        padding: "2px 10px",
        borderRadius: "12px",
        fontSize: "0.75rem",
        fontWeight: 600,
        background: style.bg,
        color: style.color,
      }}
    >
      {style.label}
    </span>
  );
}

// ---------------------------------------------------------------------------
// Icon map
// ---------------------------------------------------------------------------

const ICON_MAP: Record<string, string> = {
  github: "\u{1F4BB}",   // laptop
  gitlab: "\u{1F98A}",   // fox
  slack: "\u{1F4AC}",    // speech bubble
  jira: "\u{1F4CB}",     // clipboard
  linear: "\u{26A1}",    // zap
  discord: "\u{1F3AE}",  // game controller
};

function IntegrationIcon({ kind }: { kind: string }) {
  return <span style={{ fontSize: "1.5rem" }}>{ICON_MAP[kind] ?? "\u{1F50C}"}</span>;
}

// ---------------------------------------------------------------------------
// Catalog Card (available to install)
// ---------------------------------------------------------------------------

function CatalogCard({
  entry,
  installed,
  onInstall,
}: {
  entry: IntegrationCatalogEntry;
  installed: boolean;
  onInstall: () => void;
}) {
  return (
    <div
      className="section-card"
      style={{
        padding: "16px",
        display: "flex",
        gap: "12px",
        alignItems: "flex-start",
        opacity: installed ? 0.6 : 1,
      }}
    >
      <IntegrationIcon kind={entry.kind} />
      <div style={{ flex: 1 }}>
        <div style={{ fontWeight: 600, fontSize: "0.875rem", marginBottom: "4px" }}>
          {entry.display_name}
        </div>
        <div
          style={{
            fontSize: "0.8125rem",
            color: "var(--md-sys-color-on-surface-variant, #cac4d0)",
            marginBottom: "8px",
          }}
        >
          {entry.description}
        </div>
        <button
          disabled={installed}
          onClick={onInstall}
          style={{
            padding: "6px 16px",
            fontSize: "0.8125rem",
            border: "none",
            borderRadius: "6px",
            cursor: installed ? "default" : "pointer",
            background: installed
              ? "rgba(158,158,158,0.2)"
              : "var(--md-sys-color-primary, #6750a4)",
            color: installed
              ? "#9e9e9e"
              : "var(--md-sys-color-on-primary, #fff)",
          }}
        >
          {installed ? "Installed" : "Install"}
        </button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Installed Integration Card
// ---------------------------------------------------------------------------

function InstalledCard({
  integration,
  onUninstall,
  onActivate,
  onPause,
  onConfigure,
}: {
  integration: Integration;
  onUninstall: () => void;
  onActivate: () => void;
  onPause: () => void;
  onConfigure: () => void;
}) {
  return (
    <div className="section-card" style={{ padding: "16px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "8px" }}>
        <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
          <IntegrationIcon kind={integration.kind} />
          <span style={{ fontWeight: 600, fontSize: "0.875rem" }}>{integration.display_name}</span>
        </div>
        <StatusBadge status={integration.status} />
      </div>

      {integration.error_message ? (
        <div
          style={{
            fontSize: "0.8125rem",
            color: "#f44336",
            padding: "6px 10px",
            background: "rgba(244, 67, 54, 0.08)",
            borderRadius: "4px",
            marginBottom: "8px",
          }}
        >
          {integration.error_message}
        </div>
      ) : null}

      {/* Config summary */}
      <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #cac4d0)", marginBottom: "12px" }}>
        {Object.entries(integration.config)
          .filter(([k]) => k !== "token" && k !== "api_key" && k !== "api_token")
          .slice(0, 3)
          .map(([k, v]) => (
            <div key={k}>
              <span style={{ opacity: 0.7 }}>{k}:</span>{" "}
              {typeof v === "object" ? JSON.stringify(v) : String(v)}
            </div>
          ))}
      </div>

      {/* Actions */}
      <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
        <ActionButton label="Configure" onClick={onConfigure} />
        {integration.status === "active" ? (
          <ActionButton label="Pause" onClick={onPause} variant="secondary" />
        ) : integration.status === "paused" || integration.status === "installed" ? (
          <ActionButton label="Activate" onClick={onActivate} variant="primary" />
        ) : null}
        <ActionButton label="Uninstall" onClick={onUninstall} variant="danger" />
      </div>
    </div>
  );
}

function ActionButton({
  label,
  onClick,
  variant = "default",
}: {
  label: string;
  onClick: () => void;
  variant?: "default" | "primary" | "secondary" | "danger";
}) {
  const colors = {
    default: { bg: "rgba(255,255,255,0.06)", color: "inherit" },
    primary: { bg: "var(--md-sys-color-primary, #6750a4)", color: "var(--md-sys-color-on-primary, #fff)" },
    secondary: { bg: "rgba(255,255,255,0.08)", color: "var(--md-sys-color-on-surface-variant, #cac4d0)" },
    danger: { bg: "rgba(244, 67, 54, 0.12)", color: "#f44336" },
  };
  const c = colors[variant];
  return (
    <button
      onClick={onClick}
      style={{
        padding: "5px 12px",
        fontSize: "0.75rem",
        border: "none",
        borderRadius: "6px",
        cursor: "pointer",
        background: c.bg,
        color: c.color,
      }}
    >
      {label}
    </button>
  );
}

// ---------------------------------------------------------------------------
// Configuration Modal
// ---------------------------------------------------------------------------

function ConfigModal({
  integration,
  onSave,
  onClose,
}: {
  integration: Integration;
  onSave: (config: Record<string, unknown>) => void;
  onClose: () => void;
}) {
  const [configText, setConfigText] = useState(
    JSON.stringify(integration.config, null, 2),
  );
  const [parseError, setParseError] = useState<string | null>(null);

  const handleSave = () => {
    try {
      const parsed = JSON.parse(configText) as Record<string, unknown>;
      setParseError(null);
      onSave(parsed);
    } catch {
      setParseError("Invalid JSON");
    }
  };

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(0,0,0,0.6)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 1000,
      }}
      onClick={onClose}
    >
      <div
        className="section-card"
        style={{ padding: "24px", width: "min(560px, 90vw)", maxHeight: "80vh", overflow: "auto" }}
        onClick={(e) => e.stopPropagation()}
      >
        <h3 style={{ margin: "0 0 16px 0", fontSize: "1rem" }}>
          Configure {integration.display_name}
        </h3>

        <textarea
          value={configText}
          onChange={(e) => setConfigText(e.target.value)}
          style={{
            width: "100%",
            minHeight: "200px",
            padding: "12px",
            fontFamily: "monospace",
            fontSize: "0.8125rem",
            background: "rgba(0,0,0,0.3)",
            color: "inherit",
            border: parseError ? "1px solid #f44336" : "1px solid rgba(255,255,255,0.1)",
            borderRadius: "8px",
            resize: "vertical",
          }}
        />
        {parseError ? (
          <div style={{ color: "#f44336", fontSize: "0.75rem", marginTop: "4px" }}>{parseError}</div>
        ) : null}

        <div style={{ display: "flex", gap: "8px", justifyContent: "flex-end", marginTop: "16px" }}>
          <button
            onClick={onClose}
            style={{
              padding: "8px 20px",
              border: "none",
              borderRadius: "6px",
              background: "rgba(255,255,255,0.06)",
              color: "inherit",
              cursor: "pointer",
              fontSize: "0.8125rem",
            }}
          >
            Cancel
          </button>
          <button
            onClick={handleSave}
            style={{
              padding: "8px 20px",
              border: "none",
              borderRadius: "6px",
              background: "var(--md-sys-color-primary, #6750a4)",
              color: "var(--md-sys-color-on-primary, #fff)",
              cursor: "pointer",
              fontSize: "0.8125rem",
            }}
          >
            Save
          </button>
        </div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main Page
// ---------------------------------------------------------------------------

export function IntegrationsPage({ projectId }: IntegrationsPageProps) {
  const queryClient = useQueryClient();
  const [configuring, setConfiguring] = useState<Integration | null>(null);

  const catalogQuery = useQuery({
    queryKey: projectQueryKeys.integrations.catalog(projectId),
    queryFn: () => getIntegrationCatalog(projectId),
  });

  const installedQuery = useQuery({
    queryKey: projectQueryKeys.integrations.all(projectId),
    queryFn: () => listIntegrations(projectId),
    refetchInterval: 15_000,
  });

  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: projectQueryKeys.integrations.all(projectId) });
  };

  const installMut = useMutation({
    mutationFn: (kind: string) => installIntegration(projectId, { kind, config: {} }),
    onSuccess: invalidate,
  });

  const uninstallMut = useMutation({
    mutationFn: (id: string) => uninstallIntegration(projectId, id),
    onSuccess: invalidate,
  });

  const activateMut = useMutation({
    mutationFn: (id: string) => activateIntegration(projectId, id),
    onSuccess: invalidate,
  });

  const pauseMut = useMutation({
    mutationFn: (id: string) => pauseIntegration(projectId, id),
    onSuccess: invalidate,
  });

  const updateMut = useMutation({
    mutationFn: ({ id, config }: { id: string; config: Record<string, unknown> }) =>
      updateIntegration(projectId, id, { config }),
    onSuccess: () => {
      invalidate();
      setConfiguring(null);
    },
  });

  const catalog = catalogQuery.data?.catalog ?? [];
  const installed = installedQuery.data?.integrations ?? [];
  const installedKinds = new Set(installed.map((i) => i.kind));

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "24px" }}>
      {/* Installed */}
      <section>
        <h3 style={{ margin: "0 0 12px 0", fontSize: "1rem" }}>
          Installed Integrations
          {installed.length > 0 ? ` (${installed.length})` : ""}
        </h3>
        {installed.length === 0 ? (
          <div className="section-card" style={{ padding: "24px", textAlign: "center", color: "#94a3b8", fontSize: "0.8125rem" }}>
            No integrations installed. Browse the catalog below to add one.
          </div>
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(320px, 1fr))", gap: "12px" }}>
            {installed.map((i) => (
              <InstalledCard
                key={i.id}
                integration={i}
                onUninstall={() => uninstallMut.mutate(i.id)}
                onActivate={() => activateMut.mutate(i.id)}
                onPause={() => pauseMut.mutate(i.id)}
                onConfigure={() => setConfiguring(i)}
              />
            ))}
          </div>
        )}
      </section>

      {/* Catalog */}
      <section>
        <h3 style={{ margin: "0 0 12px 0", fontSize: "1rem" }}>Available Integrations</h3>
        {catalogQuery.isLoading ? (
          <div style={{ color: "#94a3b8", fontSize: "0.8125rem" }}>Loading catalog...</div>
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(300px, 1fr))", gap: "12px" }}>
            {catalog.map((entry) => (
              <CatalogCard
                key={entry.kind}
                entry={entry}
                installed={installedKinds.has(entry.kind)}
                onInstall={() => installMut.mutate(entry.kind)}
              />
            ))}
          </div>
        )}
      </section>

      {/* Config modal */}
      {configuring ? (
        <ConfigModal
          integration={configuring}
          onSave={(config) => updateMut.mutate({ id: configuring.id, config })}
          onClose={() => setConfiguring(null)}
        />
      ) : null}
    </div>
  );
}
