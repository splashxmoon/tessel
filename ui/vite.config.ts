import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

// Another pair of ports lets a second copy run beside the first.
const port = Number(process.env.TESSEL_PORT ?? 5198);

export default defineConfig({
  plugins: [react()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  server: { port: port + 1, strictPort: true, proxy: { "/api": `http://127.0.0.1:${port}` } },
  build: { target: "safari16", chunkSizeWarningLimit: 1500 },
});
