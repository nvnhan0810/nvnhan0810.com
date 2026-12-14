import { validateRange, type ClipRange } from '../domain/clip'
import type { MediaErrorCode, MediaInfo, OutputFormat } from '../domain/media'

export type Result<T, E> = { ok: true; value: T } | { ok: false; error: E }

export interface ExportRequest {
  url: string
  format: OutputFormat
  range: ClipRange
}

export interface ExportedFile {
  blob: Blob
  fileName: string
}

export interface MediaGateway {
  fetchInfo(url: string): Promise<Result<MediaInfo, MediaErrorCode>>
  exportClip(req: ExportRequest): Promise<Result<ExportedFile, MediaErrorCode>>
}

export interface ExportClipInput extends ExportRequest {
  durationMs: number
}

export function loadMedia(
  gateway: MediaGateway,
  url: string,
): Promise<Result<MediaInfo, MediaErrorCode>> {
  const trimmed = url.trim()
  if (trimmed === '') return Promise.resolve({ ok: false, error: 'invalid_url' })
  return gateway.fetchInfo(trimmed)
}

export function exportClip(
  gateway: MediaGateway,
  input: ExportClipInput,
): Promise<Result<ExportedFile, MediaErrorCode>> {
  const rangeError = validateRange(input.range, input.durationMs)
  if (rangeError !== null) {
    const error: MediaErrorCode = rangeError === 'too_long' ? 'range_too_long' : 'invalid_range'
    return Promise.resolve({ ok: false, error })
  }
  return gateway.exportClip({ url: input.url.trim(), format: input.format, range: input.range })
}
