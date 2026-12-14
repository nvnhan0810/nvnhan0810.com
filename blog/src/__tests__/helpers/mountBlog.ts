/**
 * SINGLE place that knows how to boot the real blog app for UI tests.
 * If the implementation names differ, adjust ONLY this file.
 *
 * Assumed (mirrors wallets/): `src/app/App.vue` + `src/app/router.ts`
 * exporting `createBlogRouter(history)` (fallback: default-exported `router`
 * is NOT supported; routes: `/`, `/posts/:id`, `/shared/:token`, `/admin`).
 * Env: VITE_API_BASE_URL=https://api.example, VITE_SSO_CLIENT_ID unset (=> `blog-web`).
 *
 * Assumed UI contract used by the specs:
 *  - post cards: `<article>`; tag chips: `<button>` / link with the tag text
 *  - admin form labels: "Title", "Short description", "Body", "Tags"
 *    (comma-separated input), "Visibility" radios "Public"/"Private",
 *    select labelled "Status" (options Draft/Published), submit "Save"
 *  - admin card buttons: "Edit", "Delete", "Share", "Copy link", "Revoke";
 *    share dialog has a number input labelled "TTL (minutes)" + confirm "Create link"
 *  - delete confirmation uses `window.confirm`
 */
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { createMemoryHistory } from "vue-router";
import { vi } from "vitest";
import { webcrypto } from "node:crypto";
import { NOW } from "./fixtures";

export interface Boot {
  wrapper: VueWrapper;
  assign: ReturnType<typeof vi.fn>;
}

export async function mountBlog(path: string): Promise<Boot> {
  vi.stubEnv("VITE_API_BASE_URL", "https://api.example");
  vi.stubGlobal("crypto", webcrypto);
  const assign = vi.fn();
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
  await flushPromises();
  await new Promise((r) => setTimeout(r, 0));
  await flushPromises();
  return { wrapper, assign };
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
