import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { createMemoryHistory, createRouter, RouterView } from 'vue-router'
import type {
  AnswerResult,
  StepAttempt,
  StepDetail,
  StepResult,
  StepStatus,
  TopicRoadmap,
} from '../domain/topic-learning'
import TopicStepPage from '../presentation/pages/TopicStepPage.vue'

vi.mock('../../../app/services', () => ({
  session: {
    settings: { baseUrl: 'https://api.example.test' },
    accessToken: async () => 'test-token',
  },
}))
vi.mock('../../../legacy/application/navigation', () => ({
  Head: defineComponent({ render: () => null }),
}))
vi.mock('../../../legacy/presentation/Layouts/AppLayout.vue', () => ({
  default: defineComponent({ template: '<main><slot /></main>' }),
}))
vi.mock('../../../legacy/infrastructure/pronunciation', () => ({
  playPronunciation: vi.fn(async () => undefined),
}))

/** The API identifies options by index, both in the request and the response. */
type AnswerResponse = Omit<AnswerResult, 'correct_option'> & {
  correct_option: number
}

interface RecordedRequest {
  method: string
  path: string
  body: unknown
}

type Responder = () => Response | Promise<Response>

const TOPIC_PATH = '/topics/travel'
const FIRST_STEP_PATH = `${TOPIC_PATH}/steps/1`
const API_TOPIC = `/foreign${TOPIC_PATH}`
const API_FIRST_STEP = `/foreign${FIRST_STEP_PATH}`
const API_SECOND_STEP = `${API_TOPIC}/steps/2`
const API_ATTEMPTS = `${API_FIRST_STEP}/attempts`
const API_FIRST_ANSWERS = '/foreign/topic-attempts/101/answers'
const API_SECOND_ANSWERS = '/foreign/topic-attempts/102/answers'

const HARBOR_VI = 'bến cảng'
const SET_SAIL_EN = 'to begin a journey by water'
const LUGGAGE_VI = 'hành lý'
const STALE_QUIZ_MESSAGE = 'This quiz changed. Start again.'

const harbor = {
  word: 'harbor',
  phonetic: '/ˈhɑːbər/',
  meanings: [
    {
      part_of_speech: 'noun',
      definition: 'a sheltered place for ships',
      definition_vi: HARBOR_VI,
      example: 'The ship entered the harbor.',
      example_translations: {
        'The ship entered the harbor.': 'Con tàu vào cảng.',
      },
    },
    {
      part_of_speech: 'verb',
      definition: 'to give shelter to someone',
      definition_vi: 'che giấu',
      example: 'They harbor fugitives.',
    },
  ],
}
const setSail = {
  word: 'set sail',
  meanings: [{ part_of_speech: 'phrase', definition: SET_SAIL_EN }],
}
const luggage = {
  word: 'luggage',
  meanings: [{ definition: 'bags for a trip', definition_vi: LUGGAGE_VI }],
}

const firstStep: StepDetail = {
  id: 1,
  topic: 'travel',
  number: 1,
  level: 'easy',
  items: [
    { kind: 'word', id: 11, reveal: harbor },
    { kind: 'phrase', id: 12, reveal: setSail },
  ],
}
const secondStep: StepDetail = {
  id: 2,
  topic: 'travel',
  number: 2,
  level: 'medium',
  items: [{ kind: 'word', id: 13, reveal: luggage }],
}

function roadmap(firstStatus: StepStatus): TopicRoadmap {
  const step = {
    level: 'easy' as const,
    item_count: 2,
    best_score: null,
    strength: 0,
    needs_review: false,
    attempts: 0,
  }
  return {
    topic: 'travel',
    progress: 0,
    steps: [
      { ...step, id: 1, number: 1, status: firstStatus },
      {
        ...step,
        id: 2,
        number: 2,
        status: firstStatus === 'passed' ? 'available' : 'locked',
      },
    ],
  }
}

const harborQuestion = {
  index: 0,
  type: 'meaning' as const,
  prompt: 'harbor',
  options: [HARBOR_VI, 'sân bay', 'nhà ga', 'con đường'],
}
const setSailQuestion = {
  index: 1,
  type: 'word' as const,
  prompt: SET_SAIL_EN,
  options: ['drop anchor', 'set sail', 'check in', 'take off'],
}

