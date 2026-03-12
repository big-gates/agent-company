import {
  Navigate,
  createBrowserRouter,
  RouterProvider,
} from "react-router-dom";

import { RootLayout } from "@/app/routes/root";

const router = createBrowserRouter([
  {
    path: "/",
    element: <RootLayout />,
    children: [
      {
        index: true,
        element: <Navigate to="/projects" replace />,
      },
      {
        path: "projects",
        children: [
          {
            index: true,
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/project-list-page"
              );
              return { Component: m.ProjectListPage };
            },
          },
          {
            path: ":projectId",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/project-dashboard-page"
              );
              return { Component: m.ProjectDashboardPage };
            },
          },
          {
            path: ":projectId/graph",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/project-graph-page"
              );
              return { Component: m.ProjectGraphPage };
            },
          },
          {
            path: ":projectId/departments/:deptId",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/department-detail-page"
              );
              return { Component: m.DepartmentDetailPage };
            },
          },
          {
            path: ":projectId/proposals",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/proposal-list-page"
              );
              return { Component: m.ProposalListPage };
            },
          },
        ],
      },
      // Legacy routes — redirect to projects
      {
        path: "dashboard",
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
