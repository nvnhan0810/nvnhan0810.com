<script setup lang="ts">
import { onMounted, ref } from 'vue'
import type { StepQuestion } from '../../domain/topic-learning'

defineProps<{
  question: StepQuestion
  number: number
  total: number
  chosen: number | null
  locked: boolean
}>()
const emit = defineEmits<{ choose: [option: number] }>()

const QUESTION_LABELS: Record<StepQuestion['type'], string> = {
  meaning: 'Choose the meaning',
  word: 'Choose the word',
}

const heading = ref<HTMLHeadingElement | null>(null)
// The page keys this component by question, so each one receives focus.
onMounted(() => heading.value?.focus())
</script>

<template>
  <section class="card topic-panel">
    <p>Question {{ number }} / {{ total }}</p>
    <progress :max="total" :value="number" aria-label="Quiz progress" />
    <p class="muted">{{ QUESTION_LABELS[question.type] }}</p>
    <h2 ref="heading" class="prompt" tabindex="-1">{{ question.prompt }}</h2>
    <ul class="options" role="list">
      <li v-for="(option, index) in question.options" :key="index">
        <button
          type="button"
          class="btn btn-secondary btn-block option"
          :class="{ 'is-chosen': chosen === index }"
          :aria-pressed="chosen === index"
          :disabled="locked"
          @click="emit('choose', index)"
        >
          {{ option }}
        </button>
      </li>
    </ul>
  </section>
</template>

<style scoped src="../pages/topic-learning.css"></style>
<style scoped>
.prompt {
  overflow-wrap: anywhere;
}

.options {
  display: grid;
  gap: 0.5rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.topic-panel .option {
  justify-self: stretch;
  width: 100%;
  min-height: 3rem;
  overflow-wrap: anywhere;
  white-space: normal;
}

.option.is-chosen {
  outline: 2px solid var(--primary);
}

.option:disabled {
  cursor: default;
  opacity: 0.7;
}
</style>
