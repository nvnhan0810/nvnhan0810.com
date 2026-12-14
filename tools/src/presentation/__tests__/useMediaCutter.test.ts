// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Phase, useMediaCutter } from '../useMediaCutter'
import { describeError, OutputFormat } from '../../media/domain/media'
import {
  FACEBOOK_INFO,
  LONG_INFO,
  YOUTUBE_INFO,
  YOUTUBE_URL,
  makeGateway,
  stubDownloadApis,
} from './fakeGateway'

// Sets the URL the way the form does, then loads it.
async function loadUrl(c: ReturnType<typeof useMediaCutter>, url: string) {
  c.url.value = url
  await c.load()
}

describe('useMediaCutter', () => {
  let apis: ReturnType<typeof stubDownloadApis>
  beforeEach(() => {
    apis = stubDownloadApis()
  })
  afterEach(() => vi.restoreAllMocks())

  it('starts idle with no info', () => {
    const c = useMediaCutter(makeGateway())
    expect(c.phase.value).toBe(Phase.Idle)
    expect(c.info.value).toBeNull()
    expect(c.exporting.value).toBe(false)
    expect(c.loading.value).toBe(false)
  })

  it('load success sets info, default range and audio format', async () => {
    const gw = makeGateway(YOUTUBE_INFO)
    const c = useMediaCutter(gw)
    await loadUrl(c, YOUTUBE_URL)
    expect(gw.fetchInfo).toHaveBeenCalledWith(YOUTUBE_URL)
    expect(c.info.value).toEqual(YOUTUBE_INFO)
    expect(c.range.value).toEqual({ startMs: 0, endMs: 215_000 })
    expect(c.format.value).toBe(OutputFormat.Audio)
    expect(c.canExport.value).toBe(true)
  })

  it('caps default range at 10 minutes for long media', async () => {
    const c = useMediaCutter(makeGateway(LONG_INFO))
    await loadUrl(c, YOUTUBE_URL)
    expect(c.range.value).toEqual({ startMs: 0, endMs: 600_000 })
  })

  it('load error shows Vietnamese message and no info', async () => {
    const gw = makeGateway()
    gw.fetchInfo.mockResolvedValue({ ok: false, error: 'unsupported_host' })
    const c = useMediaCutter(gw)
    await loadUrl(c, 'https://example.com/x')
    expect(c.info.value).toBeNull()
    expect(c.errorMessage.value).toBe(describeError('unsupported_host'))
  })

  it('valid start/end text updates the range', async () => {
    const c = useMediaCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    c.startText.value = '0:10'
    c.commitText('start')
    c.endText.value = '1:30.500'
    c.commitText('end')
    expect(c.range.value).toEqual({ startMs: 10_000, endMs: 90_500 })
    expect(c.startError.value).toBeFalsy()
    expect(c.endError.value).toBeFalsy()
  })

  it('invalid time text reports an error at the field and keeps the range', async () => {
    const c = useMediaCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    const before = { ...c.range.value }
    c.startText.value = 'abc'
    c.commitText('start')
    expect(c.range.value).toEqual(before)
    expect(c.startError.value).toBeTruthy()
  })

  it('moveTo moves a handle within the range', async () => {
    const c = useMediaCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    c.moveTo('start', 20_000)
    expect(c.range.value.startMs).toBe(20_000)
    expect(c.range.value.endMs).toBe(215_000)
  })

  it('exportAndDownload exports once with exact url/format/range then resets and revokes', async () => {
    const gw = makeGateway()
    const c = useMediaCutter(gw)
    await loadUrl(c, YOUTUBE_URL)
    c.startText.value = '5'
    c.commitText('start')
    c.endText.value = '65'
    c.commitText('end')
    await c.exportAndDownload()
    expect(gw.exportClip).toHaveBeenCalledTimes(1)
    expect(gw.exportClip).toHaveBeenCalledWith({
      url: YOUTUBE_URL,
      format: 'audio',
      range: { startMs: 5_000, endMs: 65_000 },
    })
    expect(apis.createObjectURL).toHaveBeenCalledTimes(1)
    expect(apis.click).toHaveBeenCalledTimes(1)
    expect(apis.revokeObjectURL).toHaveBeenCalledWith('blob:fake-1')
    expect(c.phase.value).toBe(Phase.Idle)
    expect(c.info.value).toBeNull()
    expect(c.url.value).toBe('')
    expect(c.exporting.value).toBe(false)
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
    await loadUrl(c, YOUTUBE_URL)
    const first = c.exportAndDownload()
    await Promise.resolve()
    expect(c.exporting.value).toBe(true)
    await c.exportAndDownload()
    expect(gw.exportClip).toHaveBeenCalledTimes(1)
    release()
    await first
    expect(c.exporting.value).toBe(false)
    expect(c.phase.value).toBe(Phase.Idle)
  })

  it('export error keeps info and range and shows a message', async () => {
    const gw = makeGateway(FACEBOOK_INFO)
    gw.exportClip.mockResolvedValue({ ok: false, error: 'timeout' })
    const c = useMediaCutter(gw)
    await loadUrl(c, 'https://www.facebook.com/reel/1')
    c.endText.value = '30'
    c.commitText('end')
    await c.exportAndDownload()
    expect(c.info.value).toEqual(FACEBOOK_INFO)
    expect(c.range.value).toEqual({ startMs: 0, endMs: 30_000 })
    expect(c.errorMessage.value).toBe(describeError('timeout'))
    expect(c.exporting.value).toBe(false)
    expect(apis.click).not.toHaveBeenCalled()
  })

  it('reset clears all state', async () => {
    const c = useMediaCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    c.reset()
    expect(c.phase.value).toBe(Phase.Idle)
    expect(c.info.value).toBeNull()
    expect(c.url.value).toBe('')
  })
})
