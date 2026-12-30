export const Visibility = { Public: "public", Private: "private" } as const;
export type Visibility = (typeof Visibility)[keyof typeof Visibility];

export const PostStatus = { Draft: "draft", Published: "published" } as const;
export type PostStatus = (typeof PostStatus)[keyof typeof PostStatus];

export const FieldError = {
  Required: "required",
  TooLong: "too_long",
  Invalid: "invalid",
  TooMany: "too_many",
  OutOfRange: "out_of_range",
} as const;
export type FieldError = (typeof FieldError)[keyof typeof FieldError];

export const Limits = {
  TitleMin: 1,
  TitleMax: 200,
  ShortDescriptionMax: 500,
  BodyMin: 1,
  BodyMax: 100000,
  TagsMax: 20,
  TagLengthMax: 32,
  TtlMinMinutes: 1,
  TtlMaxMinutes: 10080,
  TtlDefaultMinutes: 120,
} as const;

export const TAG_PATTERN = /^[a-z0-9-]+$/;
export const MS_PER_MINUTE = 60000;
export const MINUTES_PER_HOUR = 60;

export const ErrorCode = {
  NetworkError: "network_error",
  NotFound: "not_found",
  ShareExpired: "share_expired",
  InvalidToken: "invalid_token",
  Forbidden: "forbidden",
  ValidationError: "validation_error",
  PostNotPrivate: "post_not_private",
  InvalidGrant: "invalid_grant",
} as const;

export const HttpStatus = {
  Unauthorized: 401,
  Forbidden: 403,
  NotFound: 404,
  Conflict: 409,
  Gone: 410,
  Unprocessable: 422,
  TooManyRequests: 429,
} as const;
