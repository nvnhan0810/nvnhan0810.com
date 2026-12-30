import { vi } from "vitest";
import { API, BLOG } from "./fixtures";

export interface Call {
  method: string;
  path: string; // path relative to BLOG (or absolute identity path), incl. query
  body: unknown;
  headers: Record<string, string>;
}
export interface Reply {
  status?: number;
  body?: unknown;
}
export type Handler = (call: Call) => Reply | Promise<Reply>;

/**
 * Fake `fetch`. Routes are keyed "METHOD /path" (path relative to
 * `${API}/blog/v1`, query string included when present, e.g. "GET /posts?tag=vue").
 * Identity routes ("POST /auth/sso/token", "GET /auth/me") live on the API origin.
 * Unmatched requests fail the test loudly.
 */
export function createFakeApi(routes: Record<string, Handler | Reply> = {}) {
  const calls: Call[] = [];
  const table = new Map<string, Handler | Reply>(Object.entries(routes));

  const fetchMock = vi.fn(
    async (input: RequestInfo | URL, init: RequestInit = {}) => {
      const url = new URL(
        typeof input === "string"
          ? input
          : input instanceof URL
            ? input.href
            : input.url,
      );
      const method = (init.method ?? "GET").toUpperCase();
      const full = url.origin + url.pathname + url.search;
      const path = full.startsWith(BLOG)
        ? full.slice(BLOG.length)
        : full.startsWith(API)
          ? full.slice(API.length)
          : full;
      const headers: Record<string, string> = {};
      new Headers(init.headers).forEach(
        (v, k) => (headers[k.toLowerCase()] = v),
      );
      let body: unknown = init.body ?? null;
      if (typeof body === "string") {
        try {
          body = JSON.parse(body);
        } catch {
          /* form-encoded or plain text: keep raw */
        }
      }
      const call: Call = { method, path, body, headers };
      calls.push(call);
      const handler =
        table.get(`${method} ${path}`) ??
        table.get(`${method} ${url.pathname.replace(/^\/blog\/v1/, "")}`);
      if (!handler) throw new Error(`Unexpected request: ${method} ${path}`);
      const queue =
        typeof handler === "function" ? await handler(call) : handler;
      const status = queue.status ?? 200;
      return new Response(
        status === 204 ? null : JSON.stringify(queue.body ?? {}),
        {
          status,
          headers: { "Content-Type": "application/json" },
        },
      );
    },
  );

  return {
    fetch: fetchMock,
    calls,
    set(key: string, handler: Handler | Reply) {
      table.set(key, handler);
    },
    /** Calls whose "METHOD path" matches exactly (path without BLOG prefix). */
    find(method: string, path: string) {
      return calls.filter((c) => c.method === method && c.path === path);
    },
    install() {
      vi.stubGlobal("fetch", fetchMock);
    },
  };
}

/** Identity routes for a signed-in admin session (refresh cookie accepted). */
export function signedInIdentity(
  accessToken = "access-1",
): Record<string, Reply> {
  return {
    "POST /auth/sso/token": {
      body: {
        access_token: accessToken,
        token_type: "Bearer",
        expires_in: 900,
        scope: "profile",
      },
    },
    "GET /auth/me": {
      body: { id: 1, email: "admin@example.com", name: "Admin" },
    },
  };
}
/** Identity routes for a visitor without a session. */
export const signedOutIdentity: Record<string, Reply> = {
  "POST /auth/sso/token": { status: 401, body: { error: "invalid_grant" } },
};

export const flush = async (times = 5) => {
  for (let i = 0; i < times; i++) await new Promise((r) => setTimeout(r, 0));
};
