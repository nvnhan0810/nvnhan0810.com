import {
  FieldError,
  Limits,
  MINUTES_PER_HOUR,
  MS_PER_MINUTE,
  PostStatus,
  TAG_PATTERN,
  Visibility,
} from "./constants";
import type { AdminPost, PostInput, ShareInfo } from "./models";

export type FieldErrors = Partial<Record<string, FieldError>>;

/** Lowercase, trim, drop empties and de-duplicate while keeping order. */
export function normalizeTags(raw: string): string[] {
  const seen = new Set<string>();
  for (const part of raw.split(",")) {
    const tag = part.trim().toLowerCase();
    if (tag) seen.add(tag);
  }
  return [...seen];
}

export function validatePost(input: PostInput): FieldErrors {
  const errors: FieldErrors = {};
  const title = input.title.trim();
  if (title.length < Limits.TitleMin) errors.title = FieldError.Required;
  else if (title.length > Limits.TitleMax) errors.title = FieldError.TooLong;
  if (input.short_description.length > Limits.ShortDescriptionMax)
    errors.short_description = FieldError.TooLong;
  if (input.body.trim().length < Limits.BodyMin)
    errors.body = FieldError.Required;
  else if (input.body.length > Limits.BodyMax) errors.body = FieldError.TooLong;
  if (input.tags.length > Limits.TagsMax) errors.tags = FieldError.TooMany;
  else if (
    input.tags.some(
      (tag) => tag.length > Limits.TagLengthMax || !TAG_PATTERN.test(tag),
    )
  )
    errors.tags = FieldError.Invalid;
  return errors;
}

export function validateTtl(minutes: number): FieldError | null {
  if (!Number.isInteger(minutes)) return FieldError.Invalid;
  if (minutes < Limits.TtlMinMinutes || minutes > Limits.TtlMaxMinutes)
    return FieldError.OutOfRange;
  return null;
}

/** The status is only meaningful for public posts. */
export function toPostPayload(input: PostInput): PostInput {
  const payload: PostInput = {
    title: input.title.trim(),
    short_description: input.short_description,
    body: input.body,
    tags: input.tags,
    visibility: input.visibility,
  };
  if (input.visibility === Visibility.Public)
    payload.status = input.status ?? PostStatus.Draft;
  return payload;
}

export type ShareState =
  { kind: "none" } | { kind: "active"; duration: string } | { kind: "expired" };

export function shareState(
  share: ShareInfo | null,
  now: number | Date,
): ShareState {
  if (!share) return { kind: "none" };
  const remaining = Date.parse(share.expires_at) - now.valueOf();
  if (share.expired || !(remaining > 0)) return { kind: "expired" };
  return {
    kind: "active",
    duration: formatDuration(Math.ceil(remaining / MS_PER_MINUTE)),
  };
}

export function formatDuration(minutes: number): string {
  const hours = Math.floor(minutes / MINUTES_PER_HOUR);
  const rest = minutes % MINUTES_PER_HOUR;
  return hours === 0 ? `${rest}m` : `${hours}h ${rest}m`;
}

export const BadgeKind = {
  PublicDraft: "public-draft",
  PublicPublished: "public-published",
  Private: "private",
} as const;
export type BadgeKind = (typeof BadgeKind)[keyof typeof BadgeKind];

export function badgeKind(post: AdminPost): BadgeKind {
  if (post.visibility === Visibility.Private) return BadgeKind.Private;
  return post.status === PostStatus.Published
    ? BadgeKind.PublicPublished
    : BadgeKind.PublicDraft;
}

export function emptyPostInput(): PostInput {
  return {
    title: "",
    short_description: "",
    body: "",
    tags: [],
    visibility: Visibility.Public,
    status: PostStatus.Draft,
  };
}

export function shareLink(origin: string, token: string): string {
  return `${origin}/shared/${token}`;
}
