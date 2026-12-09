// Specs for T-35/s3 (media transcript verification + exams UI).
// Components: Pages/Media/Show.vue (props: item, exams, exam_request),
// Pages/Media/Index.vue (props: items) and Pages/Media/Exam.vue (props: item, exam).
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { usePage } from '../../../legacy/application/navigation'
import type { MediaSummary } from '../../../legacy/domain/models'
import Exam from '../../../legacy/presentation/Pages/Media/Exam.vue'
import Index from '../../../legacy/presentation/Pages/Media/Index.vue'
import Show from '../../../legacy/presentation/Pages/Media/Show.vue'
import type {
  ExamLevel,
  ExamQuestion,
  ExamQuestionType,
  ExamRequest,
  ExamSource,
  ExamSummary,
  ListeningExam,
} from '../domain/listening-exam'

const mocks = vi.hoisted(() => ({ request: vi.fn() }))
vi.mock('../infrastructure/foreign-api', () => ({
  foreignRequest: mocks.request,
}))

const MEDIA_ID = 5
const QUESTION_COUNT = 10
const CORRECT_COUNT = 7
const OPTION_COUNT = 4
const CREATED_AT = '2026-01-01T00:00:00Z'
const ACTIONS_ENDPOINT = '/actions'
const QUESTION_TYPES: ExamQuestionType[] = [
  'vocabulary',
  'context',
  'detail',
  'paraphrase',
]
const TYPE_LABELS = ['Từ vựng', 'Ngữ cảnh', 'Nội dung', 'Diễn đạt lại']

interface ActionBody {
  path: string
  method: string
  data?: unknown
}

function at<T>(items: T[], index: number): T {
  const found = items[index]
  if (found === undefined) throw new Error(`no item at index ${index}`)
  return found
}

const global = {
  stubs: {
    AppLayout: { template: '<div><slot /></div>' },
    YouTubeSyncedPlayer: {
      template: '<div class="player"><slot name="toolbar-actions" /></div>',
    },
    RouterLink: {
      props: ['to'],
      template: '<a :href="to"><slot /></a>',
    },
    Teleport: true,
  },
}

function actions(): ActionBody[] {
  return mocks.request.mock.calls
    .filter(([path]) => path === ACTIONS_ENDPOINT)
    .map(([, init]) => JSON.parse((init as RequestInit).body as string))
}

function exam(id: number, level: ExamLevel, source: ExamSource): ExamSummary {
  return {
    id,
    level,
    source,
    question_count: QUESTION_COUNT,
    created_at: CREATED_AT,
  }
}

async function showPage(
  overrides: {
    verified?: boolean
    transcript?: string | null
    difficulty?: string
    exams?: ExamSummary[]
    examRequest?: ExamRequest | null
  } = {},
) {
  const {
    verified = false,
    transcript = 'Hello world',
    difficulty = 'intermediate',
    exams = [],
    examRequest = null,
  } = overrides
  const item = {
    id: MEDIA_ID,
    title: 'Video',
    type: 'youtube',
    source_id: 'abc',
    url: 'https://example.com/video',
    frequency: null,
    difficulty,
    difficulty_label: null,
    transcript,
    transcript_segments: null,
    analysis_status: null,
    transcript_verified_at: verified ? CREATED_AT : null,
  }
  const wrapper = mount(Show, {
    props: { item, exams, exam_request: examRequest },
    global,
  })
  await wrapper.get('[aria-haspopup="dialog"]').trigger('click')
  return wrapper
}

function request(status: ExamRequest['status'], error: string | null = null) {
  return {
    id: 1,
    level: 'easy' as const,
    status,
    error,
    created_at: CREATED_AT,
  }
}

function button(wrapper: Awaited<ReturnType<typeof showPage>>, label: string) {
  const found = wrapper.findAll('button').find((b) => b.text().includes(label))
  if (!found) throw new Error(`button not found: ${label}`)
  return found
}

beforeEach(() => {
  mocks.request.mockReset()
  mocks.request.mockResolvedValue({})
  usePage().props.errors = {}
  vi.stubGlobal('localStorage', {
    getItem: () => null,
    setItem: vi.fn(),
  })
})

afterEach(() => {
  vi.unstubAllGlobals()
})

// 1. Verification toggle
it('shows unverified state and verifies the transcript', async () => {
  const wrapper = await showPage()
  expect(wrapper.text()).toContain('Chưa chuẩn hóa')
  await button(wrapper, 'Đánh dấu đã chuẩn hóa').trigger('click')
  await flushPromises()
  expect(at(actions(), 0)).toMatchObject({
    path: `/home/media/${MEDIA_ID}/verify-transcript`,
    method: 'POST',
  })
})

