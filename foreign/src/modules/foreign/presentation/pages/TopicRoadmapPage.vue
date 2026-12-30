<script setup lang="ts">
import {
  BookOpen,
  Check,
  Flag,
  Lock,
  Play,
  MountainSnow,
  Trees,
  TentTree,
} from 'lucide-vue-next'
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
        <section class="journey-summary">
          <span class="journey-icon"
            ><Flag :size="30" aria-hidden="true"
          /></span>
          <div>
            <h2>{{ title }} · {{ state.data.steps.length }} steps</h2>
            <p>Topic progress · {{ state.data.progress }}%</p>
            <progress
              :max="100"
              :value="state.data.progress"
              aria-label="Topic progress"
            />
          </div>
        </section>
        <p v-if="!state.data.steps.length" class="empty-roadmap">
          No steps yet. Add words to this topic to start learning.
        </p>
        <ol v-else class="roadmap" role="list">
          <li
            v-for="(step, index) in state.data.steps"
            :key="step.id"
            :class="step.status"
          >
            <svg
              v-if="index < state.data.steps.length - 1"
              class="trail"
              viewBox="0 0 100 60"
              preserveAspectRatio="none"
              aria-hidden="true"
            >
              <path d="M 0 0 C 0 34 100 26 100 60" />
              <path class="trail-dashes" d="M 0 0 C 0 34 100 26 100 60" />
            </svg>
            <div class="scenery" aria-hidden="true">
              <component
                :is="[Trees, TentTree, MountainSnow][index % 3]"
                :size="78"
                :stroke-width="1.4"
              />
            </div>
            <component
              :is="step.status === 'locked' ? 'article' : RouterLink"
              :to="
                step.status === 'locked'
                  ? undefined
                  : `${RoutePath.topics}/${state.data.topic}/steps/${step.id}`
              "
              class="step-card"
              :aria-current="step.status === 'available' ? 'step' : undefined"
            >
              <div class="step-tile" aria-hidden="true">
                <BookOpen :size="42" :stroke-width="1.8" />
                <span class="step-badge"
                  ><component
                    :is="
                      step.status === 'locked'
                        ? Lock
                        : step.status === 'passed'
                          ? Check
                          : Play
                    "
                    :size="16"
                    :stroke-width="3"
                /></span>
              </div>
              <h2>
                Step {{ step.number }} · {{ WORD_LEVEL_LABELS[step.level] }}
              </h2>
              <p>
                {{ step.item_count }} words ·
                {{ STEP_STATUS_LABELS[step.status] }}
              </p>
              <p v-if="step.best_score !== null">
                Best score: {{ step.best_score }}%
              </p>
              <p v-if="step.status !== 'locked'">
                Strength: {{ step.strength }}%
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
.topic-learning:has(.journey-summary) {
  --sky: #162637;
  --path: #4d638b;
  --ice: #b0dafb;
  --cream: #fdf3d3;
  background: var(--sky);
  color: #f9fcff;
  border-radius: 1.4rem;
  padding: 1.2rem clamp(0.6rem, 3vw, 1.5rem) 2rem;
  gap: 2rem;
}
.journey-summary,
.roadmap,
.empty-roadmap {
  width: min(100%, 36rem);
  margin: 0 auto;
}
.journey-summary {
  display: grid;
  grid-template-columns: auto 1fr;
  align-items: center;
  gap: 1rem;
}
.journey-icon,
.step-tile {
  display: grid;
  place-items: center;
  background: var(--cream);
  color: #73511e;
  box-shadow: 0 5px #cda761;
}
.journey-icon {
  width: 3.7rem;
  height: 3.7rem;
  border-radius: 1rem;
}
.journey-summary h2,
.step-card h2 {
  margin: 0;
  font-size: 1.05rem;
  color: inherit;
}
.journey-summary p,
.step-card p {
  margin: 0;
  font-size: 0.82rem;
  line-height: 1.4;
  color: #c7d9ef;
}
.journey-summary p {
  margin: 0.3rem 0;
}
progress {
  display: block;
  width: 100%;
  height: 0.55rem;
  accent-color: var(--ice);
}
.roadmap {
  padding: 0;
  list-style: none;
}
.roadmap li {
  position: relative;
  display: grid;
  grid-template-columns: 56% 44%;
  align-items: center;
}
.roadmap li:not(:last-child) {
  padding-bottom: 3.5rem;
}
.roadmap li:nth-child(even) {
  grid-template-columns: 44% 56%;
}
.roadmap li:nth-child(even) .step-card {
  grid-column: 2;
}
.roadmap li:nth-child(even) .scenery {
  grid-column: 1;
}
.trail {
  position: absolute;
  width: 44%;
  left: 28%;
  bottom: -0.3rem;
  height: 4.1rem;
  overflow: visible;
  fill: none;
  stroke: var(--path);
  stroke-width: 13;
}
.trail path {
  vector-effect: non-scaling-stroke;
}
.trail-dashes {
  stroke: #96b2d9;
  stroke-width: 2;
  stroke-dasharray: 5 6;
}
.roadmap li:nth-child(even) .trail {
  transform: scaleX(-1);
}
.scenery {
  grid-area: 1 / 2;
  display: grid;
  justify-items: center;
  color: #8cb8d5;
}
.scenery::after {
  content: '';
  width: 75%;
  height: 0.65rem;
  border-radius: 50%;
  background: #314964;
  box-shadow: 0 0.4rem #20364e;
}
.step-card {
  grid-area: 1 / 1;
  position: relative;
  display: grid;
  justify-items: center;
  gap: 0.35rem;
  padding: 1.1rem 0.45rem;
  text-align: center;
  background: #1e293f;
  border: 2px solid #394e6c;
  border-radius: 1.4rem;
  color: #f9fcff;
  text-decoration: none;
  overflow-wrap: anywhere;
}
.step-tile {
  position: relative;
  width: min(6.5rem, 80%);
  aspect-ratio: 1;
  border-radius: 24%;
  margin-bottom: 0.7rem;
}
.step-badge {
  display: grid;
  place-items: center;
  position: absolute;
  top: -0.35rem;
  right: -0.35rem;
  width: 1.85rem;
  height: 1.85rem;
  background: var(--ice);
  color: #162637;
  border: 3px solid #1e293f;
  border-radius: 50%;
}
.available .step-card {
  border-color: var(--ice);
  box-shadow: 0 0 0 4px #b0dafb20;
}
.passed .step-badge {
  background: #8de2bf;
}
.passed progress {
  accent-color: #8de2bf;
}
.locked .step-tile {
  background: #b7c6d9;
  color: #455875;
  box-shadow: 0 5px #687e9a;
}
.locked .step-badge {
  background: #dae3f0;
}
.step-card .review-label {
  color: #ffda8e;
}
a.step-card:hover,
a.step-card:focus-visible {
  outline: 3px solid var(--cream);
  outline-offset: 3px;
}
@media (max-width: 380px) {
  .step-card h2 {
    font-size: 0.92rem;
  }
  .step-card p {
    font-size: 0.76rem;
  }
  .scenery svg {
    width: 70%;
  }
}
</style>
