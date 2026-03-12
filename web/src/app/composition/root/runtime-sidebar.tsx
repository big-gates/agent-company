import { useNavigate } from "react-router-dom";

import { SidebarProjectTree } from "@/app/composition/root/sidebar-project-tree";

export function RuntimeSidebar() {
  const navigate = useNavigate();

  return (
    <aside id="global-navigation-menu" className="sidebar">
      <button
        type="button"
        className="sidebar-title-btn"
        onClick={() => navigate("/projects")}
      >
        <h1 className="sidebar-title">
          Virtual AI
          <br />
          Agent Company
        </h1>
      </button>

      <SidebarProjectTree onCloseMobile={() => {}} />
    </aside>
  );
}
