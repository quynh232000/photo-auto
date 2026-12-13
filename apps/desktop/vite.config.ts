/**
 * @module vite.config
 * Cấu hình Vite cho UI desktop: React, Tailwind v4, alias `@/*` → `src/*`.
 * Cổng dev cố định 1420 (khớp `devUrl` trong `src-tauri/tauri.conf.json`); không mở ra mạng LAN.
 */
import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: "127.0.0.1" },
  build: { target: "es2022" },
});