function attempt(id: number): StepAttempt {
  return {
    attempt_id: id,
    total: 2,
    questions: [harborQuestion, setSailQuestion],
  }
}

function harborAnswer(correct: boolean): AnswerResponse {
  return {
    correct,
    correct_option: 0,
    reveal: harbor,
    answered: 1,
    total: 2,
    result: null,
  }
}

function setSailAnswer(
  correct: boolean,
  result: Partial<StepResult> = {},
): AnswerResponse {
  return {
    correct,
    correct_option: 1,
    reveal: setSail,
    answered: 2,
    total: 2,
    result: {
      score: 83,
      passed: true,
      points: 47,
      attempt_number: 1,
      best_score: 83,
      next_step_id: 2,
      streak: { current: 13, longest: 29, active_today: true },
      ...result,
    },
  }
}

const requests: RecordedRequest[] = []
const responders = new Map<string, Responder[]>()

/** Queues responses for a request; the last one keeps being reused. */
function respond(key: string, ...queue: Responder[]): void {
  responders.set(key, queue)
}

const json =
  (body: unknown, status = 200): Responder =>
  () =>
    Response.json(body, { status })

const apiError = (status: number, code: string): Responder =>
  json({ error: code }, status)

const networkFailure: Responder = () => {
  throw new TypeError('Failed to fetch')
}

function sent(method: string, path: string): RecordedRequest[] {
  return requests.filter(
    (request) => request.method === method && request.path === path,
  )
}

beforeEach(() => {
  requests.length = 0
  responders.clear()
  respond(`GET ${API_TOPIC}`, json(roadmap('available')))
  respond(`GET ${API_FIRST_STEP}`, json(firstStep))
  respond(`GET ${API_SECOND_STEP}`, json(secondStep))
  respond(`POST ${API_ATTEMPTS}`, json(attempt(101)), json(attempt(102)))
  respond(
    `POST ${API_FIRST_ANSWERS}`,
    json(harborAnswer(true)),
    json(setSailAnswer(true)),
  )
  vi.stubGlobal('fetch', async (...args: Parameters<typeof fetch>) => {
    const request = new Request(...args)
    const path = new URL(request.url).pathname
    const text = await request.text()
    requests.push({
      method: request.method,
      path,
      body: text ? (JSON.parse(text) as unknown) : null,
    })
    const key = `${request.method} ${path}`
    const queue = responders.get(key)
    const next = queue && queue.length > 1 ? queue.shift() : queue?.[0]
    if (!next) throw new Error(`Unexpected request: ${key}`)
    return next()
  })
  vi.stubGlobal(
    'Audio',
    class {
      play = async (): Promise<void> => undefined
      pause(): void {}
    },
  )
})

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.unstubAllGlobals()
  document.body.innerHTML = ''
})

/** Text a user can perceive, including content teleported to the body. */
function visibleText(node: Node = document.body): string {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? ''
  if (node instanceof HTMLElement) {
    const hidden =
      node.hidden ||
      node.getAttribute('aria-hidden') === 'true' ||
      node.style.display === 'none' ||
      node.style.visibility === 'hidden'
    if (hidden) return ''
  } else if (!(node instanceof Element)) {
    return ''
  }
  return Array.from(node.childNodes, (child) => visibleText(child))
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim()
}

function isVisible(element: Element): boolean {
  for (let node: Element | null = element; node; node = node.parentElement) {
    if (!(node instanceof HTMLElement)) continue
    if (node.hidden || node.getAttribute('aria-hidden') === 'true') return false
    if (node.style.display === 'none') return false
  }
  return true
}

function findButton(name: RegExp): HTMLElement | undefined {
  return Array.from(
    document.body.querySelectorAll<HTMLElement>(
      'button, a[href], [role="button"]',
    ),
  ).find(
    (element) =>
      isVisible(element) &&
      name.test(element.getAttribute('aria-label') ?? visibleText(element)),
  )
}

