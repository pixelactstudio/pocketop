import { createFileRoute } from "@tanstack/react-router";
import { asText, llmsFull } from "#/lib/markdown";

export const Route = createFileRoute("/llms-full.txt")({
  server: { handlers: { GET: async () => asText(await llmsFull()) } },
});
