<script setup lang="ts">
import { Lock } from 'lucide-vue-next'
import { computed } from 'vue'
import { RouterLink, useRoute } from 'vue-router'
import { RoutePath } from '../../../../app/router/paths'
import { Head } from '../../../../legacy/application/navigation'
import AppLayout from '../../../../legacy/presentation/Layouts/AppLayout.vue'
import type { StepStatus } from '../../domain/topic-learning'
import { TOPIC_LABELS, WORD_LEVEL_LABELS } from '../../domain/topics'
import { useTopicRoadmap } from '../composables/use-topic-learning'

const STEP_STATUS_LABELS: Record<StepStatus, string> = {
  locked: 'Locked',
  available: 'Available',
  passed: 'Passed',
}

const route = useRoute()
const { state, load } = useTopicRoadmap(() => route.params.topic)
const title = computed(() =>
  state.value.status === 'ready'
    ? TOPIC_LABELS[state.value.data.topic]
    : 'Topic roadmap',
)
</script>

<template>
  <Head :title="title" />
  <AppLayout
    :title="title"
    :back-href="RoutePath.topics"
    disable-pull-to-refresh
  >
    <div class="topic-learning">
      <p v-if="state.status === 'loading'" role="status">Loading roadmap…</p>
      <section
        v-else-if="state.status === 'not-found'"
        class="card topic-panel"
      >
        <h2>Topic not found</h2>
        <RouterLink class="btn btn-secondary" :to="RoutePath.topics"
          >Back to Topics</RouterLink
        >
      </section>
      <section v-else-if="state.status === 'error'" class="card topic-panel">
        <p role="alert">Could not load the roadmap.</p>
        <button type="button" class="btn" @click="load">Try again</button>
      </section>
      <template v-else-if="state.status === 'ready'">
        <section class="card topic-panel">
          <p>Topic progress · {{ state.data.progress }}%</p>
          <progress
            :max="100"
            :value="state.data.progress"
            aria-label="Topic progress"
          />
        </section>
        <ol class="roadmap" role="list">
          <li v-for="step in state.data.steps" :key="step.id">
            <component
              :is="step.status === 'locked' ? 'article' : RouterLink"
              :to="
                step.status === 'locked'
                  ? undefined
                  : `${RoutePath.topics}/${state.data.topic}/steps/${step.id}`
              "
              class="card topic-panel"
              :class="{ 'topic-link': step.status !== 'locked' }"
            >
              <header class="step-heading">
                <h2>
                  Step {{ step.number }} · {{ WORD_LEVEL_LABELS[step.level] }}
                </h2>
                <span class="step-status">
                  <Lock
                    v-if="step.status === 'locked'"
                    :size="16"
                    aria-hidden="true"
                  />
                  {{ STEP_STATUS_LABELS[step.status] }}
                </span>
              </header>
              <p class="muted">{{ step.item_count }} words</p>
              <p>
                Best score: {{ step.best_score ?? '—' }} · Strength:
                {{ step.strength }}%
              </p>
              <progress
                :max="100"
                :value="step.strength"
                :aria-label="`Step ${step.number} strength`"
              />
              <p v-if="step.needs_review" class="review-label">Needs review</p>
              <p v-if="step.status === 'locked'">
                Pass the previous step to unlock
              </p>
            </component>
          </li>
        </ol>
      </template>
    </div>
  </AppLayout>
</template>

<style scoped src="./topic-learning.css"></style>
<style scoped>
.roadmap {
  display: grid;
  gap: 0.75rem;
  margin: 0;
  padding: 0 0 0 0.75rem;
  border-inline-start: 2px solid var(--border);
  list-style: none;
}

.step-heading {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: center;
  gap: 0.5rem;
}

.step-status {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  color: var(--muted);
  font-weight: 600;
}
</style>
