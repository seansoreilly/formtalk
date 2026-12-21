import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  // The content policy blocks data: fonts, so never inline them.
  build: { assetsInlineLimit: 0 },
  server: {
    proxy: {
      "/api": { target: "http://127.0.0.1:8080", ws: true },
      "/samples": "http://127.0.0.1:8080",
    },
  },
});
