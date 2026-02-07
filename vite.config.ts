import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// https://vitejs.dev/config/
export default defineConfig(async () => ({
  plugins: [react()],

  // Prevent "port already in use" from breaking tauri dev.
  server: {
    strictPort: false,
    port: 1420,
  },

  clearScreen: false,
}));
