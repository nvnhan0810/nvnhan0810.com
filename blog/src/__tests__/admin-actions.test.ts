import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { VueWrapper } from "@vue/test-utils";
import { createFakeApi, signedInIdentity } from "./helpers/fakeApi";
import { activeShare, adminPost, type AdminPost } from "./helpers/fixtures";
import { controlByLabel } from "./helpers/form";
import { freezeTime, mountBlog, settle } from "./helpers/mountBlog";

let api: ReturnType<typeof createFakeApi>;
let wrapper: VueWrapper;
const writeText = vi.fn().mockResolvedValue(undefined);

async function open(items: AdminPost[]) {
  api = createFakeApi({
    ...signedInIdentity(),
    "GET /admin/posts": { body: { items } },
    "GET /admin/posts/1": { body: items[0] },
    "PUT /admin/posts/1": { body: items[0] },
    "DELETE /admin/posts/1": { status: 204 },
    "POST /admin/posts/1/share": {
      status: 201,
      body: {
        token: "new-token",
        expires_at: "2026-12-14T12:00:00.000Z",
        path: "/shared/new-token",
      },
    },
    "DELETE /admin/posts/1/share": { status: 204 },
  });
  api.install();
  ({ wrapper } = await mountBlog("/admin"));
  await settle();
}
const click = async (re: RegExp, root: VueWrapper = wrapper) => {
  const el = root.findAll("button, a").find((b) => re.test(b.text().trim()));
  if (!el) throw new Error(`no control matching ${re}`);
  await el.trigger("click");
  await settle();
};
const openSharePanel = () => click(/^Share$/);
const setTtl = (minutes: number) =>
  wrapper.get<HTMLInputElement>('input[type="number"]').setValue(minutes);
const createLink = () => click(/^Create link$/);
const privatePost = (share: AdminPost["share"] = null) =>
  adminPost(1, { visibility: "private", status: null, share });

beforeEach(() => {
  freezeTime();
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
  writeText.mockClear();
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  document.body.innerHTML = "";
});

describe("create / edit / delete", () => {
  it("edit sends PUT with the full body", async () => {
    await open([
      adminPost(1, {
        title: "Old",
        short_description: "S",
        body: "B",
        tags: ["a"],
      }),
    ]);
    await click(/^Edit$/);
    await vi.waitFor(() => expect(wrapper.find("form").exists()).toBe(true));
    await controlByLabel(wrapper, "Title").setValue("New title");
    await click(/^Save$/);
    const [put] = api.find("PUT", "/admin/posts/1");
    expect(put.body).toMatchObject({
      title: "New title",
      short_description: "S",
      body: "B",
      tags: ["a"],
      visibility: "public",
      status: "published",
    });
  });

  it("delete asks for confirmation, then sends DELETE", async () => {
    await open([adminPost(1)]);
    const confirm = vi
      .spyOn(window, "confirm")
      .mockReturnValueOnce(false)
      .mockReturnValueOnce(true);
    await click(/^Delete$/);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(api.find("DELETE", "/admin/posts/1")).toHaveLength(0);
    await click(/^Delete$/);
    expect(api.find("DELETE", "/admin/posts/1")).toHaveLength(1);
  });
});

describe("sharing", () => {
  it("uses ttl_minutes 120 by default", async () => {
    await open([privatePost()]);

    await openSharePanel();
    await createLink();
    const [req] = api.find("POST", "/admin/posts/1/share");
    expect(req.body).toEqual({ ttl_minutes: 120 });
  });

  it.each([0, 10081])("rejects ttl %d on the client", async (ttl) => {
    await open([privatePost()]);

    await openSharePanel();
    await setTtl(ttl);
    await createLink();
    expect(api.find("POST", "/admin/posts/1/share")).toHaveLength(0);
    expect(wrapper.find('[role="alert"], .error, [data-error]').exists()).toBe(
      true,
    );
  });

  it.each([1, 10080])("accepts boundary ttl %d", async (ttl) => {
    await open([privatePost()]);

    await openSharePanel();
    await setTtl(ttl);
    await createLink();
    expect(api.find("POST", "/admin/posts/1/share")[0].body).toEqual({
      ttl_minutes: ttl,
    });
  });

  it("copy link writes ${origin}/shared/<token> to the clipboard", async () => {
    await open([privatePost(activeShare(60, "abc123"))]);
    await click(/^Copy link$/);
    expect(writeText).toHaveBeenCalledWith(
      `${window.location.origin}/shared/abc123`,
    );
  });

  it("revoke sends DELETE /admin/posts/{id}/share", async () => {
    await open([privatePost(activeShare(60))]);
    vi.spyOn(window, "confirm").mockReturnValue(true);
    await click(/^Revoke$/);
    expect(api.find("DELETE", "/admin/posts/1/share")).toHaveLength(1);
  });

  it("shows a message when the post is not private (409)", async () => {
    await open([privatePost()]);
    api.set("POST /admin/posts/1/share", {
      status: 409,
      body: { error: "post_not_private" },
    });

    await openSharePanel();
    await createLink();
    expect(wrapper.get('[role="alert"]').text()).toBeTruthy();
  });
});
