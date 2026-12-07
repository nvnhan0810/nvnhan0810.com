// Specs for T-35/s3 (media transcript verification + exams UI).
// The implementation may not exist yet: assumed component paths/props are
// Pages/Media/Show.vue (props: item, exams, exam_request), Pages/Media/Index.vue
// and Pages/Media/ExamShow.vue (props: item, exam).
import { flushPromises, mount } from '@vue/test-utils'
import { beforeEach, expect, it, vi } from 'vitest'
import Index from '../../../legacy/presentation/Pages/Media/Index.vue'
import Show from '../../../legacy/presentation/Pages/Media/Show.vue'
import ExamShow from '../../../legacy/presentation/Pages/Media/ExamShow.vue'

const mocks = vi.hoisted(() => ({ request: vi.fn() }))
vi.mock('../infrastructure/foreign-api', () => ({
  foreignRequest: mocks.request,
}))

const MEDIA_ID = 5
const QUESTION_COUNT = 10
const CORRECT_COUNT = 7
const OPTION_COUNT = 4
const QUESTION_TYPES = ['vocabulary', 'context', 'content', 'paraphrase']
const TYPE_LABELS = ['Từ vựng', 'Ngữ cảnh', 'Nội dung', 'Diễn đạt lại']

interface ActionBody {
  path: string
  method: string
  data?: unknown
}
interface ExamRequest {
  status: string
  error?: string | null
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
    .filter(([path]) => path === '/actions')
    .map(([, init]) => JSON.parse((init as RequestInit).body as string))
}

function exam(id: number, level: string, source: string) {
  return { id, level, question_count: QUESTION_COUNT, source }
}

function showPage(
  overrides: {
    verified?: boolean
    transcript?: string | null
    difficulty?: string
    exams?: ReturnType<typeof exam>[]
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
    url: null,
    frequency: null,
    difficulty,
    difficulty_label: null,
    transcript,
    transcript_segments: null,
    analysis_status: null,
    transcript_verified_at: verified ? '2026-01-01T00:00:00Z' : null,
    exams,
    exam_request: examRequest,
  }
  return mount(Show, {
    props: { item, exams, exam_request: examRequest },
    global,
  })
}

function button(wrapper: ReturnType<typeof showPage>, label: string) {
  const found = wrapper.findAll('button').find((b) => b.text().includes(label))
  if (!found) throw new Error(`button not found: ${label}`)
  return found
}

beforeEach(() => {
  mocks.request.mockReset()
  mocks.request.mockResolvedValue({})
  vi.stubGlobal('localStorage', {
    getItem: () => null,
    setItem: vi.fn(),
  })
})

// 1. Verification toggle
it('shows unverified state and verifies the transcript', async () => {
  const wrapper = showPage()
  expect(wrapper.text()).toContain('Chưa chuẩn hóa')
  await button(wrapper, 'Đánh dấu đã chuẩn hóa').trigger('click')
  await flushPromises()
  expect(actions()[0]).toMatchObject({
    path: `/home/media/${MEDIA_ID}/verify-transcript`,
    method: 'POST',
  })
})

it('shows verified state and unmarks with DELETE', async () => {
  const wrapper = showPage({ verified: true })
  expect(wrapper.text()).toContain('Đã chuẩn hóa transcript')
  await button(wrapper, 'Bỏ đánh dấu').trigger('click')
  await flushPromises()
  expect(actions()[0]).toMatchObject({
    path: `/home/media/${MEDIA_ID}/verify-transcript`,
    method: 'DELETE',
  })
})

it('disables the toggle when the transcript is empty', () => {
  const wrapper = showPage({ transcript: '' })
  expect(
    button(wrapper, 'Đánh dấu đã chuẩn hóa').attributes('disabled'),
  ).toBeDefined()
})

// 2. "Tạo đề" button
it('disables "Tạo đề" with a hint when not verified', () => {
  const wrapper = showPage({ verified: false })
  expect(button(wrapper, 'Tạo đề').attributes('disabled')).toBeDefined()
  expect(wrapper.text()).toContain('Cần chuẩn hóa transcript trước')
})

it('preselects the media difficulty and sends the chosen level', async () => {
  const wrapper = showPage({ verified: true, difficulty: 'advanced' })
  const hard = wrapper.get('input[type="radio"][value="hard"]')
  expect((hard.element as HTMLInputElement).checked).toBe(true)
  expect(wrapper.text()).toContain('Khó')
  await wrapper.get('input[type="radio"][value="medium"]').setValue(true)
  await button(wrapper, 'Tạo đề').trigger('click')
  await flushPromises()
  expect(actions()[0]).toMatchObject({
    path: `/home/media/${MEDIA_ID}/exams`,
    method: 'POST',
    data: { level: 'medium' },
  })
})

it.each(['pending', 'running'])(
  'disables "Tạo đề" while the request is %s',
  (status) => {
    const wrapper = showPage({ verified: true, examRequest: { status } })
    expect(wrapper.text()).toContain('Đang tạo đề…')
    expect(button(wrapper, 'Tạo đề').attributes('disabled')).toBeDefined()
  },
)

it('shows the failure error and keeps the button enabled', () => {
  const wrapper = showPage({
    verified: true,
    examRequest: { status: 'failed', error: 'boom' },
  })
  expect(wrapper.text()).toContain('boom')
  expect(button(wrapper, 'Tạo đề').attributes('disabled')).toBeUndefined()
})

it('shows a 400 error message inline', async () => {
  const message = 'Exam generation already in progress'
  mocks.request.mockRejectedValue(new Error(message))
  const wrapper = showPage({ verified: true })
  await button(wrapper, 'Tạo đề').trigger('click')
  await flushPromises()
  expect(wrapper.text()).toContain(message)
})

