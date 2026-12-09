// Specs for T-38/s1: the exam UI lives in a popup dialog opened by a small
// button, so it no longer hides the transcript (esp. on mobile).
// New implementation may not exist yet: these tests can fail until it lands.
import { mount } from '@vue/test-utils'
import { beforeEach, expect, it, vi } from 'vitest'
import type { ExamRequest, ExamRequestStatus } from '../domain/listening-exam'
import Show from '@/presentation/Pages/Media/Show.vue'

const mocks = vi.hoisted(() => ({ post: vi.fn() }))

vi.mock('@/application/navigation', () => ({
  Head: { template: '<span />' },
  Link: { template: '<a><slot /></a>' },
  usePage: () => ({ props: {} }),
  useForm: (initial: Record<string, unknown> = {}) => ({
    ...initial,
    processing: false,
    errors: {},
    post: mocks.post,
    delete: vi.fn(),
    clearErrors: vi.fn(),
  }),
  router: { reload: vi.fn() },
}))

const MEDIA_ID = 7
const DIALOG = '[role="dialog"]'
const DIALOG_NAME = 'Đề luyện nghe'
const CREATE_LABEL = 'Tạo đề'
const CREATING_LABEL = 'Đang tạo đề…'
const NEED_VERIFY_HINT = 'Cần chuẩn hóa transcript trước'
const EMPTY_LABEL = 'Chưa có đề nào'
const LEVEL_GROUP = '[aria-label="Chọn cấp độ"]'
const EXAMS_PATH_SUFFIX = `/home/media/${MEDIA_ID}/exams`
const CREATED_AT = '2026-01-01T00:00:00Z'

type RequestStatus = ExamRequestStatus

function examRequest(status: RequestStatus): ExamRequest {
  return { id: 1, level: 'easy', status, error: null, created_at: CREATED_AT }
}

function page(
  opts: {
    verified?: boolean
    status?: RequestStatus
    transcript?: string | null
  } = {},
) {
  const { verified = true, status, transcript = 'Hello world' } = opts
  return mount(Show, {
    attachTo: document.body,
    props: {
      item: {
        id: MEDIA_ID,
        title: 'Video',
        type: 'youtube',
        source_id: 'abc',
        url: null,
        frequency: null,
        difficulty: null,
        difficulty_label: null,
        transcript,
        transcript_segments: null,
        analysis_status: null,
        transcript_verified_at: verified ? CREATED_AT : null,
      },
      exams: [],
      exam_request: status ? examRequest(status) : null,
    },
    global: {
      stubs: {
        AppLayout: { template: '<div><slot /></div>' },
        YouTubeSyncedPlayer: {
          template: '<div class="player"><slot name="toolbar-actions" /></div>',
        },
        Teleport: true,
      },
    },
  })
}

type Wrapper = ReturnType<typeof page>

function opener(wrapper: Wrapper) {
  const found = wrapper
    .findAll('button')
    .find(
      (b) =>
        b.attributes('aria-haspopup') === 'dialog' ||
        (b.attributes('aria-label') ?? '').includes('đề'),
    )
  if (!found) throw new Error('exam popup opener button not found')
  return found
}

async function open(wrapper: Wrapper) {
  await opener(wrapper).trigger('click')
  return wrapper.get(DIALOG)
}

function createButton(wrapper: Wrapper) {
  const found = wrapper
    .get(DIALOG)
    .findAll('button')
    .find(
      (b) =>
        b.text().includes(CREATE_LABEL) || b.text().includes(CREATING_LABEL),
    )
  if (!found) throw new Error('create button not found in dialog')
  return found
}

beforeEach(() => {
  mocks.post.mockReset()
  document.body.innerHTML = ''
  vi.stubGlobal('localStorage', { getItem: () => null, setItem: vi.fn() })
})

