import { NavLink, Outlet } from "react-router-dom";

const NAV_ITEMS = [
  { to: "/", label: "대시보드", end: true },
  { to: "/agents", label: "에이전트" },
  { to: "/goals", label: "목표 보드" },
  { to: "/logs", label: "커뮤니케이션 로그" },
];

export function RootLayout() {
  return (
    <div className="layout">
      <aside className="sidebar">
        <h1 className="sidebar-title">Virtual AI Agent Company</h1>
        <nav className="sidebar-nav">
          {NAV_ITEMS.map((item) => (
            <NavLink
              key={item.to}
              to={item.to}
              end={item.end}
              className={({ isActive }) =>
                isActive ? "sidebar-link active" : "sidebar-link"
              }
            >
              {item.label}
            </NavLink>
          ))}
        </nav>
      </aside>
      <main className="content">
        <Outlet />
      </main>
    </div>
  );
}
