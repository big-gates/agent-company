import type { BlockedGuide, BlockedReasonCode } from "./dashboard-blocked-guide-types";
import type { StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow-core";

export interface BlockedGuideContext {
  item: StageInboxItem;
  reasonCode: BlockedReasonCode;
  reasonSummary: string;
  transitionLabel: string;
  workTitle: string;
}

interface BlockedGuideDefinition {
  typeLabel: string;
  headline: string;
  businessCause: string;
  actions: string[];
  templateHeader: string;
  templateLines: string[];
}

function buildBlockedDirectiveTemplate(
  header: string,
  context: BlockedGuideContext,
  lines: string[],
) {
  return `[${header}] ${context.workTitle}
- workId: ${context.item.workId}
- 차단 전환: ${context.transitionLabel}
- 차단 사유: ${context.reasonSummary}
${lines.map((line) => `- ${line}`).join("\n")}`;
}

export function createBlockedGuide(
  context: BlockedGuideContext,
  definition: BlockedGuideDefinition,
): BlockedGuide {
  return {
    typeLabel: definition.typeLabel,
    headline: definition.headline,
    businessCause: definition.businessCause,
    reasonSummary: context.reasonSummary,
    actions: definition.actions,
    directiveTemplate: buildBlockedDirectiveTemplate(
      definition.templateHeader,
      context,
      definition.templateLines,
    ),
  };
}
