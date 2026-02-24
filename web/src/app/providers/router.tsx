import { createBrowserRouter, RouterProvider } from "react-router-dom";

import { RootLayout } from "@/app/routes/root";

const router = createBrowserRouter([
  {
    path: "/",
    element: <RootLayout />,
    children: [
      {
        index: true,
        lazy: async () => {
          const module = await import("@/app/routes/dashboard");
          return {
            loader: module.dashboardLoader,
            Component: module.DashboardPage,
          };
        },
      },
      {
        path: "agents",
        lazy: async () => {
          const module = await import("@/app/routes/agents");
          return { Component: module.AgentsPage };
        },
      },
      {
        path: "organization",
        lazy: async () => {
          const module = await import("@/app/routes/organization");
          return { Component: module.OrganizationRoutePage };
        },
      },
      {
        path: "goals",
        lazy: async () => {
          const module = await import("@/app/routes/goals");
          return { Component: module.GoalsPage };
        },
      },
      {
        path: "logs",
        lazy: async () => {
          const module = await import(
            "@/features/communication-log/routes/communication-log-page"
          );
          return { Component: module.CommunicationLogPage };
        },
      },
    ],
  },
]);

export function AppRouterProvider() {
  return <RouterProvider router={router} />;
}
