import { describe, expect, it, vi } from 'vitest'
import { createHttpMediaGateway } from '../httpMediaGateway'

const BASE = 'https://api.test'
const json = (status: number, body: unknown): Response =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } })

function stubFetch(response: Response | Error) {
  return vi.fn<typeof fetch>(async () => {
    if (response instanceof Error) throw response
    return response
  })
}

describe('fetchInfo', () => {
  it('posts the url and maps the response', async () => {
    const fetchImpl = stubFetch(
      json(200, { title: 'Song', duration_ms: 200000, thumbnail_url: null, video_id: 'abc', platform: 'youtube' }),
    )
    const result = await createHttpMediaGateway(BASE, fetchImpl).fetchInfo('https://youtu.be/abc')
    expect(result).toEqual({
      ok: true,
      value: { title: 'Song', durationMs: 200000, thumbnailUrl: null, videoId: 'abc', platform: 'youtube' },
    })
    const [url, init] = fetchImpl.mock.calls[0]!
    expect(url).toBe(`${BASE}/media-tools/info`)
    expect(init?.method).toBe('POST')
    expect(new Headers(init?.headers).get('Content-Type')).toBe('application/json')
    expect(JSON.parse(String(init?.body))).toEqual({ url: 'https://youtu.be/abc' })
  })

  it('does not produce // when baseUrl ends with a slash', async () => {
    const fetchImpl = stubFetch(json(400, { error: 'unsupported_host' }))
    await createHttpMediaGateway(`${BASE}/`, fetchImpl).fetchInfo('u')
    expect(fetchImpl.mock.calls[0]![0]).toBe(`${BASE}/media-tools/info`)
  })

  it('maps error responses', async () => {
    const gw = (r: Response | Error) => createHttpMediaGateway(BASE, stubFetch(r))
    expect(await gw(json(400, { error: 'unsupported_host' })).fetchInfo('u')).toEqual({ ok: false, error: 'unsupported_host' })
    expect(await gw(json(504, { error: 'timeout' })).fetchInfo('u')).toEqual({ ok: false, error: 'timeout' })
    expect(await gw(new Response('<html>', { status: 502 })).fetchInfo('u')).toEqual({ ok: false, error: 'unknown' })
    expect(await gw(json(400, { error: 'weird_code' })).fetchInfo('u')).toEqual({ ok: false, error: 'unknown' })
    expect(await gw(new Error('offline')).fetchInfo('u')).toEqual({ ok: false, error: 'network' })
  })
})

describe('exportClip', () => {
  const request = { url: 'https://youtu.be/abc', format: 'audio' as const, range: { startMs: 1000, endMs: 5000 } }

  it('posts the body and reads the file name', async () => {
    const fetchImpl = stubFetch(
      new Response(new Blob(['data']), { status: 200, headers: { 'Content-Disposition': 'attachment; filename="Song.mp3"' } }),
    )
    const result = await createHttpMediaGateway(BASE, fetchImpl).exportClip(request)
    expect(result.ok && result.value.fileName).toBe('Song.mp3')
    const [url, init] = fetchImpl.mock.calls[0]!
    expect(url).toBe(`${BASE}/media-tools/export`)
    expect(JSON.parse(String(init?.body))).toEqual({ url: request.url, format: 'audio', start_ms: 1000, end_ms: 5000 })
  })

  it.each([
    ['audio', 'clip.mp3'],
    ['video', 'clip.mp4'],
  ] as const)('falls back to a default name for %s', async (format, expected) => {
    const fetchImpl = stubFetch(new Response(new Blob(['d']), { status: 200 }))
    const result = await createHttpMediaGateway(BASE, fetchImpl).exportClip({ ...request, format })
    expect(result.ok && result.value.fileName).toBe(expected)
  })

  it('maps errors', async () => {
    expect(await createHttpMediaGateway(BASE, stubFetch(json(504, { error: 'timeout' }))).exportClip(request)).toEqual({ ok: false, error: 'timeout' })
    expect(await createHttpMediaGateway(BASE, stubFetch(new Error('x'))).exportClip(request)).toEqual({ ok: false, error: 'network' })
  })
})
