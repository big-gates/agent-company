import type { ReactNode } from "react";

interface DashboardExperienceMetricCardProps {
  children: ReactNode;
  flex: string;
  minWidth: string;
}

export function DashboardExperienceMetricCard({
  children,
  flex,
  minWidth,
}: DashboardExperienceMetricCardProps) {
  return (
    <article
      style={{
        minWidth,
        flex,
        borderRadius: "10px",
        border: "1px solid rgba(148, 163, 184, 0.18)",
        background: "rgba(15, 23, 42, 0.5)",
        padding: "8px 10px",
      }}
    >
      {children}
    </article>
  );
}
