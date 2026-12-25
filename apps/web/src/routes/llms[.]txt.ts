import { createFileRoute } from "@tanstack/react-router";
import { asText, llms } from "#/lib/markdown";

/** The list of all pages for language models, see https://llmstxt.org. */
export const Route = createFileRoute("/llms.txt")({
  server: { handlers: { GET: () => asText(llms()) } },
});
