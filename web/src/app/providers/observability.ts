import { initSentry } from "@/shared/lib/sentry/init-sentry";
import { initWebTelemetry } from "@/shared/lib/telemetry/init-otel";

let initialized = false;

export function bootstrapObservability() {
  if (initialized) {
    return;
  }

  initSentry();
  initWebTelemetry();
  initialized = true;
}
