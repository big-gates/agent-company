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
            path: ":projectId/kanban",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/project-kanban-page"
              );
              return { Component: m.ProjectKanbanPage };
            },
          },
          {
            path: ":projectId/learning",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/agent-learning-page"
              );
              return { Component: m.AgentLearningPage };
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
          {
            path: ":projectId/proposals/:proposalId",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/proposal-detail-page"
              );
              return { Component: m.ProposalDetailPage };
            },
          },
          {
            path: ":projectId/settings",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/project-settings-page"
              );
              return { Component: m.ProjectSettingsPage };
            },
          },
          {
            path: ":projectId/integrations",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/project-integrations-page"
              );
              return { Component: m.ProjectIntegrationsPage };
            },
          },
          {
            path: ":projectId/evolution",
            lazy: async () => {
              const m = await import(
                "@/features/projects/routes/self-evolution-page"
              );
              return { Component: m.SelfEvolutionPage };
            },
          },
        ],
      },
    ],
  },
]);

export function AppRouterProvider() {
  return <RouterProvider router={router} />;
}
