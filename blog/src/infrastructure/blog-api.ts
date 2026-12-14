import { ErrorCode, HttpStatus } from "../domain/constants";
import type {
  AdminPost,
  PostInput,
  PostSummary,
  PublicPost,
  ShareResult,
} from "../domain/models";
import type {
  AdminBlogPort,
  AuthPort,
  PublicBlogPort,
} from "../application/ports";
import { ApiError, fetchJson, globalFetch } from "./transport";

const API_PREFIX = "/blog/v1";
const JSON_HEADERS = { "Content-Type": "application/json" };

interface Items<T> {
  items: T[];
}

export class HttpPublicBlog implements PublicBlogPort {
  constructor(
    private readonly baseUrl: string,
    private readonly transport: typeof fetch = globalFetch,
  ) {}
  private url(path: string): string {
    return `${this.baseUrl}${API_PREFIX}${path}`;
  }
  async listPosts(tag?: string): Promise<PostSummary[]> {
    const query = tag ? `?${new URLSearchParams({ tag }).toString()}` : "";
    const data = await fetchJson<Items<PostSummary>>(
      this.url(`/posts${query}`),
      {},
      this.transport,
    );
    return data.items;
  }
  getPost(id: string): Promise<PublicPost> {
    return fetchJson<PublicPost>(
      this.url(`/posts/${encodeURIComponent(id)}`),
      {},
      this.transport,
    );
  }
  getShared(token: string): Promise<PublicPost> {
    return fetchJson<PublicPost>(
      this.url(`/shared/${encodeURIComponent(token)}`),
      {},
      this.transport,
    );
  }
}

export class HttpAdminBlog implements AdminBlogPort {
  constructor(
    private readonly baseUrl: string,
    private readonly auth: AuthPort,
    private readonly transport: typeof fetch = globalFetch,
  ) {}
  private url(path: string): string {
    return `${this.baseUrl}${API_PREFIX}/admin/posts${path}`;
  }
  /** Sends an authorized request; on 401 refreshes the token once and retries. */
  private async request<T>(path: string, init: RequestInit = {}): Promise<T> {
    const send = async (force: boolean): Promise<T> => {
      const token = await this.auth.accessToken(force);
      return fetchJson<T>(
        this.url(path),
        {
          ...init,
          headers: { ...init.headers, Authorization: `Bearer ${token}` },
        },
        this.transport,
      );
    };
    try {
      return await send(false);
    } catch (error) {
      if (
        error instanceof ApiError &&
        error.status === HttpStatus.Unauthorized &&
        error.code === ErrorCode.InvalidToken
      )
        return send(true);
      throw error;
    }
  }
  async list(): Promise<AdminPost[]> {
    return (await this.request<Items<AdminPost>>("")).items;
  }
  get(id: string): Promise<AdminPost> {
    return this.request<AdminPost>(`/${encodeURIComponent(id)}`);
  }
  create(input: PostInput): Promise<AdminPost> {
    return this.request<AdminPost>("", {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    });
  }
  update(id: string, input: PostInput): Promise<AdminPost> {
    return this.request<AdminPost>(`/${encodeURIComponent(id)}`, {
      method: "PUT",
      headers: JSON_HEADERS,
      body: JSON.stringify(input),
    });
  }
  async remove(id: string): Promise<void> {
    await this.request<null>(`/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
  }
  createShare(id: string, ttlMinutes: number): Promise<ShareResult> {
    return this.request<ShareResult>(`/${encodeURIComponent(id)}/share`, {
      method: "POST",
      headers: JSON_HEADERS,
      body: JSON.stringify({ ttl_minutes: ttlMinutes }),
    });
  }
  async revokeShare(id: string): Promise<void> {
    await this.request<null>(`/${encodeURIComponent(id)}/share`, {
      method: "DELETE",
    });
  }
}
