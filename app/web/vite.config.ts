import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// base: "./" — сборка одинаково открывается и из Tauri (file://), и по http.
export default defineConfig({
  base: "./",
  plugins: [react()],
  resolve: {
    alias: { "@": new URL("./src", import.meta.url).pathname },
  },
  server: { port: 5173, strictPort: true },
  build: { outDir: "dist", sourcemap: false, target: "es2022" },
});