function getButton(name: RegExp): HTMLElement {
  const button = findButton(name)
  if (!button) throw new Error(`Button ${name} not found in: ${visibleText()}`)
  return button
}

function isDisabled(element: HTMLElement): boolean {
  return (
    element.hasAttribute('disabled') ||
    element.getAttribute('aria-disabled') === 'true'
  )
}

async function click(name: RegExp): Promise<void> {
  getButton(name).click()
  await flushPromises()
}

const NEXT = /^\W*Next\W*$/i
const PREVIOUS = /^\W*Previous\W*$/i
const START_QUIZ = /Start quiz/i
const CONTINUE = /Continue/i
const NEXT_STEP = /Next step/i
const REVIEW_CARDS = /Review cards/i
const TRY_AGAIN = /Try again/i

function option(text: string): RegExp {
  return new RegExp(`(^|\\s)${text}(\\s|$)`)
}

function flashcard(word: string): HTMLElement {
  const card = Array.from(
    document.body.querySelectorAll<HTMLElement>(
      'button, [role="button"], [tabindex]',
    ),
  ).find((element) => isVisible(element) && visibleText(element).includes(word))
  if (!card) throw new Error(`No flippable card for "${word}"`)
  return card
}

async function flip(word: string): Promise<void> {
  flashcard(word).click()
  await flushPromises()
}

/**
 * jsdom does not turn a key press into a click on native buttons, so this
 * reproduces the browser default unless the component prevented it.
 */
async function pressKey(element: HTMLElement, key: 'Enter' | ' ') {
  const init = { key, bubbles: true, cancelable: true }
  const down = element.dispatchEvent(new KeyboardEvent('keydown', init))
  const up = element.dispatchEvent(new KeyboardEvent('keyup', init))
  if (element instanceof HTMLButtonElement && down && up) element.click()
  await flushPromises()
}

function popup(): HTMLElement {
  const dialog = Array.from(
    document.body.querySelectorAll<HTMLElement>(
      '[role="dialog"], [role="alertdialog"], dialog',
    ),
  )
    .reverse()
    .find((element) => isVisible(element))
  if (!dialog) throw new Error(`No popup in: ${visibleText()}`)
  return dialog
}

function popupTitle(): string {
  const heading = popup().querySelector('h1, h2, h3, h4, h5, h6')
  if (!heading) throw new Error('Popup has no title')
  return visibleText(heading)
}

async function openStep() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/topics/:topic', component: { template: '<p>Roadmap</p>' } },
      {
        path: '/topics/:topic/steps/:stepId',
        component: TopicStepPage,
        props: true,
      },
    ],
  })
  await router.push(FIRST_STEP_PATH)
  mount(RouterView, {
    attachTo: document.body,
    global: { plugins: [router] },
  })
  await flushPromises()
  return router
}

async function reviewAllCards(): Promise<void> {
  await flip('harbor')
  await click(NEXT)
  await flip('set sail')
}

async function startQuiz() {
  const router = await openStep()
  await reviewAllCards()
  await click(START_QUIZ)
  return router
}

async function finishQuiz() {
  const router = await startQuiz()
  await click(option(HARBOR_VI))
  await click(CONTINUE)
  await click(option('set sail'))
  // The result may follow the last answer directly or after its popup.
  if (findButton(CONTINUE)) await click(CONTINUE)
  return router
}

