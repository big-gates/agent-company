import { z } from "zod";

export const agentFormSchema = z.object({
  type: z.enum(["claude", "gemini", "codex"]),
  displayName: z.string().min(2, "표시 이름은 2자 이상이어야 합니다."),
  personaSummary: z
    .string()
    .min(10, "페르소나 요약은 10자 이상이어야 합니다.")
    .max(200, "페르소나 요약은 200자 이하여야 합니다."),
  orgLevel: z.enum(["orchestrator", "worker"]),
  roleName: z.string().min(2, "역할 이름은 2자 이상이어야 합니다."),
  primaryGoal: z.string().min(5, "주요 목표는 5자 이상이어야 합니다."),
  /** Phase 59: optional model override (empty string = no override) */
  modelOverride: z.string().optional(),
  /** P4: domain specialization (empty string = no domain) */
  domain: z.string().optional(),
});

export type AgentFormValues = z.infer<typeof agentFormSchema>;
