import { setDefaultAutoSelectFamilyAttemptTimeout } from "node:net";
import tailwindcss from "@tailwindcss/vite";
import { tanstackStart } from "@tanstack/react-start/plugin/vite";
import react from "@vitejs/plugin-react";
import { remarkMdxMermaid } from "fumadocs-core/mdx-plugins/remark-mdx-mermaid";
import { globSync } from "node:fs";
import { fumadocsMdx } from "fumadocs-mdx/vite";
import { defineConfig } from "vite";

// Prerendering asks its own server, which can be busy for longer than the 250 ms that Node.js waits.
setDefaultAutoSelectFamilyAttemptTimeout(30_000);

export default defineConfig({
  resolve: { tsconfigPaths: true },
  // The pages of the docs are in the `docs` directory of the repository.
  server: { fs: { allow: ["../.."] } },
  // mermaid has a few large parts, which only load on pages with a diagram.
  build: { chunkSizeWarningLimit: 2000 },
  // PostHog fetches the source maps to show where an error happened. The source is public anyway.
  environments: { client: { build: { sourcemap: true } } },
  plugins: [
    fumadocsMdx({ globalOptions: { mdxOptions: { remarkPlugins: [remarkMdxMermaid] } } }),
    tailwindcss(),
    tanstackStart({
      // Every page becomes a file. The only server code is `src/worker.ts`.
      // `download.html`, not `download/index.html`: Cloudflare sends all links to the second on to `/download/`.
      prerender: { enabled: true, crawlLinks: true, failOnError: true, autoSubfolderIndex: false },
      pages: [
        { path: "/" },
        { path: "/download" },
        { path: "/faces" },
        { path: "/privacy" },
        { path: "/docs" },
        { path: "/404", prerender: { outputPath: "/404.html" } },
        { path: "/api/search" },
        { path: "/sitemap.xml" },
        { path: "/.well-known/security.txt" },
        { path: "/llms.txt" },
        { path: "/llms-full.txt" },
        ...globSync("*.md", { cwd: "../../docs" }).map((file) => ({ path: `/docs/${file}` })),
      ],
    }),
    react(),
  ],
});
