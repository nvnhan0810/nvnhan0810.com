import type { PostStatus, Visibility } from "./constants";

export interface Tokens {
  access_token: string;
  token_type: string;
  expires_in: number;
  scope?: string;
  refresh_token?: string;
}
export interface UserProfile {
  id?: string;
  name: string;
  email?: string;
}

export interface PostSummary {
  id: string;
  title: string;
  short_description: string;
  tags: string[];
  created_at: string;
  updated_at: string;
}
export interface PublicPost extends PostSummary {
  body: string;
}
export interface ShareInfo {
  token: string;
  expires_at: string;
  expired: boolean;
}
export interface AdminPost {
  id: string;
  title: string;
  short_description: string;
  body: string;
  tags: string[];
  visibility: Visibility;
  status: PostStatus | null;
  share: ShareInfo | null;
  created_at: string;
  updated_at: string;
}
export interface PostInput {
  title: string;
  short_description: string;
  body: string;
  tags: string[];
  visibility: Visibility;
  status?: PostStatus;
}
export interface ShareResult {
  token: string;
  expires_at: string;
  path: string;
}
