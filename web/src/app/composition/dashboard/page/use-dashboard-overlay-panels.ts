import { type QueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";

import { getRuntimeAgentGuidelines } from "@/features/runtime-control/api/runtime-api";
import { queryKeys } from "@/shared/api/query-keys";

type UseDashboardOverlayPanelsParams = {
  normalizedWorkdir: string;
  queryClient: QueryClient;
};

export function useDashboardOverlayPanels({
  normalizedWorkdir,
  queryClient,
}: UseDashboardOverlayPanelsParams) {
  const [isAddPanelOpen, setAddPanelOpen] = useState(false);
  const [isOrgPanelOpen, setOrgPanelOpen] = useState(false);
  const [isLogTerminalOpen, setIsLogTerminalOpen] = useState(false);

  const toggleAddPanel = useCallback(() => {
    setAddPanelOpen((previous) => {
      const nextOpen = !previous;
      if (nextOpen && normalizedWorkdir) {
        void queryClient.fetchQuery({
          queryKey: queryKeys.runtime.agentGuidelines(normalizedWorkdir),
          queryFn: () => getRuntimeAgentGuidelines(normalizedWorkdir),
          staleTime: 0,
        }).catch(() => undefined);
      }

      return nextOpen;
    });
  }, [normalizedWorkdir, queryClient]);

  const closeAddPanel = useCallback(() => {
    setAddPanelOpen(false);
  }, []);

  const toggleOrganization = useCallback(() => {
    setOrgPanelOpen((previous) => !previous);
  }, []);

  const closeOrganization = useCallback(() => {
    setOrgPanelOpen(false);
  }, []);

  const openLogTerminal = useCallback(() => {
    setIsLogTerminalOpen(true);
  }, []);

  const closeLogTerminal = useCallback(() => {
    setIsLogTerminalOpen(false);
  }, []);

  return {
    closeAddPanel,
    closeLogTerminal,
    closeOrganization,
    isAddPanelOpen,
    isLogTerminalOpen,
    isOrgPanelOpen,
    openLogTerminal,
    toggleAddPanel,
    toggleOrganization,
  };
}
