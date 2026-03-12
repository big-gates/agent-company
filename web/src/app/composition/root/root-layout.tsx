import { useEffect } from "react";
import { Outlet, useLocation } from "react-router-dom";

import { RuntimeSidebar } from "@/app/composition/root/runtime-sidebar";
import { useRuntimeAgentStream } from "@/app/composition/root/use-runtime-agent-stream";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";
import { cn } from "@/shared/utils/cn";

export function RootLayout() {
  const workdir = useRuntimeControlStore((state) => state.workdir);
  const loadSettings = useRuntimeControlStore((state) => state.loadSettings);
  const location = useLocation();
  const isDashboardRoute = location.pathname === "/";

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  useRuntimeAgentStream(workdir);

  return (
    <div className="layout">
      <RuntimeSidebar />

      <main className={cn("content", isDashboardRoute && "dashboard-content")}>
        <Outlet />
      </main>
    </div>
  );
}
