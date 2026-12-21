import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import path from "node:path";
import { readFileSync } from "node:fs";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "src"),
    },
  },
  clearScreen: false,
  // Keep legal comments once per chunk instead of repeating the same notice per icon.
  esbuild: { legalComments: "eof" },
  server: {
    fs: { allow: [__dirname, path.resolve(__dirname, "../../assets/guardian")] },
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    target: "es2022",
    sourcemap: false,
    modulePreload: { polyfill: false },
    rollupOptions: {
      output: {
        // Keep shared state outside lazy views so the entry does not preload analytics and UI.
        onlyExplicitManualChunks: true,
        footer: (chunk) => chunk.name === "icons"
          ? `/*!\n${readFileSync(path.resolve(__dirname, "node_modules/lucide-react/LICENSE"), "utf8")}\n*/`
          : "",
        manualChunks(id) {
          if (id.includes("node_modules")) {
            if (/node_modules[\\/](react|react-dom|scheduler)[\\/]/.test(id)) return "react";
            if (/node_modules[\\/]lucide-react[\\/]/.test(id)) return "icons";
            if (/node_modules[\\/]qrcode[\\/]/.test(id)) return "qr";
            if (/node_modules[\\/]@tauri-apps[\\/]/.test(id)) return "tauri";
          }
          if (id.includes("eventsAnalytics") || id.includes("eventsDeepAnalytics") || id.includes("DashboardEvents")) {
            return "analytics";
          }
          if (/[\\/]src[\\/]components[\\/]ui[\\/]/.test(id) && !id.includes("ErrorBoundary")) {
            return "ui-kit";
          }
          if (/[\\/]src[\\/]types[\\/]/.test(id)) {
            return "types";
          }
          return undefined;
        },
      },
    },
  },
});
