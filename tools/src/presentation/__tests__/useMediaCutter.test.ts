// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { isRef, type Ref } from 'vue'
import { useMediaCutter } from '../useMediaCutter'
import { describeError, OutputFormat } from '../../media/domain/media'
import {
  FACEBOOK_INFO,
  LONG_INFO,
  YOUTUBE_INFO,
  YOUTUBE_URL,
  makeGateway,
  stubDownloadApis,
} from './fakeGateway'

// Unwraps refs/computed so assertions don't depend on how state is exposed.
function val<T>(x: T | Ref<T>): T {
  return isRef(x) ? x.value : x
}
// The composable's return shape is not specified in detail; read through a loose view.
type Loose = Record<string, unknown>
const get = (c: unknown, key: string): unknown => val((c as Loose)[key])
const call = (c: unknown, key: string, ...args: unknown[]) =>
  ((c as Loose)[key] as (...a: unknown[]) => unknown)(...args)

describe('useMediaCutter', () => {
  let apis: ReturnType<typeof stubDownloadApis>
  beforeEach(() => {
    apis = stubDownloadApis()
  })
  afterEach(() => vi.restoreAllMocks())

  it('starts idle with no info', () => {
    const c = useMediaCutter(makeGateway())
    expect(get(c, 'status')).toBe('idle')
    expect(get(c, 'info')).toBeNull()
  })

  it('load success sets info, default range and audio format', async () => {
    const gw = makeGateway(YOUTUBE_INFO)
    const c = useMediaCutter(gw)
    await call(c, 'load', YOUTUBE_URL)
    expect(gw.fetchInfo).toHaveBeenCalledWith(YOUTUBE_URL)
    expect(get(c, 'info')).toEqual(YOUTUBE_INFO)
    expect(get(c, 'range')).toEqual({ startMs: 0, endMs: 215_000 })
    expect(get(c, 'format')).toBe(OutputFormat.Audio)
  })

  it('caps default range at 10 minutes for long media', async () => {
    const c = useMediaCutter(makeGateway(LONG_INFO))
    await call(c, 'load', YOUTUBE_URL)
    expect(get(c, 'range')).toEqual({ startMs: 0, endMs: 600_000 })
  })

  it('load error shows Vietnamese message and no info', async () => {
    const gw = makeGateway()
    gw.fetchInfo.mockResolvedValue({ ok: false, error: 'unsupported_host' })
    const c = useMediaCutter(gw)
    await call(c, 'load', 'https://example.com/x')
    expect(get(c, 'info')).toBeNull()
    expect(get(c, 'error')).toBe(describeError('unsupported_host'))
  })

  it('valid start/end strings update the range', async () => {
    const c = useMediaCutter(makeGateway())
    await call(c, 'load', YOUTUBE_URL)
    call(c, 'setStart', '0:10')
    call(c, 'setEnd', '1:30.500')
    expect(get(c, 'range')).toEqual({ startMs: 10_000, endMs: 90_500 })
  })

  it('invalid time string reports an error and keeps the range', async () => {
    const c = useMediaCutter(makeGateway())
    await call(c, 'load', YOUTUBE_URL)
    const before = { ...(get(c, 'range') as object) }
    call(c, 'setStart', 'abc')
    expect(get(c, 'range')).toEqual(before)
    expect(get(c, 'startError') ?? get(c, 'rangeError')).toBeTruthy()
  })

  it('download exports once with exact url/format/range then resets and revokes', async () => {
    const gw = makeGateway()
    const c = useMediaCutter(gw)
    await call(c, 'load', YOUTUBE_URL)
    call(c, 'setStart', '5')
    call(c, 'setEnd', '65')
    await call(c, 'download')
    expect(gw.exportClip).toHaveBeenCalledTimes(1)
    expect(gw.exportClip).toHaveBeenCalledWith({
      url: YOUTUBE_URL,
      format: 'audio',
      range: { startMs: 5_000, endMs: 65_000 },
    })
    expect(apis.createObjectURL).toHaveBeenCalledTimes(1)
    expect(apis.click).toHaveBeenCalledTimes(1)
    expect(apis.revokeObjectURL).toHaveBeenCalledWith('blob:fake-1')
    expect(get(c, 'status')).toBe('idle')
    expect(get(c, 'info')).toBeNull()
    expect(get(c, 'url')).toBe('')
    expect(get(c, 'blob') ?? null).toBeNull()
  })

  it('is exporting during download and ignores a second call', async () => {
    const gw = makeGateway()
    let release!: () => void
    gw.exportClip.mockImplementation(
      () =>
        new Promise((resolve) => {
          release = () =>
            resolve({ ok: true, value: { blob: new Blob(['x']), fileName: 'c.mp3' } })
        }),
    )
    const c = useMediaCutter(gw)
    await call(c, 'load', YOUTUBE_URL)
    const first = call(c, 'download') as Promise<void>
    await Promise.resolve()
    expect(get(c, 'status')).toBe('exporting')
    await call(c, 'download')
    expect(gw.exportClip).toHaveBeenCalledTimes(1)
    release()
    await first
    expect(get(c, 'status')).toBe('idle')
  })

  it('export error keeps info and range and shows a message', async () => {
    const gw = makeGateway(FACEBOOK_INFO)
    gw.exportClip.mockResolvedValue({ ok: false, error: 'timeout' })
    const c = useMediaCutter(gw)
    await call(c, 'load', 'https://www.facebook.com/reel/1')
    call(c, 'setEnd', '30')
    await call(c, 'download')
    expect(get(c, 'info')).toEqual(FACEBOOK_INFO)
    expect(get(c, 'range')).toEqual({ startMs: 0, endMs: 30_000 })
    expect(get(c, 'error')).toBe(describeError('timeout'))
    expect(apis.click).not.toHaveBeenCalled()
  })

  it('reset clears all state', async () => {
    const c = useMediaCutter(makeGateway())
    await call(c, 'load', YOUTUBE_URL)
    call(c, 'reset')
    expect(get(c, 'status')).toBe('idle')
    expect(get(c, 'info')).toBeNull()
    expect(get(c, 'url')).toBe('')
  })
})
