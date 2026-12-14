<script setup lang="ts">
import { computed } from 'vue'
import { MAX_CLIP_MS, MIN_CLIP_MS } from '../../media/domain/clip'
import type { ClipHandle, ClipRange } from '../../media/domain/clip'
import { formatTimestamp } from '../../media/domain/time'

const SLIDER_MAX_PERCENT = 100

const props = defineProps<{
  range: ClipRange
  durationMs: number
  startText: string
  endText: string
  startError: string | null
  endError: string | null
  message: string | null
  clipLengthMs: number
}>()

const emit = defineEmits<{
  'update:startText': [value: string]
  'update:endText': [value: string]
  move: [handle: ClipHandle, valueMs: number]
  commit: [handle: ClipHandle]
}>()

const startPercent = computed(() => (props.range.startMs / props.durationMs) * SLIDER_MAX_PERCENT)
const endPercent = computed(() => (props.range.endMs / props.durationMs) * SLIDER_MAX_PERCENT)
const overLimit = computed(() => props.clipLengthMs > MAX_CLIP_MS)

function onSlider(handle: ClipHandle, event: Event): void {
  if (event.target instanceof HTMLInputElement) emit('move', handle, Number(event.target.value))
}
function onText(handle: ClipHandle, event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return
  if (handle === 'start') emit('update:startText', event.target.value)
  else emit('update:endText', event.target.value)
}
</script>

<template>
  <div class="range-editor">
    <div class="track-wrap">
      <div class="track" aria-hidden="true"><div class="selected" :style="{ left: `${startPercent}%`, width: `${endPercent - startPercent}%` }"></div></div>
      <input class="thumb" type="range" min="0" :max="durationMs" :step="MIN_CLIP_MS" :value="range.startMs" aria-label="Điểm bắt đầu" :aria-valuetext="formatTimestamp(range.startMs)" @input="onSlider('start', $event)" />
      <input class="thumb" type="range" min="0" :max="durationMs" :step="MIN_CLIP_MS" :value="range.endMs" aria-label="Điểm kết thúc" :aria-valuetext="formatTimestamp(range.endMs)" @input="onSlider('end', $event)" />
    </div>
    <div class="time-row">
      <div class="time-field">
        <label for="clip-start">Bắt đầu</label>
        <input id="clip-start" type="text" inputmode="decimal" autocomplete="off" :value="startText" :aria-invalid="startError !== null" aria-describedby="clip-start-error" @input="onText('start', $event)" @change="emit('commit', 'start')" @keydown.enter="emit('commit', 'start')" />
        <p id="clip-start-error" class="field-error" role="alert">{{ startError }}</p>
      </div>
      <div class="time-field">
        <label for="clip-end">Kết thúc</label>
        <input id="clip-end" type="text" inputmode="decimal" autocomplete="off" :value="endText" :aria-invalid="endError !== null" aria-describedby="clip-end-error" @input="onText('end', $event)" @change="emit('commit', 'end')" @keydown.enter="emit('commit', 'end')" />
        <p id="clip-end-error" class="field-error" role="alert">{{ endError }}</p>
      </div>
    </div>
    <p class="clip-length" aria-live="polite">Độ dài đoạn cắt: <strong>{{ formatTimestamp(clipLengthMs) }}</strong> / tối đa {{ formatTimestamp(MAX_CLIP_MS) }}</p>
    <p v-if="message !== null || overLimit" class="field-error" role="alert">{{ message }}</p>
  </div>
</template>

<style scoped>
.track-wrap{position:relative;height:36px;margin:8px 0 16px}
.track{position:absolute;left:0;right:0;top:15px;height:6px;border-radius:3px;background:var(--line)}
.selected{position:absolute;top:0;bottom:0;background:var(--green);border-radius:3px}
.thumb{position:absolute;left:0;top:0;width:100%;height:36px;margin:0;background:none;pointer-events:none;appearance:none;-webkit-appearance:none;touch-action:none}
.thumb::-webkit-slider-runnable-track{background:transparent}
.thumb::-moz-range-track{background:transparent}
.thumb::-webkit-slider-thumb{pointer-events:auto;appearance:none;-webkit-appearance:none;width:24px;height:24px;border-radius:50%;background:#fff;border:3px solid var(--green);cursor:grab;touch-action:none}
.thumb::-moz-range-thumb{pointer-events:auto;width:18px;height:18px;border-radius:50%;background:#fff;border:3px solid var(--green);cursor:grab}
.thumb:focus-visible{outline:none}
.thumb:focus-visible::-webkit-slider-thumb{outline:3px solid var(--green);outline-offset:3px}
.thumb:focus-visible::-moz-range-thumb{outline:3px solid var(--green);outline-offset:3px}
.time-row{display:grid;grid-template-columns:1fr 1fr;gap:16px}
.time-field label{display:block;font-size:13px;font-weight:600}
.time-field input{width:100%;padding:10px 12px;border:1px solid var(--line);border-radius:8px;font:15px 'JetBrains Mono',monospace;background:#fff}
.time-field input:focus-visible{outline:3px solid var(--green);outline-offset:2px}
.time-field input[aria-invalid='true']{border-color:#b3261e}
.field-error{color:#b3261e;font-size:12px;min-height:18px;margin:4px 0 0;line-height:1.5}
.clip-length{font-size:13px;color:var(--muted);margin:8px 0 0}
</style>
