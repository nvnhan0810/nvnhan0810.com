const TRANSACTION_KEY = "blog.oauth.transaction";
const TRANSACTION_MAX_AGE_MS = 600000;
const CLOCK_SKEW_MS = 30000;
const TOKEN_BYTES = 32;
const VERIFIER_PATTERN = /^[A-Za-z0-9_-]{43}$/;
const CALLBACK_PATH = "/auth/callback";

export interface OAuthTransaction {
  state: string;
  verifier: string;
  redirectUri: string;
  createdAt: number;
}
export function base64Url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/, "");
}
export function randomToken(): string {
  return base64Url(crypto.getRandomValues(new Uint8Array(TOKEN_BYTES)));
}
export async function pkceChallenge(verifier: string): Promise<string> {
  return base64Url(
    new Uint8Array(
      await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)),
    ),
  );
}
export async function authorizationUrl(
  baseUrl: string,
  clientId: string,
  origin: string,
  storage: Storage,
): Promise<string> {
  const transaction: OAuthTransaction = {
    state: randomToken(),
    verifier: randomToken(),
    redirectUri: `${origin}${CALLBACK_PATH}`,
    createdAt: Date.now(),
  };
  const challenge = await pkceChallenge(transaction.verifier);
  storage.setItem(TRANSACTION_KEY, JSON.stringify(transaction));
  const url = new URL(`${baseUrl}/auth/sso/authorize`);
  url.search = new URLSearchParams({
    response_type: "code",
    client_id: clientId,
    redirect_uri: transaction.redirectUri,
    scope: "profile",
    state: transaction.state,
    code_challenge: challenge,
    code_challenge_method: "S256",
  }).toString();
  return url.toString();
}
export function consumeTransaction(
  storage: Storage,
  state: string | null,
  origin: string,
): OAuthTransaction {
  const stored = storage.getItem(TRANSACTION_KEY);
  storage.removeItem(TRANSACTION_KEY);
  let parsed: unknown;
  try {
    parsed = stored ? JSON.parse(stored) : null;
  } catch {
    parsed = null;
  }
  if (!parsed || typeof parsed !== "object")
    throw new Error("Login transaction not found. Please sign in again.");
  const transaction = parsed as Partial<OAuthTransaction>; // shape verified field by field below
  if (
    !state ||
    transaction.state !== state ||
    typeof transaction.verifier !== "string" ||
    !VERIFIER_PATTERN.test(transaction.verifier) ||
    transaction.redirectUri !== `${origin}${CALLBACK_PATH}` ||
    typeof transaction.createdAt !== "number" ||
    Date.now() - transaction.createdAt > TRANSACTION_MAX_AGE_MS ||
    transaction.createdAt > Date.now() + CLOCK_SKEW_MS
  ) {
    throw new Error(
      "Login transaction is invalid or expired. Please sign in again.",
    );
  }
  return transaction as OAuthTransaction; // validated above
}
