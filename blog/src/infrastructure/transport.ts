import { ErrorCode, HttpStatus } from "../domain/constants";

const REQUEST_TIMEOUT_MS = 15000;

export class ApiError extends Error {
  constructor(
    public readonly status: number,
    public readonly code: string,
    public readonly fields: Record<string, string> = {},
  ) {
    super(code);
    this.name = "ApiError";
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function fieldErrors(data: unknown): Record<string, string> {
  if (!isRecord(data) || !isRecord(data.errors)) return {};
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(data.errors)) {
    if (typeof value === "string") out[key] = value;
    else if (Array.isArray(value))
      out[key] = value
        .filter((item: unknown) => typeof item === "string")
        .join(" ");
  }
  return out;
}

/** Resolves the global `fetch` per call so a replaced global is honoured. */
export const globalFetch: typeof fetch = (input, init) => fetch(input, init);

export async function fetchJson<T>(
  url: string,
  init: RequestInit = {},
  transport: typeof fetch = globalFetch,
): Promise<T> {
  let response: Response;
  try {
    response = await transport(url, {
      ...init,
      signal: init.signal ?? AbortSignal.timeout(REQUEST_TIMEOUT_MS),
      cache: "no-store",
    });
  } catch {
    throw new ApiError(0, ErrorCode.NetworkError);
  }
  let data: unknown;
  try {
    data = await response.json();
  } catch {
    data = null;
  }
  if (!response.ok) {
    const code =
      isRecord(data) && typeof data.error === "string"
        ? data.error
        : `http_${response.status}`;
    throw new ApiError(
      response.status,
      code,
      response.status === HttpStatus.Unprocessable ? fieldErrors(data) : {},
    );
  }
  return data as T; // callers declare the expected API shape
}

const MESSAGES: Record<string, string> = {
  [ErrorCode.NetworkError]:
    "Cannot reach the API. Check your connection, API address and CORS settings.",
  [ErrorCode.NotFound]: "Not found.",
  [ErrorCode.ShareExpired]: "This share link has expired",
  [ErrorCode.Forbidden]: "This account does not have access to the blog admin",
  [ErrorCode.InvalidToken]: "Your session has expired. Please sign in again.",
  [ErrorCode.InvalidGrant]: "Your session has expired. Please sign in again.",
  [ErrorCode.PostNotPrivate]: "Only private posts can be shared.",
  [ErrorCode.ValidationError]: "Please fix the highlighted fields.",
};

export function errorMessage(error: unknown): string {
  if (!(error instanceof ApiError))
    return error instanceof Error
      ? error.message
      : "Something went wrong. Please try again.";
  return (
    MESSAGES[error.code] ??
    (error.status === HttpStatus.TooManyRequests
      ? "Too many requests. Please wait a moment."
      : `Request failed (${error.status}).`)
  );
}
