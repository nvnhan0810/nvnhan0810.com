import { afterEach, describe, expect, it, vi } from "vitest";
import {
  createFakeApi,
  signedInIdentity,
  signedOutIdentity,
} from "./helpers/fakeApi";
import { mountBlog, settle } from "./helpers/mountBlog";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  sessionStorage.clear();
  document.body.innerHTML = "";
});

describe("admin access", () => {
  it("routes signed-out visitors to login and starts PKCE on sign-in", async () => {
    createFakeApi({ ...signedOutIdentity }).install();
    const { assign, router, wrapper } = await mountBlog("/admin");
    expect(router.currentRoute.value.path).toBe("/login");
    await wrapper.get("section button.primary").trigger("click");
    await vi.waitFor(() => expect(assign).toHaveBeenCalledTimes(1));
    const url = new URL(assign.mock.calls[0][0]);
    expect(url.origin + url.pathname).toBe(
      "https://api.example/auth/sso/authorize",
    );
    expect(url.searchParams.get("client_id")).toBe("blog-web");
    expect(url.searchParams.get("code_challenge")).toMatch(
      /^[A-Za-z0-9_-]{43}$/,
    );
    expect(url.searchParams.get("code_challenge_method")).toBe("S256");
    expect(url.searchParams.get("response_type")).toBe("code");
  });

  it("shows the no-access message on 403 and does not redirect", async () => {
    createFakeApi({
      ...signedInIdentity(),
      "GET /admin/posts": { status: 403, body: { error: "forbidden" } },
    }).install();
    const { wrapper, assign } = await mountBlog("/admin");
    await settle();
    expect(wrapper.text()).toContain(
      "This account does not have access to the blog admin",
    );
    expect(assign).not.toHaveBeenCalled();
  });

  it("sends the Bearer token on admin requests", async () => {
    const api = createFakeApi({
      ...signedInIdentity("access-xyz"),
      "GET /admin/posts": { body: { items: [] } },
    });
    api.install();
    await mountBlog("/admin");
    await settle();
    expect(api.find("GET", "/admin/posts")[0].headers.authorization).toBe(
      "Bearer access-xyz",
    );
  });

  it("on 401 refreshes the token once, then redirects to login", async () => {
    const api = createFakeApi({
      ...signedInIdentity(),
      "POST /auth/sso/revoke": { status: 204 },
      "GET /admin/posts": { status: 401, body: { error: "invalid_token" } },
    });
    api.install();
    const { router } = await mountBlog("/admin");
    await vi.waitFor(() =>
      expect(router.currentRoute.value.path).toBe("/login"),
    );
    expect(api.calls.map((call) => call.path)).toEqual([
      "/auth/sso/token",
      "/auth/me",
      "/admin/posts",
      "/auth/sso/token",
      "/admin/posts",
      "/auth/sso/revoke",
    ]);
  });
});
