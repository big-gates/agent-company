import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QueryClientProvider } from "@tanstack/react-query";

import { bootstrapObservability } from "@/app/providers/observability";
import { queryClient } from "@/app/providers/query-client";
import { AppRouterProvider } from "@/app/providers/router";
import { StoreProvider } from "@/app/providers/store-provider";
import "../../../designsystem/dist/web/material3.css";
import "@/app/styles/globals.css";

bootstrapObservability();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <StoreProvider>
      <QueryClientProvider client={queryClient}>
        <AppRouterProvider />
      </QueryClientProvider>
    </StoreProvider>
  </StrictMode>,
);
