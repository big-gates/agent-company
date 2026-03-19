import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import {
  listAlerts,
  acknowledgeAlert,
  runAnomalyDetection,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { ProjectAlert, AlertSeverity } from "@/shared/types/project-types";

interface AlertPanelProps {
  projectId: string;
}

const severityColor: Record<AlertSeverity, string> = {
  critical: "#dc2626",
  warning: "#f59e0b",
  info: "#3b82f6",
};

const severityLabel: Record<AlertSeverity, string> = {
  critical: "Critical",
  warning: "Warning",
  info: "Info",
};

export function AlertPanel({ projectId }: AlertPanelProps) {
  const queryClient = useQueryClient();
  const [showAcknowledged, setShowAcknowledged] = useState(false);

  const alertsQuery = useQuery({
    queryKey: [...projectQueryKeys.alerts.all(projectId), showAcknowledged],
    queryFn: () => listAlerts(projectId, showAcknowledged, 100),
  });

  const acknowledgeMutation = useMutation({
    mutationFn: (alertId: string) => acknowledgeAlert(projectId, alertId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.alerts.all(projectId),
      });
    },
  });

  const detectMutation = useMutation({
    mutationFn: () => runAnomalyDetection(projectId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.alerts.all(projectId),
      });
    },
  });

  const alerts = alertsQuery.data?.alerts ?? [];

  // Group by severity
  const grouped: Record<AlertSeverity, ProjectAlert[]> = {
    critical: [],
    warning: [],
    info: [],
  };
  for (const alert of alerts) {
    grouped[alert.severity]?.push(alert);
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
          Alerts ({alerts.length})
        </h3>
        <div style={{ display: "flex", gap: 8 }}>
          <label style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 4 }}>
            <input
              type="checkbox"
              checked={showAcknowledged}
              onChange={(e) => setShowAcknowledged(e.target.checked)}
            />
            Show acknowledged
          </label>
          <button
            onClick={() => detectMutation.mutate()}
            disabled={detectMutation.isPending}
            style={{
              padding: "4px 12px",
              fontSize: 12,
              borderRadius: 4,
              border: "1px solid #d1d5db",
              background: "#f9fafb",
              cursor: "pointer",
            }}
          >
            {detectMutation.isPending ? "Detecting..." : "Run Detection"}
          </button>
        </div>
      </div>

      {detectMutation.isSuccess && detectMutation.data && (
        <div
          style={{
            padding: 8,
            marginBottom: 8,
            background: "#f0fdf4",
            borderRadius: 4,
            fontSize: 12,
          }}
        >
          Detected {detectMutation.data.detected} anomalies, recorded{" "}
          {detectMutation.data.recorded} new alerts.
        </div>
      )}

      {alertsQuery.isLoading && <p style={{ fontSize: 13 }}>Loading alerts...</p>}

      {alerts.length === 0 && !alertsQuery.isLoading && (
        <p style={{ fontSize: 13, color: "#6b7280" }}>
          No active alerts. System is healthy.
        </p>
      )}

      {(["critical", "warning", "info"] as AlertSeverity[]).map((severity) => {
        const group = grouped[severity];
        if (group.length === 0) return null;
        return (
          <div key={severity} style={{ marginBottom: 12 }}>
            <div
              style={{
                fontSize: 12,
                fontWeight: 600,
                color: severityColor[severity],
                marginBottom: 4,
                textTransform: "uppercase",
              }}
            >
              {severityLabel[severity]} ({group.length})
            </div>
            {group.map((alert) => (
              <div
                key={alert.id}
                style={{
                  padding: 8,
                  marginBottom: 4,
                  background: alert.acknowledged ? "#f9fafb" : "#fff",
                  border: `1px solid ${severityColor[severity]}33`,
                  borderLeft: `3px solid ${severityColor[severity]}`,
                  borderRadius: 4,
                  opacity: alert.acknowledged ? 0.6 : 1,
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
                    <div style={{ fontSize: 13, fontWeight: 500 }}>{alert.title}</div>
                    <div style={{ fontSize: 12, color: "#6b7280", marginTop: 2 }}>
                      {alert.description}
                    </div>
                    <div style={{ fontSize: 11, color: "#9ca3af", marginTop: 2 }}>
                      {new Date(alert.created_at).toLocaleString()}
                      {alert.department_id && ` \u00b7 Dept: ${alert.department_id}`}
                    </div>
                  </div>
                  {!alert.acknowledged && (
                    <button
                      onClick={() => acknowledgeMutation.mutate(alert.id)}
                      disabled={acknowledgeMutation.isPending}
                      style={{
                        padding: "2px 8px",
                        fontSize: 11,
                        borderRadius: 4,
                        border: "1px solid #d1d5db",
                        background: "#fff",
                        cursor: "pointer",
                        whiteSpace: "nowrap",
                      }}
                    >
                      Acknowledge
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        );
      })}
    </div>
  );
}
