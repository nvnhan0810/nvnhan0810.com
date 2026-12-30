import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createFakeApi, signedInIdentity } from "./helpers/fakeApi";
import {
  activeShare,
  adminPost,
  expiredShare,
  type AdminPost,
} from "./helpers/fixtures";
import { freezeTime, mountBlog, settle } from "./helpers/mountBlog";

async function adminWith(items: AdminPost[]) {
  createFakeApi({
    ...signedInIdentity(),
    "GET /admin/posts": { body: { items } },
  }).install();
  const boot = await mountBlog("/admin");
  await settle();
  return boot.wrapper.findAll("article");
}

beforeEach(freezeTime);
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  document.body.innerHTML = "";
});

describe("admin cards", () => {
  it("public + draft shows Public and Draft badges", async () => {
    const [card] = await adminWith([
      adminPost(1, { visibility: "public", status: "draft" }),
    ]);
    expect(card.text()).toContain("Public");
    expect(card.text()).toContain("Draft");
    expect(card.text()).not.toContain("Private");
  });

  it("public + published shows Public and Published badges", async () => {
    const [card] = await adminWith([
      adminPost(1, { visibility: "public", status: "published" }),
    ]);
    expect(card.text()).toContain("Public");
    expect(card.text()).toContain("Published");
    expect(card.text()).not.toContain("Draft");
  });

  it("private shows Private and no draft/published badge", async () => {
    const [card] = await adminWith([
      adminPost(1, { visibility: "private", status: null }),
    ]);
    expect(card.text()).toContain("Private");
    expect(card.text()).not.toMatch(/Draft|Published|Public/);
  });

  it('active share shows "Share expires in …" using the fixed clock', async () => {
    const [card] = await adminWith([
      adminPost(1, {
        visibility: "private",
        status: null,
        share: activeShare(90),
      }),
    ]);
    expect(card.text()).toMatch(/Share expires in\s+1\s*h\s*30\s*m/);
  });

  it('expired share shows "Share expired"', async () => {
    const [card] = await adminWith([
      adminPost(1, {
        visibility: "private",
        status: null,
        share: expiredShare(),
      }),
    ]);
    expect(card.text()).toContain("Share expired");
    expect(card.text()).not.toContain("Share expires in");
  });

  it("private post without a share shows neither share message", async () => {
    const [card] = await adminWith([
      adminPost(1, { visibility: "private", status: null, share: null }),
    ]);
    expect(card.text()).not.toContain("Share expire");
  });
});
