export const API = "https://api.example";
export const BLOG = `${API}/blog/v1`;
export const NOW = new Date("2026-12-14T10:00:00.000Z");

export interface PostSummary {
  id: number;
  title: string;
  short_description: string;
  tags: string[];
  created_at: string;
  updated_at: string;
}
export interface Post extends PostSummary {
  body: string;
}
export interface Share {
  token: string;
  expires_at: string;
  expired: boolean;
}
export interface AdminPost extends Post {
  visibility: "public" | "private";
  status: "draft" | "published" | null;
  share: Share | null;
}

export function summary(
  id: number,
  over: Partial<PostSummary> = {},
): PostSummary {
  return {
    id,
    title: `Post ${id}`,
    short_description: `Short ${id}`,
    tags: ["vue"],
    created_at: "2026-12-01T00:00:00.000Z",
    updated_at: "2026-12-02T00:00:00.000Z",
    ...over,
  };
}
export function post(id: number, over: Partial<Post> = {}): Post {
  return { ...summary(id), body: `Body ${id}`, ...over };
}
export function adminPost(
  id: number,
  over: Partial<AdminPost> = {},
): AdminPost {
  return {
    ...post(id),
    visibility: "public",
    status: "published",
    share: null,
    ...over,
  };
}
export function activeShare(minutesLeft: number, token = "tok-active"): Share {
  return {
    token,
    expires_at: new Date(NOW.getTime() + minutesLeft * 60_000).toISOString(),
    expired: false,
  };
}
export function expiredShare(token = "tok-old"): Share {
  return {
    token,
    expires_at: new Date(NOW.getTime() - 60_000).toISOString(),
    expired: true,
  };
}
