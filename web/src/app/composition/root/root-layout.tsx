import { useEffect } from "react";
import { Outlet, useLocation } from "react-router-dom";

import { RuntimeSidebar } from "@/app/composition/root/runtime-sidebar";
import { useRuntimeAgentStream } from "@/app/composition/root/use-runtime-agent-stream";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";
import { cn } from "@/shared/utils/cn";

export function RootLayout() {
  const isSidebarOpen = useTerminalStore((state) => state.isSidebarOpen);
  const toggleSidebar = useTerminalStore((state) => state.toggleSidebar);
  const workdir = useRuntimeControlStore((state) => state.workdir);
  const loadSettings = useRuntimeControlStore((state) => state.loadSettings);
  const location = useLocation();
  const isDashboardRoute = location.pathname === "/";

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  useRuntimeAgentStream(workdir);

  return (
    <div className={cn("layout", !isSidebarOpen && "sidebar-closed")}>
      <button
        className={cn("hamburger-menu", isSidebarOpen && "open")}
        onClick={toggleSidebar}
        title="메뉴 토글"
        aria-label="메뉴 토글"
        aria-controls="global-navigation-menu"
        aria-expanded={isSidebarOpen}
      >
        <span className="hamburger-bar" />
        <span className="hamburger-bar" />
        <span className="hamburger-bar" />
      </button>

      <RuntimeSidebar />

      <main className={cn("content", isDashboardRoute && "dashboard-content")}>
        <Outlet />
      </main>
    </div>
  );
}
