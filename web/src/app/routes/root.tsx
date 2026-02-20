import { useEffect } from "react";
import { NavLink, Outlet, useLocation } from "react-router-dom";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import { cn } from "@/shared/utils/cn";

const NAV_ITEMS = [
  { to: "/", label: "대시보드", end: true },
  { to: "/agents", label: "에이전트" },
  { to: "/goals", label: "목표 보드" },
  { to: "/logs", label: "커뮤니케이션 로그" },
];

export function RootLayout() {
  const { isSidebarOpen, toggleSidebar } = useTerminalStore();
  const location = useLocation();
  const isDashboardRoute = location.pathname === "/";

  useEffect(() => {
    if (!isSidebarOpen) {
      return;
    }

    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        toggleSidebar();
      }
    };

    window.addEventListener("keydown", handleEscape);
    return () => window.removeEventListener("keydown", handleEscape);
  }, [isSidebarOpen, toggleSidebar]);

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

      <aside
        id="global-navigation-menu"
        className={cn("sidebar", !isSidebarOpen && "hidden")}
      >
        <h1 className="sidebar-title">Virtual AI<br />Agent Company</h1>
        <nav className="sidebar-nav">
          {NAV_ITEMS.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.end}
              className={({ isActive }) =>
                isActive ? "sidebar-link active" : "sidebar-link"
              }
              onClick={() => {
                // On mobile, close sidebar after navigation
                if (window.innerWidth < 1080 && isSidebarOpen) {
                  toggleSidebar();
                }
              }}
            >
              {item.label}
            </NavLink>
          ))}
        </nav>
      </aside>
      <main className={cn("content", isDashboardRoute && "dashboard-content")}>
        <Outlet />
      </main>
    </div>
  );
}
