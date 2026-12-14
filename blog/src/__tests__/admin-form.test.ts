import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { VueWrapper } from "@vue/test-utils";
import { createFakeApi, signedInIdentity } from "./helpers/fakeApi";
import { adminPost } from "./helpers/fixtures";
import { mountBlog, settle } from "./helpers/mountBlog";

let api: ReturnType<typeof createFakeApi>;
let wrapper: VueWrapper;

async function openCreate() {
  api = createFakeApi({
    ...signedInIdentity(),
    "GET /admin/posts": { body: { items: [] } },
    "POST /admin/posts": { status: 201, body: adminPost(10) },
  });
  api.install();
  ({ wrapper } = await mountBlog("/admin"));
  await settle();
  const create = wrapper
    .findAll("button, a")
    .find((b) => /new post|create/i.test(b.text()));
  await create!.trigger("click");
  await settle();
}

const field = (label: string) =>
  wrapper
    .findAll("label")
    .find(
      (l) =>
        l.text().replace("*", "").trim().toLowerCase() === label.toLowerCase(),
    )!;
const input = (label: string) => {
  const target = field(label).attributes("for");
  return wrapper.find<HTMLInputElement>(`#${target}`);
};
async function fill(values: {
  title?: string;
  short?: string;
  body?: string;
  tags?: string;
}) {
  if (values.title !== undefined) await input("Title").setValue(values.title);
  if (values.short !== undefined)
    await input("Short description").setValue(values.short);
  if (values.body !== undefined) await input("Body").setValue(values.body);
  if (values.tags !== undefined) await input("Tags").setValue(values.tags);
}
const submit = async () => {
  await wrapper
    .findAll("button")
    .find((b) => b.text().trim() === "Save")!
    .trigger("click");
  await settle();
};
const posts = () => api.find("POST", "/admin/posts");

beforeEach(openCreate);
afterEach(() => {
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  document.body.innerHTML = "";
});

describe("admin form: visibility", () => {
  it("shows the status select for Public and hides it for Private", async () => {
    expect(wrapper.find("select").exists()).toBe(true);
    await wrapper
      .findAll("label")
      .find((l) => l.text().trim() === "Private")!
      .find("input")
      .setValue(true);
    expect(wrapper.find("select").exists()).toBe(false);
    await wrapper
      .findAll("label")
      .find((l) => l.text().trim() === "Public")!
      .find("input")
      .setValue(true);
    expect(wrapper.find("select").exists()).toBe(true);
  });
});

describe("admin form: client validation blocks submit", () => {
  const ok = { title: "T", short: "s", body: "B", tags: "vue" };
  it.each([
    ["empty title", { ...ok, title: "" }],
    ["title over 200 chars", { ...ok, title: "a".repeat(201) }],
    ["empty body", { ...ok, body: "" }],
    [
      "more than 20 tags",
      { ...ok, tags: Array.from({ length: 21 }, (_, i) => `t${i}`).join(",") },
    ],
    ["tag with invalid characters", { ...ok, tags: "bad tag!, ok" }],
  ])("%s", async (_name, values) => {
    await fill(values);
    await submit();
    expect(posts()).toHaveLength(0);
    expect(wrapper.find('[role="alert"], .error, [data-error]').exists()).toBe(
      true,
    );
  });

  it("submits when everything is valid", async () => {
    await fill(ok);
    await submit();
    expect(posts()).toHaveLength(1);
  });
});

describe("admin form: payload", () => {
  it("normalizes tags to lowercase and de-duplicates", async () => {
    await fill({
      title: "T",
      short: "s",
      body: "B",
      tags: "Vue, vue, NODE , node, ts",
    });
    await submit();
    expect((posts()[0].body as { tags: string[] }).tags).toEqual([
      "vue",
      "node",
      "ts",
    ]);
  });
});

describe("admin form: server 422", () => {
  it("shows field errors next to the matching fields", async () => {
    api.set("POST /admin/posts", {
      status: 422,
      body: {
        error: "validation_error",
        errors: { title: ["Title is already taken"], tags: ["Too many tags"] },
      },
    });
    await fill({ title: "T", short: "s", body: "B", tags: "vue" });
    await submit();
    const near = (label: string) =>
      field(label).element.parentElement!.textContent ?? "";
    expect(near("Title")).toContain("Title is already taken");
    expect(near("Tags")).toContain("Too many tags");
    expect(near("Body")).not.toContain("Title is already taken");
  });
});
