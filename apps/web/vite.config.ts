import tailwindcss from "@tailwindcss/vite";
import { tanstackStart } from "@tanstack/react-start/plugin/vite";
import react from "@vitejs/plugin-react";
import { remarkMdxMermaid } from "fumadocs-core/mdx-plugins/remark-mdx-mermaid";
import { fumadocsMdx } from "fumadocs-mdx/vite";
import { defineConfig } from "vite";

export default defineConfig({
  resolve: { tsconfigPaths: true },
  // The pages of the docs are in the `docs` directory of the repository.
  server: { fs: { allow: ["../.."] } },
  // mermaid has a few large parts, which only load on pages with a diagram.
  build: { chunkSizeWarningLimit: 2000 },
  plugins: [
    fumadocsMdx({ globalOptions: { mdxOptions: { remarkPlugins: [remarkMdxMermaid] } } }),
    tailwindcss(),
    tanstackStart({
      // Every page becomes a file. There is no server.
      prerender: { enabled: true, crawlLinks: true, failOnError: true },
      pages: [
        { path: "/" },
        { path: "/download" },
        { path: "/frontends" },
        { path: "/docs" },
        { path: "/404", prerender: { outputPath: "/404.html" } },
        { path: "/api/search" },
      ],
    }),
    react(),
  ],
});
