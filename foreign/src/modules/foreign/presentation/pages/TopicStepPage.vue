<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import {
  onBeforeRouteLeave,
  onBeforeRouteUpdate,
  RouterLink,
  useRoute,
  type RouteLocationNormalized,
} from 'vue-router'
import { RoutePath } from '../../../../app/router/paths'
import { Head } from '../../../../legacy/application/navigation'
import PuzzleExitModal from '../../../../legacy/presentation/Components/PuzzleExitModal.vue'
import AppLayout from '../../../../legacy/presentation/Layouts/AppLayout.vue'
import { TOPIC_LABELS } from '../../domain/topics'
import TopicAnswerDialog from '../components/TopicAnswerDialog.vue'
import TopicFlashcard from '../components/TopicFlashcard.vue'
import TopicQuestion from '../components/TopicQuestion.vue'
import TopicStepResult from '../components/TopicStepResult.vue'
import {
  StepPhase,
  StepProblem,
  useTopicStep,
} from '../composables/use-topic-step'

const PROBLEM_TITLES: Record<StepProblem, string> = {
  [StepProblem.loadFailed]: 'Could not load this step',
  [StepProblem.stepLocked]: 'This step is locked',
  [StepProblem.stepNotFound]: 'Step not found',
  [StepProblem.notEnoughWords]: 'Add at least 4 words to start a quiz',
  [StepProblem.quizChanged]: 'This quiz changed. Start again.',
}

const route = useRoute()
const {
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
} = useTopicStep(
  () => route.params.topic,
  () => route.params.stepId,
)

const topicHref = computed(() =>
  topic.value ? `${RoutePath.topics}/${topic.value}` : RoutePath.topics,
)
const title = computed(() =>
  step.value
    ? `${TOPIC_LABELS[step.value.topic]} · Step ${step.value.number}`
    : 'Topic step',
)
const correctAnswer = computed(() =>
  feedback.value
    ? (question.value?.options[feedback.value.correct_option] ?? '')
    : '',
)

const leaving = ref(false)
let settleLeave: ((allowed: boolean) => void) | null = null

function finishLeave(allowed: boolean): void {
  leaving.value = false
  settleLeave?.(allowed)
  settleLeave = null
}

function confirmLeave(to: RouteLocationNormalized): boolean | Promise<boolean> {
  // A signed-out session must always reach the login page.
  if (!quizInProgress.value || to.path === RoutePath.login) return true
  finishLeave(false)
  leaving.value = true
  void nextTick(() =>
    document
      .querySelector<HTMLButtonElement>(
        '.puzzle-modal:not([hidden]) .puzzle-modal-stay',
      )
      ?.focus(),
  )
  return new Promise((resolve) => {
    settleLeave = resolve
  })
}

function warnBeforeUnload(event: BeforeUnloadEvent): void {
  if (quizInProgress.value) event.preventDefault()
}

onBeforeRouteLeave(confirmLeave)
onBeforeRouteUpdate(confirmLeave)
onMounted(() => window.addEventListener('beforeunload', warnBeforeUnload))
onBeforeUnmount(() => {
  window.removeEventListener('beforeunload', warnBeforeUnload)
  finishLeave(false)
})
</script>

<template>
  <Head :title="title" />
  <AppLayout :title="title" :back-href="topicHref" disable-pull-to-refresh>
    <div class="topic-learning">
      <section v-if="problem" class="card topic-panel">
        <h2 role="alert">{{ PROBLEM_TITLES[problem] }}</h2>
        <button
          v-if="problem === StepProblem.loadFailed"
          type="button"
          class="btn"
          @click="load"
        >
          Try again
        </button>
        <button
          v-else-if="problem === StepProblem.quizChanged"
          type="button"
          class="btn"
          :disabled="starting"
          @click="startQuiz"
        >
          Start again
        </button>
        <p v-if="startFailed" role="alert">
          Could not start the quiz. Try again.
        </p>
        <RouterLink
          v-if="problem === StepProblem.notEnoughWords"
          class="btn"
          :to="RoutePath.lookup"
          >Lookup</RouterLink
        >
        <RouterLink class="btn btn-secondary" :to="topicHref"
          >Back to topic</RouterLink
        >
      </section>

      <p v-else-if="!step" role="status">Loading step…</p>

      <template v-else-if="phase === StepPhase.cards">
        <template v-if="card">
          <TopicFlashcard
            :key="cardIndex"
            :item="card"
            :flipped="cardFlipped"
            @flip="flipCard"
          />
          <nav class="card-nav" aria-label="Flashcards">
            <button
              type="button"
              class="btn btn-secondary"
              :disabled="cardIndex === 0"
              @click="showCard(cardIndex - 1)"
            >
              Previous
            </button>
            <span aria-live="polite"
              >{{ cardIndex + 1 }} / {{ step.items.length }}</span
            >
            <button
              type="button"
              class="btn btn-secondary"
              :disabled="cardIndex === step.items.length - 1"
              @click="showCard(cardIndex + 1)"
            >
              Next
            </button>
          </nav>
        </template>
        <p v-if="startFailed" role="alert">
          Could not start the quiz. Try again.
        </p>
        <button
          type="button"
          class="btn btn-block"
          :disabled="!canStart || starting"
          @click="startQuiz"
        >
          Start quiz
        </button>
        <p v-if="!canStart" class="muted">Flip every card to start the quiz.</p>
      </template>

      <template v-else-if="phase === StepPhase.quiz && question && attempt">
        <TopicQuestion
          :key="`${attempt.attempt_id}-${question.index}`"
          :question="question"
          :number="questionIndex + 1"
          :total="attempt.total"
          :chosen="chosen"
          :locked="sending || !!feedback"
          @choose="answer"
        />
        <p v-if="sendFailed" role="alert">
          Could not send your answer. Choose again to retry.
        </p>
        <TopicAnswerDialog
          v-if="feedback && !leaving"
          :correct="feedback.correct"
          :answer="correctAnswer"
          :reveal="feedback.reveal"
          :forgot="!feedback.correct && answeredItem?.kind === 'word'"
          @continue="continueQuiz"
        />
      </template>

      <TopicStepResult
        v-else-if="phase === StepPhase.result && result"
        :result="result"
        :topic-href="topicHref"
        :starting="starting"
        :start-failed="startFailed"
        @review="reviewCards"
        @retry="startQuiz"
      />
    </div>
  </AppLayout>
  <PuzzleExitModal
    :open="leaving"
    title="Leave quiz?"
    text="This quiz will not be finished."
    @close="finishLeave(false)"
    @confirm="finishLeave(true)"
  />
</template>

<style scoped src="./topic-learning.css"></style>
<style scoped>
.card-nav {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 0.75rem;
}
</style>