// 3. Exam list
it('renders exam rows with badges, counts, sources and links', () => {
  const wrapper = showPage({
    verified: true,
    exams: [exam(9, 'easy', 'auto'), exam(10, 'hard', 'manual')],
  })
  const rows = wrapper.findAll('[data-testid="exam-row"]')
  expect(rows).toHaveLength(2)
  expect(rows[0].text()).toContain('10 câu')
  expect(rows[0].text()).toContain('Tự động')
  expect(rows[1].text()).toContain('Khó')
  expect(rows[1].text()).toContain('Tạo tay')
  expect(rows[0].get('a').attributes('href')).toBe(
    `/home/media/${MEDIA_ID}/exams/9`,
  )
  expect(rows[1].get('a').attributes('href')).toBe(
    `/home/media/${MEDIA_ID}/exams/10`,
  )
})

it('shows the empty state when there are no exams', () => {
  expect(showPage({ verified: true }).text()).toContain('Chưa có đề nào')
})

it('deletes an exam after confirm', async () => {
  vi.stubGlobal(
    'confirm',
    vi.fn(() => true),
  )
  const wrapper = showPage({ verified: true, exams: [exam(9, 'easy', 'auto')] })
  await wrapper.get('[data-testid="exam-delete"]').trigger('click')
  await flushPromises()
  expect(actions()).toHaveLength(1)
  expect(actions()[0]).toMatchObject({
    path: `/home/media/${MEDIA_ID}/exams/9`,
    method: 'DELETE',
  })
})

it('sends nothing when the delete confirm is cancelled', async () => {
  vi.stubGlobal(
    'confirm',
    vi.fn(() => false),
  )
  const wrapper = showPage({ verified: true, exams: [exam(9, 'easy', 'auto')] })
  await wrapper.get('[data-testid="exam-delete"]').trigger('click')
  await flushPromises()
  expect(actions()).toHaveLength(0)
})

// 4. Index page
it('shows the verified badge and exam count only for verified items', () => {
  const base = {
    type: 'youtube',
    source_id: 'x',
    url: null,
    frequency: 'weekly',
    difficulty: 'intermediate',
    exam_count: 0,
  }
  const wrapper = mount(Index, {
    props: {
      items: [
        {
          ...base,
          id: 1,
          title: 'Verified one',
          transcript_verified_at: '2026-01-01T00:00:00Z',
          exam_count: 3,
        },
        { ...base, id: 2, title: 'Plain one', transcript_verified_at: null },
      ],
    },
    global,
  })
  const cards = wrapper.findAll('[data-testid="media-item"]')
  expect(cards).toHaveLength(2)
  expect(cards[0].text()).toContain('Đã chuẩn hóa')
  expect(cards[0].text()).toContain('3 đề')
  expect(cards[1].text()).not.toContain('Đã chuẩn hóa')
})

// 5. Exam page
function examProps() {
  const questions = Array.from({ length: QUESTION_COUNT }, (_, index) => ({
    id: index + 1,
    type: QUESTION_TYPES[index % QUESTION_TYPES.length],
    question: `Question ${index + 1}?`,
    options: Array.from(
      { length: OPTION_COUNT },
      (_, option) => `Q${index + 1} option ${option}`,
    ),
    correct_index: 0,
    explanation: `Explanation ${index + 1}`,
  }))
  return {
    item: { id: MEDIA_ID, title: 'Video' },
    exam: { id: 9, level: 'easy', source: 'auto', questions },
  }
}

function mountExam() {
  return mount(ExamShow, { props: examProps(), global })
}

async function answerAll(
  wrapper: ReturnType<typeof mountExam>,
  correct: number,
) {
  const questions = wrapper.findAll('[data-testid="exam-question"]')
  for (const [index, question] of questions.entries()) {
    const choice = index < correct ? 0 : 1
    await question
      .findAll('[data-testid="exam-option"]')
      [choice].trigger('click')
  }
}

function submit(wrapper: ReturnType<typeof mountExam>) {
  const found = wrapper.findAll('button').find((b) => b.text() === 'Nộp bài')
  if (!found) throw new Error('submit button not found')
  return found
}

it('renders every question with its type label', () => {
  const wrapper = mountExam()
  expect(wrapper.findAll('[data-testid="exam-question"]')).toHaveLength(
    QUESTION_COUNT,
  )
  for (const label of TYPE_LABELS) expect(wrapper.text()).toContain(label)
})

it('keeps "Nộp bài" disabled until all questions are answered', async () => {
  const wrapper = mountExam()
  expect(submit(wrapper).attributes('disabled')).toBeDefined()
  await answerAll(wrapper, QUESTION_COUNT - 1)
  // answerAll answers every question; unanswer check uses a fresh page below
  expect(submit(wrapper).attributes('disabled')).toBeUndefined()
  const partial = mountExam()
  const first = partial.findAll('[data-testid="exam-question"]')[0]
  await first.findAll('[data-testid="exam-option"]')[0].trigger('click')
  expect(submit(partial).attributes('disabled')).toBeDefined()
})

it('scores the exam and marks right and wrong options', async () => {
  const wrapper = mountExam()
  await answerAll(wrapper, CORRECT_COUNT)
  await submit(wrapper).trigger('click')
  expect(wrapper.text()).toContain(`${CORRECT_COUNT}/${QUESTION_COUNT}`)
  expect(wrapper.text()).toContain('Explanation 1')
  expect(wrapper.text()).toContain('Explanation 10')
  const wrongQuestion = wrapper.findAll('[data-testid="exam-question"]')[9]
  const options = wrongQuestion.findAll('[data-testid="exam-option"]')
  expect(options[0].classes()).toContain('is-correct')
  expect(options[1].classes()).toContain('is-wrong')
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
