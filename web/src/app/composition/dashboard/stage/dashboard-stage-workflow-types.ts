import type { ExecutionStage } from "@/features/runtime-control/model/runtime-stage";

export type StageInboxLevel = "critical" | "attention" | "info";

export type StageInboxItem = {
  id: string;
  stage: ExecutionStage | "BLOCKED";
  level: StageInboxLevel;
  workId: string;
  title: string;
  reason: string;
  rawReason?: string;
  source?: string;
  updatedAt: string;
  fromStage?: string;
  toStage?: string;
  transitionKey?: string;
  requiresUserApproval?: boolean;
  hasRequiredStructuredFields?: boolean;
};