describe('flash cards', () => {
  it('uses only the quiz sense and its example for a word with multiple meanings', async () => {
    await openStep()
    await flip('harbor')

    expect(visibleText()).toContain(HARBOR_VI)
    expect(visibleText()).toContain('The ship entered the harbor.')
    expect(visibleText()).toContain('Con tàu vào cảng.')
    expect(visibleText()).not.toContain('che giấu')
    expect(visibleText()).not.toContain('They harbor fugitives.')

    await click(NEXT)
    await flip('set sail')
    await click(START_QUIZ)
    await click(option(HARBOR_VI))

    expect(visibleText(popup())).toContain(HARBOR_VI)
    expect(visibleText(popup())).not.toContain('che giấu')
  })
  it('shows only the front until the card is clicked', async () => {
    await openStep()

    expect(visibleText()).toContain('harbor')
    expect(visibleText()).not.toContain(HARBOR_VI)

    await flip('harbor')

    expect(visibleText()).toContain(HARBOR_VI)
  })

  it.each(['Enter', ' '] as const)(
    'flips with the "%s" key on a focusable card',
    async (key) => {
      await openStep()
      const card = flashcard('harbor')
      card.focus()
      expect(document.activeElement).toBe(card)

      await pressKey(card, key)

      expect(visibleText()).toContain(HARBOR_VI)
    },
  )

  it('falls back to the English meaning without a Vietnamese one', async () => {
    await openStep()
    await click(NEXT)
    expect(visibleText()).not.toContain(SET_SAIL_EN)

    await flip('set sail')

    expect(visibleText()).toContain(SET_SAIL_EN)
  })

  it('moves between cards and updates the position', async () => {
    await openStep()
    expect(visibleText()).toMatch(/1\s*\/\s*2/)

    await click(NEXT)
    expect(visibleText()).toMatch(/2\s*\/\s*2/)
    expect(visibleText()).toContain('set sail')
    expect(visibleText()).not.toContain('harbor')

    await click(PREVIOUS)
    expect(visibleText()).toMatch(/1\s*\/\s*2/)
    expect(visibleText()).toContain('harbor')
    expect(visibleText()).not.toContain('set sail')
  })

  it('locks the quiz until every card has been flipped', async () => {
    await openStep()
    expect(isDisabled(getButton(START_QUIZ))).toBe(true)

    await flip('harbor')
    expect(isDisabled(getButton(START_QUIZ))).toBe(true)

    await click(NEXT)
    expect(isDisabled(getButton(START_QUIZ))).toBe(true)

    await flip('set sail')
    expect(isDisabled(getButton(START_QUIZ))).toBe(false)
  })

  it('unlocks the quiz immediately for a passed step', async () => {
    respond(`GET ${API_TOPIC}`, json(roadmap('passed')))
    await openStep()

    expect(isDisabled(getButton(START_QUIZ))).toBe(false)
  })
})

describe('quiz', () => {
  it('shows the prompt with four options and sends the chosen one', async () => {
    await startQuiz()

    expect(sent('POST', API_ATTEMPTS)).toHaveLength(1)
    expect(visibleText()).toContain('harbor')
    for (const text of harborQuestion.options) {
      expect(findButton(option(text))).toBeDefined()
    }

    await click(option('sân bay'))

    expect(sent('POST', API_FIRST_ANSWERS).map(({ body }) => body)).toEqual([
      { question: 0, option: 1 },
    ])
  })

  it('sends one request when an option is clicked twice quickly', async () => {
    let release: (response: Response) => void = () => undefined
    respond(
      `POST ${API_FIRST_ANSWERS}`,
      () =>
        new Promise<Response>((resolve) => {
          release = resolve
        }),
    )
    await startQuiz()
    const choice = getButton(option(HARBOR_VI))

    choice.click()
    choice.click()
    await flushPromises()

    expect(sent('POST', API_FIRST_ANSWERS)).toHaveLength(1)
    release(Response.json(harborAnswer(true)))
    await flushPromises()
    expect(sent('POST', API_FIRST_ANSWERS)).toHaveLength(1)
  })

  it('uses different popup titles for right and wrong answers', async () => {
    respond(
      `POST ${API_FIRST_ANSWERS}`,
      json(harborAnswer(true)),
      json(setSailAnswer(false, { passed: false, score: 50 })),
    )
    await startQuiz()
    await click(option(HARBOR_VI))
    const rightTitle = popupTitle()
    expect(visibleText(popup())).not.toContain('Marked as Forgot')

    await click(CONTINUE)
    await click(option('check in'))

    expect(popupTitle()).not.toBe(rightTitle)
  })

  it('shows the answer and marks a missed word as forgotten', async () => {
    respond(`POST ${API_FIRST_ANSWERS}`, json(harborAnswer(false)))
    await startQuiz()

    await click(option('sân bay'))

    expect(visibleText(popup())).toContain(HARBOR_VI)
    expect(visibleText(popup())).toContain('Marked as Forgot')
  })

  it('does not mark a missed phrase as forgotten', async () => {
    respond(
      `POST ${API_FIRST_ANSWERS}`,
      json(harborAnswer(true)),
      json(setSailAnswer(false, { passed: false, score: 50 })),
    )
    await startQuiz()
    await click(option(HARBOR_VI))
    await click(CONTINUE)

    await click(option('check in'))

    expect(visibleText(popup())).toContain('set sail')
    expect(visibleText(popup())).not.toContain('Marked as Forgot')
  })

  it('continues to the next question', async () => {
    await startQuiz()
    await click(option(HARBOR_VI))

    await click(CONTINUE)

    expect(visibleText()).toContain(SET_SAIL_EN)
    for (const text of setSailQuestion.options) {
      expect(findButton(option(text))).toBeDefined()
    }
  })

  it('keeps the question after a network error so it can be resent', async () => {
    respond(
      `POST ${API_FIRST_ANSWERS}`,
      networkFailure,
      json(harborAnswer(true)),
    )
    await startQuiz()

    await click(option(HARBOR_VI))

    expect(visibleText()).toContain('harbor')
    expect(visibleText()).not.toContain(SET_SAIL_EN)
    expect(isDisabled(getButton(option(HARBOR_VI)))).toBe(false)

    await click(option(HARBOR_VI))

    expect(sent('POST', API_FIRST_ANSWERS).map(({ body }) => body)).toEqual([
      { question: 0, option: 0 },
      { question: 0, option: 0 },
    ])
    expect(findButton(CONTINUE)).toBeDefined()
  })
})

