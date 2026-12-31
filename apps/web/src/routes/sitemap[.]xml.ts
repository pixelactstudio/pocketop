import { createFileRoute } from "@tanstack/react-router";
import { pages } from "#/lib/markdown";
import { SITE } from "#/lib/site";

/** Every page that search engines should know. The Markdown files are left out: they are copies. */
export const Route = createFileRoute("/sitemap.xml")({
  server: {
    handlers: {
      GET: () => {
        const paths = ["/", "/download", "/faces", "/privacy", ...pages().map((page) => page.url)];
        const urls = paths.map((path) => `  <url><loc>${SITE}${path}</loc></url>\n`).join("");
        return new Response(
          `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}</urlset>\n`,
          { headers: { "Content-Type": "application/xml" } },
        );
      },
    },
  },
});
