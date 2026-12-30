import { BlogSession } from "../infrastructure/session";
import { HttpAdminBlog, HttpPublicBlog } from "../infrastructure/blog-api";
import { DEFAULT_API_BASE_URL, DEFAULT_SSO_CLIENT_ID } from "./config";

const baseUrl = (
  import.meta.env.VITE_API_BASE_URL || DEFAULT_API_BASE_URL
).replace(/\/+$/, "");
const url = new URL(baseUrl);
if (
  !["http:", "https:"].includes(url.protocol) ||
  url.pathname !== "/" ||
  url.search ||
  url.hash ||
  url.username ||
  url.password
)
  throw new Error("VITE_API_BASE_URL must be an HTTP(S) origin.");

export const session = new BlogSession({
  baseUrl,
  clientId: import.meta.env.VITE_SSO_CLIENT_ID || DEFAULT_SSO_CLIENT_ID,
});
export const publicBlog = new HttpPublicBlog(baseUrl);
export const adminBlog = new HttpAdminBlog(baseUrl, session);
