import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig(({ mode }) => ({
  plugins: [react()],
  clearScreen: false,
  envPrefix: ["VITE_"],
  server: {
    port: 6173,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**", "**/.tools/**", "**/dist-programmer/**"],
    },
  },
  preview: {
    port: 1421,
    strictPort: true,
  },
  build: {
    target: "chrome105",
    sourcemap: false,
    outDir: mode === "programmer" ? "dist-programmer" : "dist",
    rolldownOptions: { input: mode === "programmer" ? "programmer.html" : ["index.html", "bracelet.html"] },
  },
}));
