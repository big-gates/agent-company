import { assessCodeChangeOnlyTask } from "@/features/runtime-control/model/runtime-stage";

import type { CodeChangeDodEvidence } from "@/app/composition/dashboard/tasks/dashboard-task-presentation";

type CodeChangePolicyAssessment = ReturnType<typeof assessCodeChangeOnlyTask>;

interface DashboardTaskCodeChangePanelProps {
  codeChangeDodEvidence: CodeChangeDodEvidence | null;
  codeChangePolicyAssessment: CodeChangePolicyAssessment;
}

export function DashboardTaskCodeChangePanel({
  codeChangeDodEvidence,
  codeChangePolicyAssessment,
}: DashboardTaskCodeChangePanelProps) {
  return (
    <section
      style={{
        marginTop: "8px",
        padding: "8px",
        borderRadius: "8px",
        border: "1px solid rgba(148, 163, 184, 0.24)",
        background: "rgba(15, 23, 42, 0.38)",
      }}
    >
      <p
        style={{
          margin: 0,
          fontSize: "11px",
          color: "#cbd5e1",
          fontWeight: 600,
        }}
      >
        코드 변경형 DoD 상태
      </p>
      <div style={{ display: "flex", flexWrap: "wrap", gap: "6px", marginTop: "6px" }}>
        {codeChangePolicyAssessment.policyOnlyRequested && (
          <span
            style={{
              fontSize: "10px",
              fontWeight: 700,
              padding: "2px 6px",
              borderRadius: "999px",
              border: "1px solid rgba(148, 163, 184, 0.35)",
              background: "rgba(30, 41, 59, 0.45)",
              color: "#cbd5e1",
            }}
          >
            POLICY · code-change-only
          </span>
        )}
        {codeChangePolicyAssessment.policyOnlyRequested && (
          <span
            style={{
              fontSize: "10px",
              fontWeight: 700,
              padding: "2px 6px",
              borderRadius: "999px",
              border: `1px solid ${codeChangePolicyAssessment.isCompliant ? "rgba(74, 222, 128, 0.45)" : "rgba(248, 113, 113, 0.5)"}`,
              background: codeChangePolicyAssessment.isCompliant
                ? "rgba(34, 197, 94, 0.15)"
                : "rgba(239, 68, 68, 0.15)",
              color: codeChangePolicyAssessment.isCompliant ? "#86efac" : "#fca5a5",
            }}
          >
            {codeChangePolicyAssessment.isCompliant ? "COMPLIANT" : "범위 보강 필요"}
          </span>
        )}
        {codeChangePolicyAssessment.hasArtifactOnlyRisk && (
          <span
            style={{
              fontSize: "10px",
              fontWeight: 700,
              padding: "2px 6px",
              borderRadius: "999px",
              border: "1px solid rgba(248, 113, 113, 0.5)",
              background: "rgba(239, 68, 68, 0.15)",
              color: "#fca5a5",
            }}
          >
            artifact-only 위험
          </span>
        )}
        {codeChangePolicyAssessment.hasArtifactOnlyGuard && (
          <span
            style={{
              fontSize: "10px",
              fontWeight: 700,
              padding: "2px 6px",
              borderRadius: "999px",
              border: "1px solid rgba(125, 211, 252, 0.4)",
              background: "rgba(14, 165, 233, 0.14)",
              color: "#bae6fd",
            }}
          >
            artifact-only 금지 명시
          </span>
        )}
        {codeChangeDodEvidence?.map((item) => (
          <span
            key={item.key}
            style={{
              fontSize: "10px",
              fontWeight: 700,
              padding: "2px 6px",
              borderRadius: "999px",
              border: `1px solid ${item.passed ? "rgba(74, 222, 128, 0.45)" : "rgba(148, 163, 184, 0.35)"}`,
              background: item.passed ? "rgba(34, 197, 94, 0.15)" : "rgba(148, 163, 184, 0.12)",
              color: item.passed ? "#86efac" : "#cbd5e1",
            }}
          >
            {item.passed ? "PASS" : "대기"} · {item.label}
          </span>
        ))}
      </div>
      {codeChangePolicyAssessment.policyOnlyRequested &&
        !codeChangePolicyAssessment.isCompliant && (
          <p
            style={{
              margin: "6px 0 0",
              fontSize: "10px",
              color: "#fca5a5",
            }}
          >
            코드 변경 범위(파일/모듈/테스트) 또는 프로젝트 소스 파일 변경 DoD가 필요합니다.
          </p>
        )}
    </section>
  );
}
