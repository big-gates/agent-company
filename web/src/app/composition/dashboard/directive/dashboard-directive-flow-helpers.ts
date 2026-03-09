export function isDashboardDirectiveSubmitDisabled({
  directiveInstructionTrimmed,
  hasChiefTarget,
  normalizedWorkdir,
  submitDirectivePending,
}: {
  directiveInstructionTrimmed: string;
  hasChiefTarget: boolean;
  normalizedWorkdir: string;
  submitDirectivePending: boolean;
}) {
  return (
    submitDirectivePending ||
    !directiveInstructionTrimmed ||
    !normalizedWorkdir ||
    !hasChiefTarget
  );
}