it('shows verified state and unmarks with DELETE', async () => {
  const wrapper = await showPage({ verified: true })
  expect(wrapper.text()).toContain('Đã chuẩn hóa transcript')
  await button(wrapper, 'Bỏ đánh dấu').trigger('click')
  await flushPromises()
  expect(at(actions(), 0)).toMatchObject({
    path: `/home/media/${MEDIA_ID}/verify-transcript`,
    method: 'DELETE',
  })
})

it('disables the toggle when the transcript is empty', async () => {
  const wrapper = await showPage({ transcript: '' })
  expect(
    button(wrapper, 'Đánh dấu đã chuẩn hóa').attributes('disabled'),
  ).toBeDefined()
})

// 2. "Tạo đề" button
it('disables "Tạo đề" with a hint when not verified', async () => {
  const wrapper = await showPage({ verified: false })
  expect(button(wrapper, 'Tạo đề').attributes('disabled')).toBeDefined()
  expect(wrapper.text()).toContain('Cần chuẩn hóa transcript trước')
})

it('preselects the media difficulty and sends the chosen level', async () => {
  const wrapper = await showPage({ verified: true, difficulty: 'advanced' })
  expect(button(wrapper, 'Khó').attributes('aria-pressed')).toBe('true')
  await button(wrapper, 'Trung bình').trigger('click')
  expect(button(wrapper, 'Trung bình').attributes('aria-pressed')).toBe('true')
  await button(wrapper, 'Tạo đề').trigger('click')
  await flushPromises()
  expect(at(actions(), 0)).toMatchObject({
    path: `/home/media/${MEDIA_ID}/exams`,
    method: 'POST',
    data: { level: 'medium' },
  })
})

it.each(['pending', 'running'] as const)(
  'disables "Tạo đề" while the request is %s',
  async (status) => {
    const wrapper = await showPage({
      verified: true,
      examRequest: request(status),
    })
    const create = button(wrapper, 'Đang tạo đề…')
    expect(create.attributes('disabled')).toBeDefined()
  },
)

it('shows the failure error and keeps the button enabled', async () => {
  const wrapper = await showPage({
    verified: true,
    examRequest: request('failed', 'boom'),
  })
  expect(wrapper.text()).toContain('boom')
  expect(button(wrapper, 'Tạo đề').attributes('disabled')).toBeUndefined()
})

it('shows a 400 error message inline', async () => {
  const message = 'Exam generation already in progress'
  mocks.request.mockRejectedValue(new Error(message))
  const wrapper = await showPage({ verified: true })
  await button(wrapper, 'Tạo đề').trigger('click')
  await flushPromises()
  expect(wrapper.text()).toContain(message)
})

// 3. Exam list
it('renders exam rows with badges, counts, sources and links', async () => {
  const wrapper = await showPage({
    verified: true,
    exams: [exam(9, 'easy', 'cron'), exam(10, 'hard', 'manual')],
  })
  const rows = wrapper.findAll('.exam-row')
  expect(rows).toHaveLength(2)
  const first = at(rows, 0)
  const second = at(rows, 1)
  expect(first.text()).toContain('Dễ')
  expect(first.text()).toContain('10 câu')
  expect(first.text()).toContain('Tự động')
  expect(second.text()).toContain('Khó')
  expect(second.text()).toContain('Tạo tay')
  // Real route is RoutePath.mediaExam (no /home prefix).
  expect(first.get('a').attributes('href')).toBe(`/media/${MEDIA_ID}/exams/9`)
  expect(second.get('a').attributes('href')).toBe(`/media/${MEDIA_ID}/exams/10`)
})

it('shows the empty state when there are no exams', async () => {
  expect((await showPage({ verified: true })).text()).toContain(
    'Chưa có đề nào',
  )
})

it('deletes an exam after confirm', async () => {
  vi.stubGlobal(
    'confirm',
    vi.fn(() => true),
  )
  const wrapper = await showPage({
    verified: true,
    exams: [exam(9, 'easy', 'cron')],
  })
  await wrapper.get('button[aria-label="Xóa đề"]').trigger('click')
  await flushPromises()
  expect(actions()).toHaveLength(1)
  expect(at(actions(), 0)).toMatchObject({
    path: `/home/media/${MEDIA_ID}/exams/9`,
    method: 'DELETE',
  })
})

it('sends nothing when the delete confirm is cancelled', async () => {
  vi.stubGlobal(
    'confirm',
    vi.fn(() => false),
  )
  const wrapper = await showPage({
    verified: true,
    exams: [exam(9, 'easy', 'cron')],
  })
  await wrapper.get('button[aria-label="Xóa đề"]').trigger('click')
  await flushPromises()
  expect(actions()).toHaveLength(0)
})

