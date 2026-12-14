// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import MediaPage from '../MediaPage.vue'
import {
  FACEBOOK_INFO,
  FACEBOOK_URL,
  YOUTUBE_INFO,
  YOUTUBE_URL,
  makeGateway,
  stubDownloadApis,
  type FakeGateway,
} from './fakeGateway'

function mountPage(gw: FakeGateway): VueWrapper {
  return mount(MediaPage, {
    attachTo: document.body,
    props: { gateway: gw },
    global: { provide: { gateway: gw } },
  })
}
const SEL_URL = '#media-url'
const SEL_START = '#clip-start'
const SEL_END = '#clip-end'
const buttonByText = (w: VueWrapper, text: string) => w.findAll('button').find((b) => b.text().includes(text))
// Alerts are always rendered (possibly empty), so keep only the ones with text.
const visibleAlerts = (w: VueWrapper): string[] =>
  w
    .findAll('[role="alert"]')
    .map((el) => el.text())
    .filter((text) => text !== '')
const RANGE_INVALID_MESSAGE = 'Khoảng thời gian cắt không hợp lệ.'
const RANGE_TOO_LONG_MESSAGE = 'Đoạn cắt quá dài. Tối đa 10 phút.'

async function load(w: VueWrapper, url: string) {
  await w.find(SEL_URL).setValue(url)
  await w.find('form').trigger('submit')
  await flushPromises()
}

describe('MediaPage', () => {
  beforeEach(() => {
    stubDownloadApis()
  })
  afterEach(() => {
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('shows title, formatted duration and Audio/Video choices after loading', async () => {
    const w = mountPage(makeGateway(YOUTUBE_INFO))
    await load(w, YOUTUBE_URL)
    expect(w.text()).toContain(YOUTUBE_INFO.title)
    expect(w.text()).toContain('03:35')
    expect(w.text()).toContain('Audio')
    expect(w.text()).toContain('Video')
  })

  it('selecting Video exports with format video', async () => {
    const gw = makeGateway(YOUTUBE_INFO)
    const w = mountPage(gw)
    await load(w, YOUTUBE_URL)
    const video = w.findAll('input[type="radio"]').find((r) => r.element.parentElement?.textContent?.includes('Video'))
    await video!.setValue(true)
    await buttonByText(w, 'Cắt & tải xuống')!.trigger('click')
    await flushPromises()
    expect(gw.exportClip.mock.calls[0]![0].format).toBe('video')
  })

  it('YouTube info shows an embed iframe whose start/end follow the range', async () => {
    const w = mountPage(makeGateway(YOUTUBE_INFO))
    await load(w, YOUTUBE_URL)
    const src = () => w.find('iframe').attributes('src') ?? ''
    expect(src()).toContain('/embed/abc123XYZ_0')
    expect(src()).toMatch(/start=0\b/)
    expect(src()).toMatch(/end=215\b/)
    const start = w.find(SEL_START)
    const end = w.find(SEL_END)
    await start.setValue('0:10')
    await start.trigger('change')
    await end.setValue('1:30.900')
    await end.trigger('change')
    expect(src()).toMatch(/start=10\b/)
    expect(src()).toMatch(/end=90\b/)
  })

  it('Facebook info has no iframe but a listen button', async () => {
    const w = mountPage(makeGateway(FACEBOOK_INFO))
    await load(w, FACEBOOK_URL)
    expect(w.find('iframe').exists()).toBe(false)
    expect(buttonByText(w, 'Nghe thử đoạn cắt')).toBeDefined()
  })

  it('warns and disables download when end exceeds duration', async () => {
    const w = mountPage(makeGateway(FACEBOOK_INFO))
    await load(w, FACEBOOK_URL)
    const end = w.find(SEL_END)
    await end.setValue('5:00')
    await end.trigger('change')
    expect((buttonByText(w, 'Cắt & tải xuống')!.element as HTMLButtonElement).disabled).toBe(true)
    expect(visibleAlerts(w)).toContain(RANGE_INVALID_MESSAGE)
  })

  it('warns and disables download when clip exceeds 10 minutes', async () => {
    const gw = makeGateway({ ...YOUTUBE_INFO, durationMs: 1_800_000 })
    const w = mountPage(gw)
    await load(w, YOUTUBE_URL)
    const end = w.find(SEL_END)
    await end.setValue('11:00')
    await end.trigger('change')
    expect((buttonByText(w, 'Cắt & tải xuống')!.element as HTMLButtonElement).disabled).toBe(true)
    expect(visibleAlerts(w)).toContain(RANGE_TOO_LONG_MESSAGE)
  })

  it('returns to an empty link form after download completes', async () => {
    const gw = makeGateway(YOUTUBE_INFO)
    const w = mountPage(gw)
    await load(w, YOUTUBE_URL)
    await buttonByText(w, 'Cắt & tải xuống')!.trigger('click')
    await flushPromises()
    expect(gw.exportClip).toHaveBeenCalledTimes(1)
    expect((w.find(SEL_URL).element as HTMLInputElement).value).toBe('')
    expect(w.text()).not.toContain(YOUTUBE_INFO.title)
  })
})
