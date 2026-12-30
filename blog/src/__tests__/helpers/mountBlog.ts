import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { createMemoryHistory, type Router } from "vue-router";
import { afterEach, vi } from "vitest";
import { webcrypto } from "node:crypto";
import { API, NOW } from "./fixtures";

// Cold Vue route imports can exceed the default timeout on shared CI runners.
const PAGE_TIMEOUT_MS = 30_000;
vi.setConfig({ testTimeout: PAGE_TIMEOUT_MS, hookTimeout: PAGE_TIMEOUT_MS });

let mounted: VueWrapper | undefined;
afterEach(() => {
  mounted?.unmount();
  mounted = undefined;
  vi.restoreAllMocks();
});
export interface Boot {
  wrapper: VueWrapper;
  router: Router;
  assign: ReturnType<typeof vi.fn<(url: string) => void>>;
}

export async function mountBlog(path: string): Promise<Boot> {
  vi.stubEnv("VITE_API_BASE_URL", API);
  vi.stubGlobal("crypto", webcrypto);
  const assign = vi.fn<(url: string) => void>();
  vi.stubGlobal("location", {
    ...window.location,
    origin: "http://localhost:3000",
    assign,
  });
  const { default: App } = await import("../../app/App.vue");
  const { createBlogRouter } = await import("../../app/router");
  const router = createBlogRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const wrapper = mount(App, {
    global: { plugins: [router] },
    attachTo: document.body,
  });
  mounted = wrapper;
  await flushPromises();
  await new Promise((r) => setTimeout(r, 0));
  await flushPromises();
  return { wrapper, assign, router };
}

export async function settle(): Promise<void> {
  await flushPromises();
  await new Promise((r) => setTimeout(r, 0));
  await flushPromises();
}

export function freezeTime(): void {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
}
