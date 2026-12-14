import { vi } from 'vitest'
import type { ExportedFile, ExportRequest, MediaGateway, Result } from '../../media/application/media'
import type { MediaErrorCode, MediaInfo } from '../../media/domain/media'

export const YOUTUBE_INFO: MediaInfo = {
  title: 'Bài hát thử nghiệm',
  durationMs: 215_000,
  thumbnailUrl: null,
  videoId: 'abc123XYZ_0',
  platform: 'youtube',
}

export const FACEBOOK_INFO: MediaInfo = {
  title: 'Reel Facebook',
  durationMs: 60_000,
  thumbnailUrl: null,
  videoId: null,
  platform: 'facebook',
}

export const LONG_INFO: MediaInfo = { ...YOUTUBE_INFO, durationMs: 1_800_000 }

export const YOUTUBE_URL = 'https://www.youtube.com/watch?v=abc123XYZ_0'
export const FACEBOOK_URL = 'https://www.facebook.com/reel/123456'

export interface FakeGateway extends MediaGateway {
  fetchInfo: ReturnType<typeof vi.fn<(url: string) => Promise<Result<MediaInfo, MediaErrorCode>>>>
  exportClip: ReturnType<typeof vi.fn<(req: ExportRequest) => Promise<Result<ExportedFile, MediaErrorCode>>>>
}

export function makeGateway(info: MediaInfo = YOUTUBE_INFO): FakeGateway {
  return {
    fetchInfo: vi.fn(async () => ({ ok: true as const, value: info })),
    exportClip: vi.fn(async () => ({
      ok: true as const,
      value: { blob: new Blob(['x']), fileName: 'clip.mp3' },
    })),
  }
}

export function stubDownloadApis() {
  const createObjectURL = vi.fn(() => 'blob:fake-1')
  const revokeObjectURL = vi.fn()
  Object.assign(URL, { createObjectURL, revokeObjectURL })
  const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => undefined)
  return { createObjectURL, revokeObjectURL, click }
}
