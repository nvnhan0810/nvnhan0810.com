import { FieldError } from "../domain/constants";
import type { AdminPost, PostInput, ShareResult } from "../domain/models";
import {
  toPostPayload,
  validatePost,
  validateTtl,
  type FieldErrors,
} from "../domain/post";
import type { AdminBlogPort } from "./ports";

export class ValidationFailure extends Error {
  constructor(readonly fields: FieldErrors) {
    super("validation_error");
    this.name = "ValidationFailure";
  }
}

export async function savePost(
  api: AdminBlogPort,
  id: string | null,
  input: PostInput,
): Promise<AdminPost> {
  const fields = validatePost(input);
  if (Object.keys(fields).length > 0) throw new ValidationFailure(fields);
  const payload = toPostPayload(input);
  return id ? api.update(id, payload) : api.create(payload);
}

export async function createShare(
  api: AdminBlogPort,
  id: string,
  ttlMinutes: number,
): Promise<ShareResult> {
  const error: FieldError | null = validateTtl(ttlMinutes);
  if (error) throw new ValidationFailure({ ttl_minutes: error });
  return api.createShare(id, ttlMinutes);
}
