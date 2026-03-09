import { useState } from "react";

import type { RuntimeOperatingMode } from "@/features/runtime-control/model/runtime-types";

export function useDashboardDirectiveFormState() {
  const [directiveInstruction, setDirectiveInstruction] = useState("");
  const [directiveOperatingMode, setDirectiveOperatingMode] =
    useState<RuntimeOperatingMode>("adaptive");
  const [directiveComplexityWarning, setDirectiveComplexityWarning] = useState<string | null>(null);

  const directiveInstructionTrimmed = directiveInstruction.trim();
  const handleDirectiveInstructionChange = (nextInstruction: string) => {
    setDirectiveInstruction(nextInstruction);
  };

  return {
    directiveComplexityWarning,
    directiveInstruction,
    directiveInstructionTrimmed,
    directiveOperatingMode,
    handleDirectiveInstructionChange,
    setDirectiveComplexityWarning,
    setDirectiveInstruction,
    setDirectiveOperatingMode,
  };
}
