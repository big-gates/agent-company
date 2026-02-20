import { useEffect, useRef, useState } from "react";
import { NavLink, Outlet, useLocation } from "react-router-dom";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import { getRuntimeWebSocketUrl } from "@/features/runtime-control/api/runtime-api";
import { RuntimeControlPanel } from "@/features/runtime-control/ui/runtime-control-panel";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { cn } from "@/shared/utils/cn";

function extractWorkdirLabel(path: string) {
  const normalized = path.replace(/\\/g, "/");
  const segments = normalized.split("/").filter(Boolean);
  return segments[segments.length - 1] ?? path;
}

function isRuntimeAgentStreamMessage(
  value: unknown,
): value is {
  type: "runtime:agent_stream";
  payload: {
    workdir: string;
    agent: string;
    stream: "stdout" | "stderr" | "system";
    content: string;
  };
} {
  if (!value || typeof value !== "object") {
    return false;
  }

  if (!("type" in value) || value.type !== "runtime:agent_stream") {
    return false;
  }

  if (!("payload" in value) || !value.payload || typeof value.payload !== "object") {
    return false;
  }

  const payload = value.payload;
  return (
    "workdir" in payload &&
    typeof payload.workdir === "string" &&
    "agent" in payload &&
    typeof payload.agent === "string" &&
    "stream" in payload &&
    typeof payload.stream === "string" &&
    "content" in payload &&
    typeof payload.content === "string"
  );
}

