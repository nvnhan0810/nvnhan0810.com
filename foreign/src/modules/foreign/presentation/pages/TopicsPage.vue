<script setup lang="ts">
import { RouterLink } from 'vue-router'
import { RoutePath } from '../../../../app/router/paths'
import { Head } from '../../../../legacy/application/navigation'
import AppLayout from '../../../../legacy/presentation/Layouts/AppLayout.vue'
import { TOPIC_LABELS } from '../../domain/topics'
import { useTopicsOverview } from '../composables/use-topic-learning'

const { state, load } = useTopicsOverview()
</script>

<template>
  <Head title="Topics" />
  <AppLayout title="Topics" disable-pull-to-refresh>
    <div class="topic-learning">
      <p v-if="state.status === 'loading'" role="status">Loading topics…</p>
      <section v-else-if="state.status !== 'ready'" class="card topic-panel">
        <p role="alert">Could not load topics.</p>
        <button type="button" class="btn" @click="load">Try again</button>
      </section>
      <template v-else>
        <section class="card topic-panel" aria-label="Learning stats">
          <dl class="learning-stats">
            <div>
              <dt>Current streak</dt>
              <dd>{{ state.data.streak.current }} days</dd>
            </div>
            <div>
              <dt>Longest streak</dt>
              <dd>{{ state.data.streak.longest }} days</dd>
            </div>
            <div>
              <dt>Total points</dt>
              <dd>{{ state.data.points }}</dd>
            </div>
          </dl>
          <p
            v-if="
              state.data.streak.current > 0 && !state.data.streak.active_today
            "
          >
            Study today to keep your streak
          </p>
        </section>

        <section
          v-if="state.data.unclassified_count > 0"
          class="card topic-panel classification-banner"
        >
          <p>{{ state.data.unclassified_count }} items to classify</p>
          <RouterLink class="btn btn-secondary" :to="RoutePath.classify"
            >Classify words</RouterLink
          >
        </section>

        <section v-if="state.data.topics.length === 0" class="card topic-panel">
          <h2>No topics yet</h2>
          <RouterLink class="btn btn-secondary" :to="RoutePath.lookup"
            >Go to Lookup</RouterLink
          >
        </section>

        <ul v-else class="topic-list" role="list">
          <li v-for="topic in state.data.topics" :key="topic.topic">
            <RouterLink
              class="card topic-panel topic-link"
              :to="{
                path: RoutePath.topicDetail.replace(':topic', topic.topic),
              }"
            >
              <h2>{{ TOPIC_LABELS[topic.topic] }}</h2>
              <p class="muted">
                {{ topic.item_count }} words · {{ topic.steps_passed }}/{{
                  topic.steps_total
                }}
                steps passed
              </p>
              <progress
                :max="100"
                :value="topic.progress"
                :aria-label="`${TOPIC_LABELS[topic.topic]} progress`"
              />
              <p v-if="topic.needs_review" class="review-label">Needs review</p>
            </RouterLink>
          </li>
        </ul>
      </template>
    </div>
  </AppLayout>
</template>

<style scoped src="./topic-learning.css"></style>
<style scoped>
.learning-stats {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 0.5rem;
  margin: 0;
}

.learning-stats dt {
  color: var(--muted);
  font-size: 0.85rem;
}

.learning-stats dd {
  margin: 0.25rem 0 0;
  font-size: 1.15rem;
  font-weight: 700;
  overflow-wrap: anywhere;
}

.classification-banner {
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
}

.topic-list {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
  gap: 0.75rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.topic-list .topic-panel {
  height: 100%;
  align-content: start;
}
</style>
