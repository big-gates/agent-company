import { useEffect } from "react";

const APP_NAME = "Virtual AI Agent Company";

export function usePageTitle(pageTitle: string) {
  useEffect(() => {
    document.title = `${pageTitle} | ${APP_NAME}`;
  }, [pageTitle]);
}
