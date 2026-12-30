<script setup lang="ts">
import { Volume2 } from 'lucide-vue-next'
import { computed } from 'vue'
import {
  fetchDictionaryPronounceUrl,
  playPronunciation,
} from '../../../../legacy/infrastructure/pronunciation'
import type { StepItem } from '../../domain/topic-learning'
import { sensesOf } from '../../domain/topic-step'

const props = defineProps<{ item: StepItem; flipped: boolean }>()
const emit = defineEmits<{ flip: [] }>()

const senses = computed(() => sensesOf(props.item.reveal))

function pronounce(): void {
  const { word, audio_url } = props.item.reveal
  void playPronunciation({
    word,
    audioUrl: audio_url,
    fetchAudioUrl:
      props.item.kind === 'word'
        ? () => fetchDictionaryPronounceUrl(word)
        : undefined,
  })
}
</script>

<template>
  <div class="flashcard-wrap">
    <button
      type="button"
      class="card flashcard"
      :class="{ 'is-flipped': flipped }"
      :aria-pressed="flipped"
      @click="emit('flip')"
    >
      <span v-if="!flipped" class="face">
        <strong class="word">{{ item.reveal.word }}</strong>
        <span v-if="item.reveal.phonetic" class="muted">{{
          item.reveal.phonetic
        }}</span>
        <span class="muted hint">Tap to see the meaning</span>
      </span>
      <span v-else class="face">
        <span v-for="(sense, index) in senses" :key="index" class="sense">
          <span v-if="sense.partOfSpeech" class="muted">{{
            sense.partOfSpeech
          }}</span>
          <strong>{{ sense.definition }}</strong>
          <span v-if="sense.example" lang="en">{{ sense.example }}</span>
          <span v-if="sense.translation" class="muted" lang="vi">{{
            sense.translation
          }}</span>
        </span>
      </span>
    </button>
    <button
      v-if="!flipped"
      type="button"
      class="btn btn-secondary pronounce"
      :aria-label="`Play pronunciation of ${item.reveal.word}`"
      @click="pronounce"
    >
      <Volume2 :size="20" aria-hidden="true" />
    </button>
  </div>
</template>

<style scoped>
.flashcard-wrap {
  position: relative;
}

.flashcard {
  display: grid;
  place-items: center;
  width: 100%;
  min-height: 16rem;
  padding: 3.5rem 1rem 1.5rem;
  color: var(--text);
  font: inherit;
  text-align: center;
  overflow-wrap: anywhere;
  cursor: pointer;
}

.flashcard:focus-visible {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}

.face,
.sense {
  display: grid;
  gap: 0.35rem;
}

.face {
  gap: 1rem;
  animation: flip-in 0.25s ease-out;
}

.word {
  font-size: 2rem;
}

.hint {
  font-size: 0.85rem;
}

.pronounce {
  position: absolute;
  top: 0.75rem;
  right: 0.75rem;
  min-width: 2.75rem;
  min-height: 2.75rem;
}

@keyframes flip-in {
  from {
    opacity: 0;
    transform: rotateY(70deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .face {
    animation: none;
  }
}
</style>
