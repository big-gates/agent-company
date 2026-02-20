import { createBrowserRouter, RouterProvider } from "react-router-dom";

import { AgentsPage } from "@/app/routes/agents";
import { DashboardPage, dashboardLoader } from "@/app/routes/dashboard";
import { GoalsPage } from "@/app/routes/goals";
import { OrganizationRoutePage } from "@/app/routes/organization";
import { RootLayout } from "@/app/routes/root";
import { CommunicationLogPage } from "@/features/communication-log/routes/communication-log-page";

const router = createBrowserRouter([
  {
    path: "/",
    element: <RootLayout />,
    children: [
      {
        index: true,
        loader: dashboardLoader,
        element: <DashboardPage />,
      },
      {
        path: "agents",
        element: <AgentsPage />,
      },
      {
        path: "organization",
        element: <OrganizationRoutePage />,
      },
      {
        path: "goals",
        element: <GoalsPage />,
      },
      {
        path: "logs",
        element: <CommunicationLogPage />,
      },
    ],
  },
]);

export function AppRouterProvider() {
  return <RouterProvider router={router} />;
}
