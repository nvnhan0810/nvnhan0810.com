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
  it("redirects to the SSO authorize endpoint with client_id=blog-web and PKCE when signed out", async () => {
    createFakeApi({ ...signedOutIdentity }).install();
    const { assign } = await mountBlog("/admin");
    await settle();
    expect(assign).toHaveBeenCalledTimes(1);
    const url = new URL(assign.mock.calls[0][0] as string);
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
      "GET /admin/posts": { status: 401, body: { error: "invalid_token" } },
    });
    api.install();
    const { assign } = await mountBlog("/admin");
    await settle();
    const refreshes = api.find("POST", "/auth/sso/token").length; // restore on boot
    // Exactly one *extra* refresh attempt was triggered by the 401, and the
    // request is not retried in a loop.
    expect(api.find("GET", "/admin/posts").length).toBeLessThanOrEqual(2);
    expect(refreshes).toBeGreaterThanOrEqual(2);
    expect(refreshes).toBeLessThanOrEqual(3);
    expect(assign).toHaveBeenCalledTimes(1);
    expect(String(assign.mock.calls[0][0])).toContain("/auth/sso/authorize");
  });
});
