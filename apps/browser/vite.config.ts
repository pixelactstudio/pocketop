import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// Where `pocketop web` runs while the page is worked on.
const server = process.env.POCKETOP_WEB ?? 'http://127.0.0.1:7678';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: {
    // The server's content security policy allows no `data:` fonts.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    license: { fileName: 'licenses.txt' },
  },
  server: {
    proxy: {
      // The server takes a login or a socket only when Origin and Host are its own.
      '/api': { target: server, ws: true, changeOrigin: true, headers: { origin: server } },
    },
  },
});
