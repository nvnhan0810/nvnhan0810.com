import type {
  AdminPost,
  PostInput,
  PostSummary,
  PublicPost,
  ShareResult,
} from "../domain/models";

export interface PublicBlogPort {
  listPosts(tag?: string): Promise<PostSummary[]>;
  getPost(id: string): Promise<PublicPost>;
  getShared(token: string): Promise<PublicPost>;
}
export interface AdminBlogPort {
  list(): Promise<AdminPost[]>;
  get(id: string): Promise<AdminPost>;
  create(input: PostInput): Promise<AdminPost>;
  update(id: string, input: PostInput): Promise<AdminPost>;
  remove(id: string): Promise<void>;
  createShare(id: string, ttlMinutes: number): Promise<ShareResult>;
  revokeShare(id: string): Promise<void>;
}
/** Supplies bearer tokens; `forceRefresh` bypasses the cached token. */
export interface AuthPort {
  accessToken(forceRefresh?: boolean): Promise<string>;
}
