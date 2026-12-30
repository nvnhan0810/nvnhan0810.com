// Targets src/domain/post.ts:
//   validatePost(input: PostInput) -> field -> message ({} when valid); PostInput includes `visibility`.
//   normalizeTags(raw: string) -> string[]  (comma-separated text: trim, lowercase, de-duplicate, drop empties)
// Valid tags match /^[a-z0-9-]+$/ (same rule as the backend, modules/blog/src/domain/mod.rs).
import { describe, expect, it } from "vitest";
import { normalizeTags, validatePost } from "../../domain/post";

const MAX_TITLE = 200;
const MAX_TAGS = 20;

const valid = {
  title: "Hello",
  short_description: "Short",
  body: "Body",
  tags: ["vue"],
  visibility: "public" as const,
};

const tagList = (n: number): string[] =>
  Array.from({ length: n }, (_, i) => `tag${i}`);

describe("validatePost", () => {
  it("accepts a valid post", () => {
    expect(validatePost(valid)).toEqual({});
  });
  it("accepts a private post", () => {
    expect(validatePost({ ...valid, visibility: "private" })).toEqual({});
  });
  it("rejects an empty or whitespace title", () => {
    expect(validatePost({ ...valid, title: "" })).toHaveProperty("title");
    expect(validatePost({ ...valid, title: "   " })).toHaveProperty("title");
  });
  it("allows a 200-char title and rejects 201", () => {
    expect(
      validatePost({ ...valid, title: "a".repeat(MAX_TITLE) }),
    ).not.toHaveProperty("title");
    expect(
      validatePost({ ...valid, title: "a".repeat(MAX_TITLE + 1) }),
    ).toHaveProperty("title");
  });
  it("rejects an empty body", () => {
    expect(validatePost({ ...valid, body: "" })).toHaveProperty("body");
    expect(validatePost({ ...valid, body: "  \n " })).toHaveProperty("body");
  });
  it("allows 20 tags and rejects 21", () => {
    expect(
      validatePost({ ...valid, tags: tagList(MAX_TAGS) }),
    ).not.toHaveProperty("tags");
    expect(
      validatePost({ ...valid, tags: tagList(MAX_TAGS + 1) }),
    ).toHaveProperty("tags");
  });
  it.each(["bad tag!", "a/b", "x$", "<b>", "node_js", "Vue"])(
    "rejects tag outside /^[a-z0-9-]+$/: %s",
    (tag) => {
      expect(validatePost({ ...valid, tags: [tag] })).toHaveProperty("tags");
    },
  );
  it.each(["vue", "vue-3", "a1", "2024"])("accepts tag %s", (tag) => {
    expect(validatePost({ ...valid, tags: [tag] })).not.toHaveProperty("tags");
  });
  it("reports several errors at once", () => {
    const errors = validatePost({ ...valid, title: "", body: "" });
    expect(Object.keys(errors).sort()).toEqual(["body", "title"]);
  });
});

describe("normalizeTags", () => {
  it("splits comma-separated text, lowercases, trims and de-duplicates in first-seen order", () => {
    expect(normalizeTags(" Vue , vue,NODE, Node ,ts")).toEqual([
      "vue",
      "node",
      "ts",
    ]);
  });
  it("drops empty entries", () => {
    expect(normalizeTags(",  , a,")).toEqual(["a"]);
  });
  it("returns [] for empty text", () => {
    expect(normalizeTags("")).toEqual([]);
    expect(normalizeTags("   ")).toEqual([]);
  });
});
