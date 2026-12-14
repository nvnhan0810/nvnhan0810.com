// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi, type MockInstance } from 'vitest'
import { defineComponent, type ComponentPublicInstance } from 'vue'
import { mount, type VueWrapper } from '@vue/test-utils'
import { Phase, useMediaCutter } from '../useMediaCutter'
import { describeError, OutputFormat } from '../../media/domain/media'
import type { MediaGateway } from '../../media/application/media'
import {
  FACEBOOK_INFO,
  LONG_INFO,
  YOUTUBE_INFO,
  YOUTUBE_URL,
  makeGateway,
  stubDownloadApis,
} from './fakeGateway'

type Cutter = ReturnType<typeof useMediaCutter>

const SHORT_INFO = { ...YOUTUBE_INFO, durationMs: 180_000 }

const mounted: VueWrapper<ComponentPublicInstance>[] = []

// useMediaCutter registers onBeforeUnmount, so it must run inside a component's setup().
function mountCutter(gateway: MediaGateway): Cutter {
  let cutter: Cutter | undefined
  const Host = defineComponent({
    setup() {
      cutter = useMediaCutter(gateway)
      return () => null
    },
  })
  mounted.push(mount(Host))
  if (cutter === undefined) throw new Error('useMediaCutter did not run inside setup()')
  return cutter
}

// Sets the URL the way the form does, then loads it.
async function loadUrl(c: Cutter, url: string) {
  c.url.value = url
  await c.load()
}

describe('useMediaCutter', () => {
  let apis: ReturnType<typeof stubDownloadApis>
  let warn: MockInstance<(...data: unknown[]) => void>
  beforeEach(() => {
    apis = stubDownloadApis()
    warn = vi.spyOn(console, 'warn')
  })
  afterEach(() => {
    mounted.splice(0).forEach((w) => w.unmount())
    vi.restoreAllMocks()
  })

  it('starts idle with no info', () => {
    const c = mountCutter(makeGateway())
    expect(c.phase.value).toBe(Phase.Idle)
    expect(c.info.value).toBeNull()
    expect(c.exporting.value).toBe(false)
    expect(c.loading.value).toBe(false)
  })

  it('load success sets info, default range and audio format', async () => {
    const gw = makeGateway(YOUTUBE_INFO)
    const c = mountCutter(gw)
    await loadUrl(c, YOUTUBE_URL)
    expect(gw.fetchInfo).toHaveBeenCalledWith(YOUTUBE_URL)
    expect(c.info.value).toEqual(YOUTUBE_INFO)
    expect(c.range.value).toEqual({ startMs: 0, endMs: 215_000 })
    expect(c.format.value).toBe(OutputFormat.Audio)
    expect(c.canExport.value).toBe(true)
  })

  it('caps default range at 10 minutes for long media', async () => {
    const c = mountCutter(makeGateway(LONG_INFO))
    await loadUrl(c, YOUTUBE_URL)
    expect(c.range.value).toEqual({ startMs: 0, endMs: 600_000 })
  })

  it('load error shows Vietnamese message and no info', async () => {
    const gw = makeGateway()
    gw.fetchInfo.mockResolvedValue({ ok: false, error: 'unsupported_host' })
    const c = mountCutter(gw)
    await loadUrl(c, 'https://example.com/x')
    expect(c.info.value).toBeNull()
    expect(c.errorMessage.value).toBe(describeError('unsupported_host'))
  })

  it('valid start/end text updates the range', async () => {
    const c = mountCutter(makeGateway())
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
    const c = mountCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    const before = { ...c.range.value }
    c.startText.value = 'abc'
    c.commitText('start')
    expect(c.range.value).toEqual(before)
    expect(c.startError.value).toBeTruthy()
  })

  it('end time past the media duration shows an error, keeps the range and disables export', async () => {
    const c = mountCutter(makeGateway(SHORT_INFO))
    await loadUrl(c, YOUTUBE_URL)
    const before = { ...c.range.value }
    c.endText.value = '5:00'
    c.commitText('end')
    expect(c.endError.value).toBeTruthy()
    expect(c.range.value).toEqual(before)
    expect(c.canExport.value).toBe(false)
  })

  it('a valid end time after an error clears the error and re-enables export', async () => {
    const c = mountCutter(makeGateway(SHORT_INFO))
    await loadUrl(c, YOUTUBE_URL)
    c.endText.value = '5:00'
    c.commitText('end')
    c.endText.value = '1:00'
    c.commitText('end')
    expect(c.endError.value).toBeNull()
    expect(c.range.value.endMs).toBe(60_000)
    expect(c.canExport.value).toBe(true)
  })

  it('a clip longer than 10 minutes on 30-minute media shows the too-long error and disables export', async () => {
    const c = mountCutter(makeGateway(LONG_INFO))
    await loadUrl(c, YOUTUBE_URL)
    c.endText.value = '11:00'
    c.commitText('end')
    expect(c.endError.value).toBe(describeError('range_too_long'))
    expect(c.canExport.value).toBe(false)
  })

  it('an unparseable start time disables export until a valid move clears the error', async () => {
    const c = mountCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    c.startText.value = 'abc'
    c.commitText('start')
    expect(c.startError.value).toBeTruthy()
    expect(c.canExport.value).toBe(false)
    c.moveTo('start', 20_000)
    expect(c.startError.value).toBeNull()
    expect(c.canExport.value).toBe(true)
  })

  it('export does not call the gateway while an input error blocks export', async () => {
    const gw = makeGateway(SHORT_INFO)
    const c = mountCutter(gw)
    await loadUrl(c, YOUTUBE_URL)
    c.endText.value = '5:00'
    c.commitText('end')
    await c.exportAndDownload()
    expect(gw.exportClip).not.toHaveBeenCalled()
  })

  it('moveTo moves a handle within the range', async () => {
    const c = mountCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    c.moveTo('start', 20_000)
    expect(c.range.value.startMs).toBe(20_000)
    expect(c.range.value.endMs).toBe(215_000)
  })

  it('exportAndDownload exports once with exact url/format/range then resets and revokes', async () => {
    const gw = makeGateway()
    const c = mountCutter(gw)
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
    const c = mountCutter(gw)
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
    const c = mountCutter(gw)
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
    const c = mountCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    c.reset()
    expect(c.phase.value).toBe(Phase.Idle)
    expect(c.info.value).toBeNull()
    expect(c.url.value).toBe('')
  })

  it('does not emit Vue lifecycle warnings when created inside a component', async () => {
    const c = mountCutter(makeGateway())
    await loadUrl(c, YOUTUBE_URL)
    mounted.splice(0).forEach((w) => w.unmount())
    const vueWarnings = warn.mock.calls.filter((args) => String(args[0]).includes('[Vue warn]'))
    expect(vueWarnings).toEqual([])
  })
})
