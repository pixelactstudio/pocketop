import { defineConfig } from "vite";

/** Puts the worker of Cloudflare Pages next to the files of the website. */
export default defineConfig({
  publicDir: false,
  build: {
    outDir: "dist/client",
    emptyOutDir: false,
    lib: { entry: "src/worker.ts", formats: ["es"], fileName: () => "_worker.js" },
  },
});