describe('result', () => {
  it('shows score, points, streak and the next step when passed', async () => {
    await finishQuiz()

    expect(visibleText()).toContain('Step passed')
    expect(visibleText()).toMatch(/83/)
    expect(visibleText()).toMatch(/47/)
    expect(visibleText()).toMatch(/13/)
    expect(findButton(NEXT_STEP)).toBeDefined()
  })

  it('offers no next step after the last one', async () => {
    respond(
      `POST ${API_FIRST_ANSWERS}`,
      json(harborAnswer(true)),
      json(setSailAnswer(true, { next_step_id: null })),
    )
    await finishQuiz()

    expect(visibleText()).toContain('Step passed')
    expect(findButton(NEXT_STEP)).toBeUndefined()
  })

  it('loads fresh flash cards for the next step', async () => {
    const router = await finishQuiz()

    await click(NEXT_STEP)

    expect(router.currentRoute.value.path).toBe(`${TOPIC_PATH}/steps/2`)
    expect(sent('GET', API_SECOND_STEP)).toHaveLength(1)
    expect(visibleText()).toContain('luggage')
    expect(visibleText()).toMatch(/1\s*\/\s*1/)
    expect(visibleText()).not.toContain(LUGGAGE_VI)
    expect(visibleText()).not.toContain('Step passed')
    expect(visibleText()).not.toContain('harbor')
    expect(isDisabled(getButton(START_QUIZ))).toBe(true)
  })

  describe('when not passed', () => {
    beforeEach(() => {
      respond(
        `POST ${API_FIRST_ANSWERS}`,
        json(harborAnswer(true)),
        json(setSailAnswer(false, { passed: false, score: 50 })),
      )
    })

    async function failQuiz(): Promise<void> {
      await startQuiz()
      await click(option(HARBOR_VI))
      await click(CONTINUE)
      await click(option('check in'))
      if (findButton(CONTINUE)) await click(CONTINUE)
    }

    it('states the pass mark and offers both ways forward', async () => {
      await failQuiz()

      expect(visibleText()).toContain('Not passed yet')
      expect(visibleText()).toContain('80%')
      expect(findButton(REVIEW_CARDS)).toBeDefined()
      expect(findButton(TRY_AGAIN)).toBeDefined()
      expect(findButton(NEXT_STEP)).toBeUndefined()
    })

    it('returns to the flash cards to review them', async () => {
      await failQuiz()

      await click(REVIEW_CARDS)

      expect(visibleText()).not.toContain('Not passed yet')
      expect(findButton(START_QUIZ)).toBeDefined()
    })

    it('creates a new attempt on try again', async () => {
      respond(`POST ${API_SECOND_ANSWERS}`, json(harborAnswer(true)))
      await failQuiz()

      await click(TRY_AGAIN)

      expect(sent('POST', API_ATTEMPTS)).toHaveLength(2)
      expect(visibleText()).not.toContain('Not passed yet')
      await click(option(HARBOR_VI))
      expect(sent('POST', API_SECOND_ANSWERS)).toHaveLength(1)
    })
  })
})

