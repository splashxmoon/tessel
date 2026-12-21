import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  server: { port: 5199, strictPort: true, proxy: { "/api": "http://127.0.0.1:5198" } },
  build: { target: "safari16", chunkSizeWarningLimit: 1500 },
});
