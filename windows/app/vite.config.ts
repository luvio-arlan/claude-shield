import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import path from "node:path";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "src"),
    },
  },
  clearScreen: false,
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
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes("node_modules")) {
            if (/node_modules[\\/](react|react-dom|scheduler)[\\/]/.test(id)) return "react";
            if (/node_modules[\\/]lucide-react[\\/]/.test(id)) return "icons";
            if (/node_modules[\\/]qrcode[\\/]/.test(id)) return "qr";
            if (/node_modules[\\/]@tauri-apps[\\/]/.test(id)) return "tauri";
          }
          if (id.includes("eventsAnalytics") || id.includes("eventsDeepAnalytics")) {
            return "analytics";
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
