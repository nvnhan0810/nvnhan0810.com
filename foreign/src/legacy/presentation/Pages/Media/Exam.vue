<script setup lang="ts">
import { ArrowLeft } from 'lucide-vue-next'
import { RoutePath } from '../../../../app/router/paths'

import { appPath } from '@/path'
import { Head, Link } from '@/application/navigation'
import { computed, ref } from 'vue'
import AppLayout from '@/Layouts/AppLayout.vue'
import {
  EXAM_LEVEL_LABELS,
  EXAM_SCORE_MAX,
  QUESTION_TYPE_LABELS,
  allAnswered,
  scoreExam,
  type ListeningExam,
} from '../../../../modules/foreign/domain/listening-exam'

const props = defineProps<{
  item: { id: number; title: string }
  exam: ListeningExam
}>()

const answers = ref<Record<number, number>>({})
const submitted = ref(false)

const backHref = computed(() =>
  appPath(RoutePath.mediaDetail.replace(':id', String(props.item.id))),
)
const canSubmit = computed(
  () => !submitted.value && allAnswered(props.exam.questions, answers.value),
)
const score = computed(() => scoreExam(props.exam.questions, answers.value))

function select(question: number, option: number): void {
  if (submitted.value) return
  answers.value = { ...answers.value, [question]: option }
}

function submit(): void {
  if (canSubmit.value) submitted.value = true
}

function reset(): void {
  answers.value = {}
  submitted.value = false
  window.scrollTo?.({ top: 0 })
}

function optionState(question: number, option: number): string {
  if (!submitted.value) return ''
  if (option === props.exam.questions[question]?.answer) return 'is-correct'
  return answers.value[question] === option ? 'is-wrong' : ''
}
</script>

<template>
  <Head :title="item.title" />
  <AppLayout :title="item.title">
    <template #header>
      <header class="user-header media-show-header">
        <Link
          :href="backHref"
          class="user-header-back user-header-back--round"
          aria-label="Back"
          ><ArrowLeft :size="20" aria-hidden="true" /></Link
        >
        <div class="media-show-header-main">
          <h1>{{ item.title }}</h1>
          <p class="muted exam-level">
            {{ EXAM_LEVEL_LABELS[exam.level] }}
          </p>
        </div>
        <span class="user-header-spacer" aria-hidden="true" />
      </header>
    </template>

    <div class="exam-page">
      <p v-if="submitted" class="exam-score" role="status">
        {{ score }}/{{ EXAM_SCORE_MAX }}
      </p>

      <fieldset
        v-for="(question, qi) in exam.questions"
        :key="qi"
        class="exam-question"
      >
        <legend class="exam-question-head">
          <span class="exam-type">{{
            QUESTION_TYPE_LABELS[question.type]
          }}</span>
          <span class="exam-prompt">{{ qi + 1 }}. {{ question.prompt }}</span>
        </legend>
        <label
          v-for="(option, oi) in question.options"
          :key="oi"
          class="exam-option"
          :class="optionState(qi, oi)"
        >
          <input
            type="radio"
            :name="`question-${qi}`"
            :value="oi"
            :checked="answers[qi] === oi"
            :disabled="submitted"
            @change="select(qi, oi)"
          />
          <span>{{ option }}</span>
        </label>
        <p v-if="submitted" class="exam-explanation">
          {{ question.explanation }}
        </p>
      </fieldset>

      <div class="exam-actions">
        <button
          v-if="!submitted"
          type="button"
          class="btn"
          :disabled="!canSubmit"
          @click="submit"
        >
          Nộp bài
        </button>
        <button v-else type="button" class="btn" @click="reset">Làm lại</button>
      </div>
    </div>
  </AppLayout>
</template>

<style scoped>
.exam-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
  max-width: 720px;
  margin: 0 auto;
  padding: 16px;
}
.exam-level {
  margin: 0;
  font-size: 12px;
}
.exam-score {
  margin: 0;
  font-size: 28px;
  font-weight: 800;
  text-align: center;
  color: var(--primary);
}
.exam-question {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  margin: 0;
  padding: 14px;
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: 12px;
}
.exam-question-head {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 0;
  margin-bottom: 8px;
}
.exam-type {
  align-self: flex-start;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--primary-soft);
  color: var(--primary);
  font-size: 11px;
  font-weight: 700;
}
.exam-prompt {
  font-weight: 600;
  line-height: 1.4;
}
.exam-option {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  min-height: 44px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  cursor: pointer;
}
.exam-option.is-correct {
  background: var(--success-bg);
  border-color: var(--success);
  color: var(--success-text);
}
.exam-option.is-wrong {
  background: var(--danger-bg);
  border-color: var(--danger);
  color: var(--danger-text);
}
.exam-explanation {
  margin: 4px 0 0;
  font-size: 13px;
  color: var(--muted);
}
.exam-actions .btn {
  width: 100%;
}
</style>
