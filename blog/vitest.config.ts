import { defineConfig, mergeConfig } from "vitest/config";
import vite from "./vite.config.ts";
export default mergeConfig(
  vite,
  defineConfig({
    test: {
      passWithNoTests: true,
      environment: "jsdom",
      setupFiles: ["./src/__tests__/setup.ts"],
    },
  }),
);
