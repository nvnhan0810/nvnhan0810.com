<script setup lang="ts">
import { CircleCheck, CircleX } from 'lucide-vue-next'
import { computed, onMounted, ref } from 'vue'
import type { Reveal } from '../../../../legacy/domain/models'
import { sensesOf } from '../../domain/topic-step'

const props = defineProps<{
  correct: boolean
  answer: string
  reveal: Reveal
  /** A missed word was rated "Forgot" by the server. */
  forgot: boolean
}>()
const emit = defineEmits<{ continue: [] }>()

const dialog = ref<HTMLDialogElement | null>(null)
const action = ref<HTMLButtonElement | null>(null)
const meaning = computed(() => sensesOf(props.reveal)[0]?.definition)

onMounted(() => {
  dialog.value?.showModal?.()
  action.value?.focus()
})
</script>

<template>
  <dialog
    ref="dialog"
    class="answer-dialog"
    :class="correct ? 'is-correct' : 'is-wrong'"
    aria-labelledby="answer-dialog-title"
    aria-describedby="answer-dialog-body"
    @cancel.prevent
  >
    <component
      :is="correct ? CircleCheck : CircleX"
      class="icon"
      :size="56"
      aria-hidden="true"
    />
    <h2 id="answer-dialog-title">{{ correct ? 'Correct!' : 'Not quite' }}</h2>
    <div id="answer-dialog-body" class="body">
      <p v-if="!correct">
        Correct answer: <strong>{{ answer }}</strong>
      </p>
      <p>
        <strong lang="en">{{ reveal.word }}</strong>
        <template v-if="meaning"> — {{ meaning }}</template>
      </p>
      <p v-if="forgot" class="forgot">Marked as Forgot</p>
    </div>
    <button
      ref="action"
      type="button"
      class="btn btn-block"
      @click="emit('continue')"
    >
      Continue
    </button>
  </dialog>
</template>

<style scoped>
.answer-dialog {
  width: min(24rem, calc(100vw - 2rem));
  max-height: calc(100dvh - 2rem);
  padding: 1.5rem;
  border: 2px solid var(--success);
  border-radius: 1rem;
  background: var(--card);
  color: var(--text);
  text-align: center;
  overflow-wrap: anywhere;
  animation: dialog-in 0.2s ease-out;
}

.answer-dialog.is-wrong {
  border-color: var(--danger);
}

.answer-dialog::backdrop {
  background: rgba(0, 0, 0, 0.6);
}

.icon {
  color: var(--success);
}

.is-wrong .icon {
  color: var(--danger);
}

h2 {
  margin: 0.5rem 0;
}

.body {
  display: grid;
  gap: 0.5rem;
  margin-bottom: 1.25rem;
}

.body p {
  margin: 0;
}

.forgot {
  padding: 0.5rem;
  border-radius: 0.5rem;
  background: var(--danger-bg);
  color: var(--danger-text);
  font-weight: 700;
}

@keyframes dialog-in {
  from {
    opacity: 0;
    transform: scale(0.94);
  }
}

@media (prefers-reduced-motion: reduce) {
  .answer-dialog {
    animation: none;
  }
}
</style>
