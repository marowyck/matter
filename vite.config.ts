import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1430, strictPort: true, watch: { ignored: ["**/target/**", "**/src-tauri/**", "**/crates/**"] } },
  build: { target: "chrome120" },
  test: { environment: "jsdom", include: ["src/**/*.test.{ts,tsx}"] },
});
