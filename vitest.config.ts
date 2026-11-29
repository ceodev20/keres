import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  test: {
    projects: [
      {
        extends: true,
        plugins: [react()],
        test: {
          name: "web",
          environment: "jsdom",
          setupFiles: ["./src/test/setup.ts"],
          include: ["src/**/*.test.{ts,tsx}", "web/src/**/*.test.ts"],
          css: false,
        },
      },
      {
        test: {
          name: "gateway",
          environment: "node",
          include: ["compatibility/**/*.test.ts"],
        },
      },
    ],
  },
});
