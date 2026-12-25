import { createFileRoute, notFound } from "@tanstack/react-router";
import { asText, markdown, pages } from "#/lib/markdown";

/** Each page of the docs as Markdown, such as `/docs/alerts.md`. */
export const Route = createFileRoute("/docs_/{$}.md")({
  server: {
    handlers: {
      GET: async ({ params }) => {
        const page = pages().find(({ path }) => path === `${params._splat}.md`);
        if (!page) throw notFound();
        return asText(await markdown(page));
      },
    },
  },
});
