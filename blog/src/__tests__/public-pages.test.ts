import { afterEach, describe, expect, it, vi } from "vitest";
import { createFakeApi } from "./helpers/fakeApi";
import { post, summary } from "./helpers/fixtures";
import { mountBlog, settle } from "./helpers/mountBlog";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  document.body.innerHTML = "";
});

describe("home page", () => {
  it("renders one card per post with title, short description and tags", async () => {
    const api = createFakeApi({
      "GET /posts": {
        body: {
          items: [
            summary(1, {
              title: "Alpha",
              short_description: "About alpha",
              tags: ["vue", "ts"],
            }),
            summary(2, {
              title: "Beta",
              short_description: "About beta",
              tags: ["node"],
            }),
          ],
        },
      },
    });
    api.install();
    const { wrapper } = await mountBlog("/");
    const cards = wrapper.findAll("article");
    expect(cards).toHaveLength(2);
    expect(cards[0].text()).toContain("Alpha");
    expect(cards[0].text()).toContain("About alpha");
    expect(cards[0].text()).toContain("vue");
    expect(cards[0].text()).toContain("ts");
    expect(cards[1].text()).toContain("Beta");
    expect(cards[1].text()).toContain("node");
  });

  it("shows the empty state", async () => {
    createFakeApi({ "GET /posts": { body: { items: [] } } }).install();
    const { wrapper } = await mountBlog("/");
    expect(wrapper.findAll("article")).toHaveLength(0);
    expect(wrapper.text()).toContain("No posts yet");
  });

  it("requests ?tag=<tag> when a tag is clicked", async () => {
    const api = createFakeApi({
      "GET /posts": { body: { items: [summary(1, { tags: ["vue"] })] } },
      "GET /posts?tag=vue": {
        body: { items: [summary(1, { tags: ["vue"] })] },
      },
    });
    api.install();
    const { wrapper } = await mountBlog("/");
    const chip = wrapper
      .findAll("article button, article a")
      .find((el) => el.text().replace("#", "").trim() === "vue");
    expect(chip).toBeDefined();
    await chip!.trigger("click");
    await settle();
    expect(api.find("GET", "/posts?tag=vue")).toHaveLength(1);
  });

  it("does not send credentials for public requests", async () => {
    const api = createFakeApi({ "GET /posts": { body: { items: [] } } });
    api.install();
    await mountBlog("/");
    expect(api.find("GET", "/posts")[0].headers.authorization).toBeUndefined();
  });
});

describe("detail page", () => {
  it("shows the body as plain text, not markup", async () => {
    const evil = "<script>window.__pwned = true</script><b>bold</b>";
    createFakeApi({
      "GET /posts/7": { body: post(7, { title: "Seven", body: evil }) },
    }).install();
    const { wrapper } = await mountBlog("/posts/7");
    expect(wrapper.text()).toContain("Seven");
    expect(wrapper.text()).toContain(evil);
    expect(wrapper.html()).toContain("&lt;script&gt;");
    expect(document.body.querySelector("script[data-pwned], b")).toBeNull();
    expect(
      (window as unknown as { __pwned?: boolean }).__pwned,
    ).toBeUndefined();
  });

  it('shows "Post not found" on 404', async () => {
    createFakeApi({
      "GET /posts/99": { status: 404, body: { error: "not_found" } },
    }).install();
    const { wrapper } = await mountBlog("/posts/99");
    expect(wrapper.text()).toContain("Post not found");
  });
});

describe("shared page", () => {
  it('shows the post with the "Private · shared link" badge', async () => {
    createFakeApi({
      "GET /shared/tok": {
        body: post(3, { title: "Secret", body: "Hidden body" }),
      },
    }).install();
    const { wrapper } = await mountBlog("/shared/tok");
    expect(wrapper.text()).toContain("Private · shared link");
    expect(wrapper.text()).toContain("Secret");
    expect(wrapper.text()).toContain("Hidden body");
  });

  it('shows "This share link has expired" on 410', async () => {
    createFakeApi({
      "GET /shared/old": { status: 410, body: { error: "share_expired" } },
    }).install();
    const { wrapper } = await mountBlog("/shared/old");
    expect(wrapper.text()).toContain("This share link has expired");
  });

  it('shows "Share link not found" on 404', async () => {
    createFakeApi({
      "GET /shared/nope": { status: 404, body: { error: "not_found" } },
    }).install();
    const { wrapper } = await mountBlog("/shared/nope");
    expect(wrapper.text()).toContain("Share link not found");
  });
});
