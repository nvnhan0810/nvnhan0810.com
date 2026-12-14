// Assumed API (src/domain/post.ts):
//   validatePost({title, short_description, body, tags: string[]}) -> Partial<Record<field, string>> ({} when valid)
//   normalizeTags(tags: string[]) -> string[]  (trim, lowercase, de-duplicate, drop empties)
import { describe, expect, it } from "vitest";
import { normalizeTags, validatePost } from "../../domain/post";

const valid = {
  title: "Hello",
  short_description: "Short",
  body: "Body",
  tags: ["vue"],
};

describe("validatePost", () => {
  it("accepts a valid post", () => {
    expect(validatePost(valid)).toEqual({});
  });
  it("rejects an empty or whitespace title", () => {
    expect(validatePost({ ...valid, title: "" })).toHaveProperty("title");
    expect(validatePost({ ...valid, title: "   " })).toHaveProperty("title");
  });
  it("allows a 200-char title and rejects 201", () => {
    expect(
      validatePost({ ...valid, title: "a".repeat(200) }),
    ).not.toHaveProperty("title");
    expect(validatePost({ ...valid, title: "a".repeat(201) })).toHaveProperty(
      "title",
    );
  });
  it("rejects an empty body", () => {
    expect(validatePost({ ...valid, body: "" })).toHaveProperty("body");
    expect(validatePost({ ...valid, body: "  \n " })).toHaveProperty("body");
  });
  it("allows 20 tags and rejects 21", () => {
    const tags = (n: number) => Array.from({ length: n }, (_, i) => `tag${i}`);
    expect(validatePost({ ...valid, tags: tags(20) })).not.toHaveProperty(
      "tags",
    );
    expect(validatePost({ ...valid, tags: tags(21) })).toHaveProperty("tags");
  });
  it.each(["bad tag!", "a/b", "x$", "<b>"])(
    "rejects tag with invalid characters: %s",
    (tag) => {
      expect(validatePost({ ...valid, tags: [tag] })).toHaveProperty("tags");
    },
  );
  it.each(["vue", "vue-3", "node_js", "a1"])("accepts tag %s", (tag) => {
    expect(validatePost({ ...valid, tags: [tag] })).not.toHaveProperty("tags");
  });
  it("reports several errors at once", () => {
    const errors = validatePost({ ...valid, title: "", body: "" });
    expect(Object.keys(errors).sort()).toEqual(["body", "title"]);
  });
});

describe("normalizeTags", () => {
  it("lowercases, trims and de-duplicates preserving first-seen order", () => {
    expect(normalizeTags([" Vue ", "vue", "NODE", "Node", "ts"])).toEqual([
      "vue",
      "node",
      "ts",
    ]);
  });
  it("drops empty entries", () => {
    expect(normalizeTags(["", "  ", "a"])).toEqual(["a"]);
  });
  it("returns [] for no tags", () => {
    expect(normalizeTags([])).toEqual([]);
  });
});
