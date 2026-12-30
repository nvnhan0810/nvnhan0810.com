import { computed, onScopeDispose, ref, shallowRef, watch } from 'vue'
import type {
  AnswerResult,
  StepAttempt,
  StepDetail,
  StepResult,
} from '../../domain/topic-learning'
import { isTopic, type Topic } from '../../domain/topics'
import { topicLearningApi } from '../../infrastructure/topic-learning-api'
import { ApiError } from '../../infrastructure/transport'

export enum StepPhase {
  cards = 'cards',
  quiz = 'quiz',
  result = 'result',
}

export enum StepProblem {
  loadFailed = 'load_failed',
  stepLocked = 'step_locked',
  stepNotFound = 'step_not_found',
  notEnoughWords = 'not_enough_words',
  quizChanged = 'quiz_changed',
}

const PROBLEMS_BY_CODE: Readonly<Record<string, StepProblem>> = {
  topic_not_found: StepProblem.stepNotFound,
  step_not_found: StepProblem.stepNotFound,
  step_locked: StepProblem.stepLocked,
  not_enough_words: StepProblem.notEnoughWords,
  already_answered: StepProblem.quizChanged,
  attempt_completed: StepProblem.quizChanged,
  attempt_not_found: StepProblem.quizChanged,
}

function problemOf(error: unknown): StepProblem | null {
  return error instanceof ApiError
    ? (PROBLEMS_BY_CODE[error.code] ?? null)
    : null
}

/** State of one step: flashcards, then quiz, then result. */
export function useTopicStep(
  topicParam: () => unknown,
  stepParam: () => unknown,
) {
  const step = shallowRef<StepDetail | null>(null)
  const problem = ref<StepProblem | null>(null)
  const phase = ref(StepPhase.cards)
  const passedBefore = ref(false)

  const cardIndex = ref(0)
  const cardFlipped = ref(false)
  const seenCards = ref<ReadonlySet<number>>(new Set())

  const attempt = shallowRef<StepAttempt | null>(null)
  const questionIndex = ref(0)
  const chosen = ref<number | null>(null)
  const feedback = shallowRef<AnswerResult | null>(null)
  const result = shallowRef<StepResult | null>(null)
  const starting = ref(false)
  const sending = ref(false)
  const startFailed = ref(false)
  const sendFailed = ref(false)

  // Bumped on every reload, so responses for a previous step are dropped.
  let generation = 0

  const topic = computed<Topic | null>(() => {
    const value = topicParam()
    return isTopic(value) ? value : null
  })
  const card = computed(() => step.value?.items[cardIndex.value] ?? null)
  const canStart = computed(
    () =>
      !!step.value &&
      (passedBefore.value || seenCards.value.size === step.value.items.length),
  )
  const question = computed(
    () => attempt.value?.questions[questionIndex.value] ?? null,
  )
  const answeredItem = computed(
    () =>
      step.value?.items.find(
        (item) => item.reveal.word === feedback.value?.reveal.word,
      ) ?? null,
  )
  const quizInProgress = computed(
    () =>
      phase.value === StepPhase.quiz &&
      !problem.value &&
      !feedback.value?.result,
  )

  function reset(): void {
    step.value = null
    problem.value = null
    phase.value = StepPhase.cards
    passedBefore.value = false
    cardIndex.value = 0
    cardFlipped.value = false
    seenCards.value = new Set()
    attempt.value = null
    questionIndex.value = 0
    chosen.value = null
    feedback.value = null
    result.value = null
    starting.value = false
    sending.value = false
    startFailed.value = false
    sendFailed.value = false
  }

  async function load(): Promise<void> {
    const current = ++generation
    reset()
    const selected = topic.value
    const stepId = Number(stepParam())
    if (!selected || !Number.isInteger(stepId) || stepId <= 0) {
      problem.value = StepProblem.stepNotFound
      return
    }
    try {
      const [detail, roadmap] = await Promise.all([
        topicLearningApi.getStep(selected, stepId),
        // Only unlocks the quick review, so the step still works without it.
        topicLearningApi.getTopic(selected).catch(() => null),
      ])
      if (current !== generation) return
      passedBefore.value = !!roadmap?.steps.some(
        (item) => item.id === stepId && item.status === 'passed',
      )
      step.value = detail
    } catch (error) {
      if (current !== generation) return
      problem.value = problemOf(error) ?? StepProblem.loadFailed
    }
  }

  function flipCard(): void {
    cardFlipped.value = !cardFlipped.value
    if (cardFlipped.value)
      seenCards.value = new Set([...seenCards.value, cardIndex.value])
  }

  function showCard(index: number): void {
    if (index < 0 || index >= (step.value?.items.length ?? 0)) return
    cardIndex.value = index
    cardFlipped.value = false
  }

  async function startQuiz(): Promise<void> {
    const selected = topic.value
    const detail = step.value
    if (!selected || !detail || !canStart.value || starting.value) return
    const current = generation
    starting.value = true
    startFailed.value = false
    try {
      const started = await topicLearningApi.startAttempt(selected, detail.id)
      if (current !== generation) return
      attempt.value = started
      questionIndex.value = 0
      chosen.value = null
      feedback.value = null
      result.value = null
      sendFailed.value = false
      problem.value = null
      phase.value = StepPhase.quiz
    } catch (error) {
      if (current !== generation) return
      const known = problemOf(error)
      if (known) problem.value = known
      else startFailed.value = true
    } finally {
      if (current === generation) starting.value = false
    }
  }

  async function answer(option: number): Promise<void> {
    const active = attempt.value
    const asked = question.value
    if (!active || !asked || sending.value || feedback.value) return
    const current = generation
    sending.value = true
    sendFailed.value = false
    chosen.value = option
    try {
      const response = await topicLearningApi.answerQuestion(
        active.attempt_id,
        asked.index,
        option,
      )
      if (current !== generation) return
      feedback.value = response
      if (response.result?.passed) passedBefore.value = true
    } catch (error) {
      if (current !== generation) return
      const known = problemOf(error)
      if (known) problem.value = known
      else sendFailed.value = true
    } finally {
      if (current === generation) sending.value = false
    }
  }

  function continueQuiz(): void {
    const answered = feedback.value
    if (!answered) return
    feedback.value = null
    chosen.value = null
    if (answered.result) {
      result.value = answered.result
      phase.value = StepPhase.result
    } else questionIndex.value++
  }

  function reviewCards(): void {
    phase.value = StepPhase.cards
    startFailed.value = false
    showCard(0)
  }

  watch([topicParam, stepParam], load, { immediate: true })
  onScopeDispose(() => {
    generation++
  })

  return {
    topic,
    step,
    problem,
    phase,
    card,
    cardIndex,
    cardFlipped,
    canStart,
    attempt,
    question,
    questionIndex,
    chosen,
    feedback,
    answeredItem,
    result,
    starting,
    sending,
    startFailed,
    sendFailed,
    quizInProgress,
    load,
    flipCard,
    showCard,
    startQuiz,
    answer,
    continueQuiz,
    reviewCards,
  }
}