describe('errors', () => {
  it.each([
    [403, 'step_locked', 'This step is locked'],
    [404, 'step_not_found', 'Step not found'],
  ])('explains %i %s', async (status, code, message) => {
    respond(`GET ${API_FIRST_STEP}`, apiError(status, code))

    await openStep()

    expect(visibleText()).toContain(message)
  })

  it('explains that a quiz needs at least four words', async () => {
    respond(`POST ${API_ATTEMPTS}`, apiError(409, 'not_enough_words'))

    await startQuiz()

    expect(visibleText()).toContain('Add at least 4 words to start a quiz')
  })

  it.each([
    [409, 'already_answered'],
    [409, 'attempt_completed'],
    [404, 'attempt_not_found'],
  ])('can start again after %i %s', async (status, code) => {
    respond(`POST ${API_FIRST_ANSWERS}`, apiError(status, code))
    respond(`POST ${API_SECOND_ANSWERS}`, json(harborAnswer(true)))
    await startQuiz()

    await click(option(HARBOR_VI))

    expect(visibleText()).toContain(STALE_QUIZ_MESSAGE)

    await click(/Start again|Try again|Start quiz|Restart/i)
    // Restarting may go through the flash cards first.
    if (sent('POST', API_ATTEMPTS).length === 1) {
      if (isDisabled(getButton(START_QUIZ))) await reviewAllCards()
      await click(START_QUIZ)
    }

    expect(sent('POST', API_ATTEMPTS)).toHaveLength(2)
    expect(visibleText()).not.toContain(STALE_QUIZ_MESSAGE)
    await click(option(HARBOR_VI))
    expect(sent('POST', API_SECOND_ANSWERS)).toHaveLength(1)
  })
})

describe('leaving the page', () => {
  const LEAVE = /^\W*Leave\W*$/i
  const STAY = /^\W*Stay\W*$/i

  // Either window.confirm or the in-app exit dialog may ask the question.
  it('asks before leaving a quiz and stays when declined', async () => {
    const confirm = vi.fn(() => false)
    vi.stubGlobal('confirm', confirm)
    const router = await startQuiz()

    void router.push(TOPIC_PATH)
    await flushPromises()

    expect(confirm.mock.calls.length > 0 || Boolean(findButton(STAY))).toBe(
      true,
    )
    if (findButton(STAY)) await click(STAY)
    expect(router.currentRoute.value.path).toBe(FIRST_STEP_PATH)
    expect(visibleText()).toContain('harbor')
  })

  it('leaves a quiz once confirmed', async () => {
    vi.stubGlobal(
      'confirm',
      vi.fn(() => true),
    )
    const router = await startQuiz()

    void router.push(TOPIC_PATH)
    await flushPromises()
    if (findButton(LEAVE)) await click(LEAVE)

    expect(router.currentRoute.value.path).toBe(TOPIC_PATH)
  })

  it.each([
    ['flash cards', openStep],
    ['the result', finishQuiz],
  ])('does not ask when leaving %s', async (_view, open) => {
    const confirm = vi.fn(() => false)
    vi.stubGlobal('confirm', confirm)
    const router = await open()

    await router.push(TOPIC_PATH)
    await flushPromises()

    expect(confirm).not.toHaveBeenCalled()
    expect(findButton(STAY)).toBeUndefined()
    expect(router.currentRoute.value.path).toBe(TOPIC_PATH)
  })
})
