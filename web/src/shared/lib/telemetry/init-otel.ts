import { ZoneContextManager } from "@opentelemetry/context-zone";
import { BatchSpanProcessor, ConsoleSpanExporter } from "@opentelemetry/sdk-trace-base";
import { WebTracerProvider } from "@opentelemetry/sdk-trace-web";

let initialized = false;

export function initWebTelemetry() {
  if (initialized) {
    return;
  }

  const provider = new WebTracerProvider();

  provider.addSpanProcessor(
    new BatchSpanProcessor(new ConsoleSpanExporter()),
  );

  provider.register({
    contextManager: new ZoneContextManager(),
  });

  initialized = true;
}