it('renders no inline exam UI, only a small opener button', () => {
  const wrapper = page()
  expect(wrapper.find(DIALOG).exists()).toBe(false)
  expect(wrapper.find(LEVEL_GROUP).exists()).toBe(false)
  expect(
    wrapper.findAll('button').some((b) => b.text().trim() === CREATE_LABEL),
  ).toBe(false)
  expect(wrapper.text()).not.toContain(EMPTY_LABEL)
  expect(opener(wrapper).exists()).toBe(true)
  wrapper.unmount()
})

it('opens a named dialog with level picker, create button and empty state', async () => {
  const wrapper = page()
  const dialog = await open(wrapper)
  expect(
    dialog.attributes('aria-label') ?? dialog.find('h2, h3').text(),
  ).toContain(DIALOG_NAME)
  expect(dialog.find(LEVEL_GROUP).exists()).toBe(true)
  expect(dialog.find(LEVEL_GROUP).findAll('button').length).toBeGreaterThan(0)
  expect(createButton(wrapper).exists()).toBe(true)
  expect(dialog.text()).toContain(EMPTY_LABEL)
  wrapper.unmount()
})

it('closes with the close button', async () => {
  const wrapper = page()
  const dialog = await open(wrapper)
  const close = dialog
    .findAll('button')
    .find((b) => /đóng|close/i.test(b.attributes('aria-label') ?? b.text()))
  if (!close) throw new Error('close button not found')
  await close.trigger('click')
  expect(wrapper.find(DIALOG).exists()).toBe(false)
  wrapper.unmount()
})

it('closes by clicking the backdrop', async () => {
  const wrapper = page()
  await open(wrapper)
  const backdrop = wrapper.get('[class*="backdrop"], [class*="overlay"]')
  await backdrop.trigger('click')
  expect(wrapper.find(DIALOG).exists()).toBe(false)
  wrapper.unmount()
})

it('closes with the Escape key', async () => {
  const wrapper = page()
  const dialog = await open(wrapper)
  await dialog.trigger('keydown', { key: 'Escape' })
  if (wrapper.find(DIALOG).exists()) {
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await wrapper.vm.$nextTick()
  }
  expect(wrapper.find(DIALOG).exists()).toBe(false)
  wrapper.unmount()
})

it('disables create and shows a hint when transcript is not verified', async () => {
  const wrapper = page({ verified: false })
  const dialog = await open(wrapper)
  expect(createButton(wrapper).attributes('disabled')).toBeDefined()
  expect(dialog.text()).toContain(NEED_VERIFY_HINT)
  wrapper.unmount()
})

it('enables create when verified and posts to the exams endpoint', async () => {
  const wrapper = page({ verified: true })
  await open(wrapper)
  const create = createButton(wrapper)
  expect(create.attributes('disabled')).toBeUndefined()
  await create.trigger('click')
  expect(mocks.post).toHaveBeenCalledTimes(1)
  expect(String(mocks.post.mock.calls[0]?.[0])).toMatch(
    new RegExp(`${EXAMS_PATH_SUFFIX}$`),
  )
  wrapper.unmount()
})

it.each(['pending', 'running'] as const)(
  'shows a disabled "Đang tạo đề…" button while the request is %s',
  async (status) => {
    const wrapper = page({ verified: true, status })
    await open(wrapper)
    const create = createButton(wrapper)
    expect(create.text()).toContain(CREATING_LABEL)
    expect(create.attributes('disabled')).toBeDefined()
    wrapper.unmount()
  },
)

it('keeps the transcript visible and toggleable while the exam UI is closed', async () => {
  const wrapper = page({ verified: true, status: 'running' })
  const body = wrapper.get('#media-transcript-body')
  expect(body.isVisible()).toBe(true)
  expect(body.text()).toContain('Hello world')
  expect(wrapper.find(DIALOG).exists()).toBe(false)

  const toggle = wrapper.get('.transcript-collapse-toggle')
  expect(toggle.attributes('aria-label')).toMatch(/Hide transcript/i)
  await toggle.trigger('click')
  expect(body.isVisible()).toBe(false)
  expect(toggle.attributes('aria-label')).toMatch(/Show transcript/i)
  await toggle.trigger('click')
  expect(body.isVisible()).toBe(true)
  wrapper.unmount()
})
