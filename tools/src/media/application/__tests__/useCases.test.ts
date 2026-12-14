import { describe, expect, it, vi } from 'vitest'
import type { MediaGateway } from '../MediaGateway'
import { exportClip } from '../exportClip'
import { loadMedia } from '../loadMedia'

const INFO = { title: 'Song', durationMs: 200000, thumbnailUrl: null, videoId: 'abc', platform: 'youtube' as const }

function makeGateway(): MediaGateway {
  return {
    fetchInfo: vi.fn().mockResolvedValue({ ok: true, value: INFO }),
    exportClip: vi.fn().mockResolvedValue({ ok: true, value: { fileName: 'Song.mp3', blob: new Blob(['x']) } }),
  }
}

describe('loadMedia', () => {
  it.each(['', '   '])('rejects blank url %j without calling gateway', async (url) => {
    const gateway = makeGateway()
    const result = await loadMedia(gateway, url)
    expect(result).toEqual({ ok: false, error: 'invalid_url' })
    expect(gateway.fetchInfo).not.toHaveBeenCalled()
  })

  it('trims the url', async () => {
    const gateway = makeGateway()
    const result = await loadMedia(gateway, '  https://youtu.be/abc  ')
    expect(gateway.fetchInfo).toHaveBeenCalledWith('https://youtu.be/abc')
    expect(result.ok).toBe(true)
  })

  it('passes through gateway errors', async () => {
    const gateway = makeGateway()
    vi.mocked(gateway.fetchInfo).mockResolvedValue({ ok: false, error: 'unsupported_host' })
    expect(await loadMedia(gateway, 'https://x.com')).toEqual({ ok: false, error: 'unsupported_host' })
  })
})

describe('exportClip', () => {
  const url = 'https://youtu.be/abc'
  it('rejects invalid range without calling gateway', async () => {
    const gateway = makeGateway()
    const result = await exportClip(gateway, { url, format: 'audio', range: { startMs: 5000, endMs: 1000 }, durationMs: 200000 })
    expect(result).toEqual({ ok: false, error: 'invalid_range' })
    expect(gateway.exportClip).not.toHaveBeenCalled()
  })

  it('rejects too-long range', async () => {
    const gateway = makeGateway()
    const result = await exportClip(gateway, { url, format: 'audio', range: { startMs: 0, endMs: 700000 }, durationMs: 800000 })
    expect(result).toEqual({ ok: false, error: 'range_too_long' })
    expect(gateway.exportClip).not.toHaveBeenCalled()
  })

  it('forwards a valid request and returns the file', async () => {
    const gateway = makeGateway()
    const range = { startMs: 1000, endMs: 5000 }
    const result = await exportClip(gateway, { url, format: 'audio', range, durationMs: 200000 })
    expect(gateway.exportClip).toHaveBeenCalledWith({ url, format: 'audio', range })
    expect(result.ok).toBe(true)
  })
})
