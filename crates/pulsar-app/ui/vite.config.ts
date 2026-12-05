import { defineConfig } from "vite";

// Tauri expects a fixed dev port and does not want Vite to clear the
// terminal output that carries the Rust build logs.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: "index.html",
        hud: "hud.html",
      },
    },
  },
});
