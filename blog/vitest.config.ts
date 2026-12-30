import { defineConfig, mergeConfig } from "vitest/config";
import vite from "./vite.config.ts";
export default mergeConfig(
  vite,
  defineConfig({
    test: {
      environment: "jsdom",
      maxWorkers: 2,
      setupFiles: ["./src/__tests__/setup.ts"],
    },
  }),
);