export function RootLayout() {
  const { isSidebarOpen, toggleSidebar, appendLog } = useTerminalStore();
  const {
    workdir,
    workdirs,
    settingsPath,
    settingsLoaded,
    settingsError,
    setWorkdir,
    addWorkdir,
    removeWorkdir,
    loadSettings,
  } = useRuntimeControlStore();
  const location = useLocation();
  const isDashboardRoute = location.pathname === "/";
  const [newWorkdir, setNewWorkdir] = useState("");
  const [workdirError, setWorkdirError] = useState("");
  const [runtimePopover, setRuntimePopover] = useState<{
    workdir: string;
  } | null>(null);
  const runtimePopoverRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!isSidebarOpen) {
      return;
    }

    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (runtimePopover) {
          setRuntimePopover(null);
          return;
        }

        toggleSidebar();
      }
    };

    window.addEventListener("keydown", handleEscape);
    return () => window.removeEventListener("keydown", handleEscape);
  }, [isSidebarOpen, runtimePopover, toggleSidebar]);

  useEffect(() => {
    if (isSidebarOpen) {
      return;
    }

    setRuntimePopover(null);
  }, [isSidebarOpen]);

  useEffect(() => {
    if (!runtimePopover) {
      return;
    }

    if (!workdirs.includes(runtimePopover.workdir)) {
      setRuntimePopover(null);
    }
  }, [runtimePopover, workdirs]);

  useEffect(() => {
    if (!runtimePopover) {
      return;
    }

    const handleOutsidePointer = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (!target) {
        return;
      }

      if (runtimePopoverRef.current?.contains(target)) {
        return;
      }

      const trigger = (event.target as HTMLElement).closest(
        "[data-runtime-settings-button]",
      );
      if (trigger) {
        return;
      }

      setRuntimePopover(null);
    };

    window.addEventListener("mousedown", handleOutsidePointer);
    return () => window.removeEventListener("mousedown", handleOutsidePointer);
  }, [runtimePopover]);

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  useEffect(() => {
    const normalizedWorkdir = workdir.trim();
    if (!normalizedWorkdir) {
      return;
    }

    let isStaleConnection = false;
    const socket = new WebSocket(getRuntimeWebSocketUrl());

    socket.onopen = () => {
      if (isStaleConnection) {
        return;
      }

      socket.send(
        JSON.stringify({
          type: "runtime:subscribe",
          workdir: normalizedWorkdir,
        }),
      );
    };

    socket.onmessage = (event) => {
      if (isStaleConnection) {
        return;
      }

      try {
        const parsed = JSON.parse(String(event.data)) as unknown;
        if (!isRuntimeAgentStreamMessage(parsed)) {
          return;
        }

        // Server-side websocket subscription already filters by workdir.
        appendLog(parsed.payload.agent, parsed.payload.content);
      } catch {
        // no-op
      }
    };

    return () => {
      isStaleConnection = true;
      socket.close();
    };
  }, [appendLog, workdir]);

  const closeSidebarOnMobile = () => {
    if (window.innerWidth < 1080 && isSidebarOpen) {
      toggleSidebar();
    }
  };

  const openRuntimeSettings = (targetWorkdir: string) => {
    setWorkdir(targetWorkdir);
    setRuntimePopover({ workdir: targetWorkdir });
  };

  const handleAddWorkdir = (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();

    const normalized = newWorkdir.trim();
    if (!normalized) {
      setWorkdirError("경로를 입력해 주세요.");
      return;
    }

    addWorkdir(normalized);
    setNewWorkdir("");
    setWorkdirError("");
  };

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
          <NavLink
            to="/"
            end
            className={({ isActive }) => cn("sidebar-link", isActive && "active")}
            onClick={closeSidebarOnMobile}
          >
            Dashboard
          </NavLink>
          <NavLink
            to="/agents"
            className={({ isActive }) => cn("sidebar-link", isActive && "active")}
            onClick={closeSidebarOnMobile}
          >
            Agents
          </NavLink>
          <NavLink
            to="/organization"
            className={({ isActive }) => cn("sidebar-link", isActive && "active")}
            onClick={closeSidebarOnMobile}
          >
            Organization
          </NavLink>
          <NavLink
            to="/goals"
            className={({ isActive }) => cn("sidebar-link", isActive && "active")}
            onClick={closeSidebarOnMobile}
          >
            Goals
          </NavLink>
          <NavLink
            to="/logs"
            className={({ isActive }) => cn("sidebar-link", isActive && "active")}
            onClick={closeSidebarOnMobile}
          >
            Logs
          </NavLink>
        </nav>

        <section className="sidebar-workdirs">
          <div className="sidebar-workdirs-header">
            <h2>Working Dirs</h2>
            <span>{workdirs.length}</span>
          </div>

          {settingsLoaded && settingsPath ? (
            <p className="sidebar-workdir-meta" title={settingsPath}>
              settings: {settingsPath}
            </p>
          ) : null}
          {!settingsLoaded ? (
            <p className="sidebar-workdir-meta">설정 파일 로드 중...</p>
          ) : null}
          {settingsError ? <p className="sidebar-workdir-error">{settingsError}</p> : null}

          <form className="sidebar-workdir-form" onSubmit={handleAddWorkdir}>
            <input
              className="sidebar-workdir-input"
              value={newWorkdir}
              onChange={(event) => {
                setNewWorkdir(event.target.value);
                if (workdirError) {
                  setWorkdirError("");
                }
              }}
              placeholder="/Users/you/service-a"
            />
            <button className="sidebar-workdir-add" type="submit">
              추가
            </button>
          </form>

          {workdirError ? <p className="sidebar-workdir-error">{workdirError}</p> : null}

          {workdirs.length === 0 ? (
            <p className="sidebar-workdir-empty">등록된 워킹 디렉토리가 없습니다.</p>
          ) : (
            <ul className="sidebar-workdir-list">
              {workdirs.map((item) => {
                const active = item === workdir;

                return (
                  <li
                    key={item}
                    className={cn("sidebar-workdir-item", active && "active")}
                  >
                    <button
                      type="button"
                      className="sidebar-workdir-select"
                      onClick={() => {
                        setWorkdir(item);
                        closeSidebarOnMobile();
                      }}
                      title={item}
                    >
                      <span className="sidebar-workdir-name">{extractWorkdirLabel(item)}</span>
                      <span className="sidebar-workdir-path">{item}</span>
                    </button>

                    <div className="sidebar-workdir-actions">
                      <button
                        type="button"
                        data-runtime-settings-button
                        className={cn(
                          "sidebar-workdir-settings",
                          runtimePopover?.workdir === item && "active",
                        )}
                        onClick={(event) => {
                          event.stopPropagation();
                          openRuntimeSettings(item);
                        }}
                        title="Runtime Control 열기"
                        aria-label={`${item} runtime control 열기`}
                        aria-expanded={runtimePopover?.workdir === item}
                      >
                        설정
                      </button>

                      <button
                        type="button"
                        className="sidebar-workdir-delete"
                        onClick={() => {
                          removeWorkdir(item);
                          setRuntimePopover((previous) =>
                            previous?.workdir === item ? null : previous,
                          );
                        }}
                        title="목록에서 제거"
                        aria-label={`${item} 제거`}
                      >
                        삭제
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </section>
      </aside>

      {runtimePopover ? (
        <div
          className="sidebar-runtime-popover"
          ref={runtimePopoverRef}
        >
          <RuntimeControlPanel
            className="sidebar-runtime-panel"
            workdir={runtimePopover.workdir}
            onClose={() => setRuntimePopover(null)}
          />
        </div>
      ) : null}

      <main className={cn("content", isDashboardRoute && "dashboard-content")}>
        <Outlet />
      </main>
    </div>
  );
}
