<script setup lang="ts">
import { computed } from 'vue'
import type { ClipRange } from '../../media/domain/clip'
import { OutputFormat } from '../../media/domain/media'
import { buildYoutubeEmbedUrl } from '../mediaPreviewUrl'

const props = defineProps<{
  videoId: string | null
  range: ClipRange
  format: OutputFormat
  previewUrl: string | null
  previewing: boolean
  disabled: boolean
}>()
defineEmits<{ preview: [] }>()

const embedUrl = computed(() => (props.videoId === null ? null : buildYoutubeEmbedUrl(props.videoId, props.range)))
const embedKey = computed(() => `${props.range.startMs}-${props.range.endMs}`)
const isVideo = computed(() => props.format === OutputFormat.Video)
</script>

<template>
  <div class="preview">
    <iframe v-if="embedUrl !== null" :key="embedKey" :src="embedUrl" title="Nghe thử đoạn cắt trên YouTube" allow="autoplay; encrypted-media; picture-in-picture" referrerpolicy="strict-origin-when-cross-origin" allowfullscreen></iframe>
    <template v-else>
      <button type="button" class="btn secondary" :disabled="disabled || previewing" aria-label="Nghe thử đoạn cắt" @click="$emit('preview')">{{ previewing ? 'Đang xử lý…' : 'Nghe thử đoạn cắt' }}</button>
      <video v-if="previewUrl !== null && isVideo" :src="previewUrl" controls playsinline></video>
      <audio v-else-if="previewUrl !== null" :src="previewUrl" controls></audio>
    </template>
  </div>
</template>

<style scoped>
.preview{display:flex;flex-direction:column;gap:12px}
iframe{width:100%;aspect-ratio:16/9;border:0;border-radius:10px;background:#000}
video{width:100%;border-radius:10px;background:#000}
audio{width:100%}
</style>
