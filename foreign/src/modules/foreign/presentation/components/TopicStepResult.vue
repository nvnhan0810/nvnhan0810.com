<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import type { StepResult } from '../../domain/topic-learning'
import { PASS_SCORE } from '../../domain/topic-step'

defineProps<{
  result: StepResult
  topicHref: string
  starting: boolean
  startFailed: boolean
}>()
const emit = defineEmits<{ review: []; retry: [] }>()

const heading = ref<HTMLHeadingElement | null>(null)
onMounted(() => heading.value?.focus())
</script>

<template>
  <section class="card topic-panel">
    <h2 ref="heading" tabindex="-1">
      {{ result.passed ? 'Step passed' : 'Not passed yet' }}
    </h2>
    <p v-if="!result.passed">You need {{ PASS_SCORE }}% to pass.</p>
    <dl class="stats">
      <div>
        <dt>Score</dt>
        <dd>{{ result.score }}%</dd>
      </div>
      <div>
        <dt>Points earned</dt>
        <dd>{{ result.points }}</dd>
      </div>
      <div>
        <dt>Best score</dt>
        <dd>{{ result.best_score }}%</dd>
      </div>
      <div>
        <dt>Streak</dt>
        <dd>{{ result.streak.current }} days</dd>
      </div>
    </dl>
    <p v-if="startFailed" role="alert">Could not start the quiz. Try again.</p>
    <template v-if="result.passed">
      <RouterLink
        v-if="result.next_step_id !== null"
        class="btn"
        :to="`${topicHref}/steps/${result.next_step_id}`"
        >Next step</RouterLink
      >
      <RouterLink class="btn btn-secondary" :to="topicHref"
        >Back to topic</RouterLink
      >
    </template>
    <template v-else>
      <button type="button" class="btn btn-secondary" @click="emit('review')">
        Review cards
      </button>
      <button
        type="button"
        class="btn"
        :disabled="starting"
        @click="emit('retry')"
      >
        Try again
      </button>
    </template>
  </section>
</template>

<style scoped src="../pages/topic-learning.css"></style>
<style scoped>
.stats {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0.75rem;
  margin: 0;
}

.stats dt {
  color: var(--muted);
}

.stats dd {
  margin: 0;
  font-size: 1.5rem;
  font-weight: 700;
}
</style>
