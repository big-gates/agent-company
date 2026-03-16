import { Outlet } from "react-router-dom";

import { RuntimeSidebar } from "@/app/composition/root/runtime-sidebar";

export function RootLayout() {
  return (
    <div className="layout">
      <RuntimeSidebar />

      <main className="content">
        <Outlet />
      </main>
    </div>
  );
}
