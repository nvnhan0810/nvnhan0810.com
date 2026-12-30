<script setup lang="ts">
import { Head } from '../../../../legacy/application/navigation'
import AppLayout from '../../../../legacy/presentation/Layouts/AppLayout.vue'
import { useClassification } from '../composables/use-classification'

const {
  batch,
  jsonText,
  loading,
  saving,
  copied,
  error,
  load,
  copyPrompt,
  save,
} = useClassification()
</script>

<template>
  <Head title="Classify words" />
  <AppLayout
    title="Classify words"
    heading="Classify words"
    disable-pull-to-refresh
  >
    <section class="card classify-words">
      <p v-if="error" class="alert alert-error" role="alert">{{ error }}</p>
      <p v-if="loading" role="status">Loading words…</p>
      <button v-else-if="!batch" type="button" class="btn" @click="load">
        Retry
      </button>
      <template v-else>
        <p>{{ batch.total }} remaining</p>
        <p v-if="!batch.items.length" role="status">All words are classified</p>
        <template v-else>
          <ul class="classify-words-list">
            <li v-for="item in batch.items" :key="`${item.kind}:${item.id}`">
              {{ item.word }} <span class="muted">({{ item.kind }})</span>
            </li>
          </ul>
          <div>
            <button
              type="button"
              class="btn btn-secondary"
              :disabled="saving"
              @click="copyPrompt"
            >
              Copy AI prompt
            </button>
            <p v-if="copied" role="status">Prompt copied</p>
          </div>
          <form class="classify-words" @submit.prevent="save">
            <label for="classification-json">Paste AI JSON</label>
            <textarea
              id="classification-json"
              v-model="jsonText"
              class="form-control"
              rows="8"
              spellcheck="false"
              :disabled="saving"
            />
            <button
              type="submit"
              class="btn"
              :disabled="saving || !jsonText.trim()"
            >
              {{ saving ? 'Saving…' : 'Save topics' }}
            </button>
          </form>
        </template>
      </template>
    </section>
  </AppLayout>
</template>

<style scoped>
.classify-words {
  display: grid;
  gap: 0.75rem;
}

.classify-words-list {
  padding-inline-start: 1.5rem;
  overflow-wrap: anywhere;
}

.classify-words .btn {
  justify-self: start;
}

.classify-words textarea {
  width: 100%;
  resize: vertical;
}
</style>
