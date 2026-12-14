import type { ExportRequest, ExportedFile, MediaGateway, Result } from '../application/media'
import {
  isMediaErrorCode,
  OutputFormat,
  type MediaErrorCode,
  type MediaInfo,
  type MediaPlatform,
} from '../domain/media'

const DEFAULT_MEDIA_API_BASE = 'https://backend.nvnhan0810.com'
export const MEDIA_API_BASE: string =
  import.meta.env.VITE_MEDIA_API_BASE ?? DEFAULT_MEDIA_API_BASE

const INFO_PATH = '/media-tools/info'
const EXPORT_PATH = '/media-tools/export'
const JSON_HEADERS = { 'Content-Type': 'application/json' }
const FILE_NAME_PATTERN = /filename="([^"]+)"/i
const FALLBACK_FILE_NAMES: Record<OutputFormat, string> = {
  [OutputFormat.Audio]: 'clip.mp3',
  [OutputFormat.Video]: 'clip.mp4',
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function isPlatform(value: unknown): value is MediaPlatform {
  return value === 'youtube' || value === 'facebook'
}

function nullableString(value: unknown): string | null {
  return typeof value === 'string' ? value : null
}

function parseInfo(body: unknown): MediaInfo | null {
  if (!isRecord(body)) return null
  const { title, duration_ms, thumbnail_url, video_id, platform } = body
  if (typeof title !== 'string' || typeof duration_ms !== 'number' || !isPlatform(platform)) {
    return null
  }
  return {
    title,
    durationMs: duration_ms,
    thumbnailUrl: nullableString(thumbnail_url),
    videoId: nullableString(video_id),
    platform,
  }
}

async function readErrorCode(response: Response): Promise<MediaErrorCode> {
  try {
    const body: unknown = await response.json()
    if (isRecord(body) && isMediaErrorCode(body.error)) return body.error
  } catch {
    // Body is not JSON: fall through to the generic code.
  }
  return 'unknown'
}

function resolveFileName(response: Response, format: OutputFormat): string {
  const header = response.headers.get('Content-Disposition')
  const match = header === null ? null : FILE_NAME_PATTERN.exec(header)
  return match?.[1] ?? FALLBACK_FILE_NAMES[format]
}

export function createHttpMediaGateway(
  baseUrl: string,
  fetchImpl: typeof fetch = fetch,
): MediaGateway {
  const base = baseUrl.replace(/\/+$/, '')

  async function post(path: string, payload: object): Promise<Result<Response, MediaErrorCode>> {
    try {
      const response = await fetchImpl(`${base}${path}`, {
        method: 'POST',
        headers: JSON_HEADERS,
        body: JSON.stringify(payload),
      })
      if (!response.ok) return { ok: false, error: await readErrorCode(response) }
      return { ok: true, value: response }
    } catch {
      return { ok: false, error: 'network' }
    }
  }

  return {
    async fetchInfo(url) {
      const res = await post(INFO_PATH, { url })
      if (!res.ok) return res
      try {
        const info = parseInfo(await res.value.json())
        return info === null ? { ok: false, error: 'unknown' } : { ok: true, value: info }
      } catch {
        return { ok: false, error: 'unknown' }
      }
    },
    async exportClip(req: ExportRequest) {
      const res = await post(EXPORT_PATH, {
        url: req.url,
        format: req.format,
        start_ms: req.range.startMs,
        end_ms: req.range.endMs,
      })
      if (!res.ok) return res
      try {
        const file: ExportedFile = {
          blob: await res.value.blob(),
          fileName: resolveFileName(res.value, req.format),
        }
        return { ok: true, value: file }
      } catch {
        return { ok: false, error: 'network' }
      }
    },
  }
}