// 4. Index page
it('shows the verified badge and exam count only for verified items', () => {
  const base = {
    type: 'youtube',
    source_id: 'x',
    url: 'https://example.com/video',
    frequency: 'weekly',
    difficulty: 'intermediate',
  }
  const items: MediaSummary[] = [
    {
      ...base,
      id: 1,
      title: 'Verified one',
      transcript_verified_at: CREATED_AT,
      exam_count: 3,
    },
    { ...base, id: 2, title: 'Plain one', transcript_verified_at: null },
  ]
  const wrapper = mount(Index, { props: { items }, global })
  const cards = wrapper.findAll('.media-list-item')
  expect(cards).toHaveLength(2)
  expect(at(cards, 0).text()).toContain('Đã chuẩn hóa')
  expect(at(cards, 0).text()).toContain('3 đề')
  expect(at(cards, 1).text()).not.toContain('Đã chuẩn hóa')
})

// 5. Exam page
function examProps(): {
  item: { id: number; title: string }
  exam: ListeningExam
} {
  const questions: ExamQuestion[] = Array.from(
    { length: QUESTION_COUNT },
    (_, index) => ({
      type: QUESTION_TYPES[index % QUESTION_TYPES.length] ?? 'vocabulary',
      prompt: `Question ${index + 1}?`,
      options: Array.from(
        { length: OPTION_COUNT },
        (_, option) => `Q${index + 1} option ${option}`,
      ),
      answer: 0,
      explanation: `Explanation ${index + 1}`,
    }),
  )
  return {
    item: { id: MEDIA_ID, title: 'Video' },
    exam: {
      id: 9,
      level: 'easy',
      source: 'cron',
      created_at: CREATED_AT,
      questions,
    },
  }
}

function mountExam() {
  return mount(Exam, { props: examProps(), global })
}

async function choose(
  wrapper: ReturnType<typeof mountExam>,
  question: number,
  option: number,
) {
  const fieldset = at(wrapper.findAll('fieldset.exam-question'), question)
  await at(fieldset.findAll('input[type="radio"]'), option).setValue(true)
}

async function answerAll(
  wrapper: ReturnType<typeof mountExam>,
  correct: number,
) {
  for (let index = 0; index < QUESTION_COUNT; index++) {
    await choose(wrapper, index, index < correct ? 0 : 1)
  }
}

function submit(wrapper: ReturnType<typeof mountExam>) {
  const found = wrapper.findAll('button').find((b) => b.text() === 'Nộp bài')
  if (!found) throw new Error('submit button not found')
  return found
}

it('renders every question with its type label', () => {
  const wrapper = mountExam()
  expect(wrapper.findAll('fieldset.exam-question')).toHaveLength(QUESTION_COUNT)
  for (const label of TYPE_LABELS) expect(wrapper.text()).toContain(label)
})

it('keeps "Nộp bài" disabled until all questions are answered', async () => {
  const wrapper = mountExam()
  expect(submit(wrapper).attributes('disabled')).toBeDefined()
  for (let index = 0; index < QUESTION_COUNT - 1; index++) {
    await choose(wrapper, index, 0)
  }
  expect(submit(wrapper).attributes('disabled')).toBeDefined()
  await choose(wrapper, QUESTION_COUNT - 1, 0)
  expect(submit(wrapper).attributes('disabled')).toBeUndefined()
})

it('scores the exam and marks right and wrong options', async () => {
  const wrapper = mountExam()
  await answerAll(wrapper, CORRECT_COUNT)
  await submit(wrapper).trigger('click')
  expect(wrapper.text()).toContain(`${CORRECT_COUNT}/${QUESTION_COUNT}`)
  expect(wrapper.text()).toContain('Explanation 1')
  expect(wrapper.text()).toContain('Explanation 10')
  const wrongQuestion = at(wrapper.findAll('fieldset.exam-question'), 9)
  const options = wrongQuestion.findAll('label.exam-option')
  expect(at(options, 0).classes()).toContain('is-correct')
  expect(at(options, 1).classes()).toContain('is-wrong')
})

it('"Làm lại" clears the answers and the score', async () => {
  const wrapper = mountExam()
  await answerAll(wrapper, CORRECT_COUNT)
  await submit(wrapper).trigger('click')
  const retry = wrapper.findAll('button').find((b) => b.text() === 'Làm lại')
  if (!retry) throw new Error('retry button not found')
  await retry.trigger('click')
  expect(wrapper.text()).not.toContain(`${CORRECT_COUNT}/${QUESTION_COUNT}`)
  expect(wrapper.text()).not.toContain('Explanation 1')
  expect(submit(wrapper).attributes('disabled')).toBeDefined()
})
