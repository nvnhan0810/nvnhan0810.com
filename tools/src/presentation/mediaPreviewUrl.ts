import type { ClipRange } from '../media/domain/clip'

const YOUTUBE_EMBED_BASE = 'https://www.youtube.com/embed/'
const MS_PER_SECOND = 1000

/** Builds the YouTube embed URL limited to the clip range (whole seconds). */
export function buildYoutubeEmbedUrl(videoId: string, range: ClipRange): string {
  const start = Math.floor(range.startMs / MS_PER_SECOND)
  const end = Math.max(start + 1, Math.floor(range.endMs / MS_PER_SECOND))
  return `${YOUTUBE_EMBED_BASE}${encodeURIComponent(videoId)}?start=${start}&end=${end}&rel=0`
}
