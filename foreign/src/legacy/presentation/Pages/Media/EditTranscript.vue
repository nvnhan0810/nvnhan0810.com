<script setup lang="ts">
import { ArrowLeft } from 'lucide-vue-next'
import { RoutePath } from '../../../../app/router/paths'

import { appPath } from '@/path'
import { Head, Link, router } from '@/application/navigation'
import { computed, onBeforeUnmount, reactive, ref } from 'vue'
import AppLayout from '@/Layouts/AppLayout.vue'
import YouTubeSyncedPlayer from '@/Components/media/YouTubeSyncedPlayer.vue'
import {
  createEmptySegment,
  findActiveSegmentIndex,
  formatClockPrecise,
  parseClock,
  parseTranscriptSegments,
  type TranscriptSegment,
} from '@/domain/transcript-sync'

type EditRow = {
  id: string
  startInput: string
  endInput: string
  text: string
}

type MediaEditItem = {
  id: number
  title: string
  type: string
  source_id: string | null
  url: string | null
  difficulty: string | null
  difficulty_label: string | null
  transcript: string | null
  transcript_segments: TranscriptSegment[]
}

const props = defineProps<{
  item: MediaEditItem
}>()

let rowSeq = 0

function nextRowId(): string {
  rowSeq += 1
  return `row-${rowSeq}`
}

function toEditRow(segment: TranscriptSegment): EditRow {
  return {
    id: nextRowId(),
    startInput: formatClockPrecise(segment.start),
    endInput: formatClockPrecise(segment.end),
    text: segment.text,
  }
}

const initialSegments = parseTranscriptSegments(props.item.transcript_segments)
const rows = ref<EditRow[]>(
  initialSegments.length > 0
    ? initialSegments.map(toEditRow)
    : [toEditRow(createEmptySegment(0))],
)

const toast = ref<{ message: string; error: boolean } | null>(null)
let toastTimer: ReturnType<typeof setTimeout> | undefined
function showToast(message: string, error = false): void {
  clearTimeout(toastTimer)
  toast.value = { message, error }
  toastTimer = setTimeout(() => {
    toast.value = null
  }, 4000)
}

const saving = ref(false)
const formError = ref<string | null>(null)
const currentTime = ref(0)
const focusedRowIndex = ref(0)
const playerRef = ref<InstanceType<typeof YouTubeSyncedPlayer> | null>(null)

const canEmbedYoutube = computed(
  (): boolean => props.item.type === 'youtube' && Boolean(props.item.source_id),
)

const previewSegments = computed((): TranscriptSegment[] => {
  const segments: TranscriptSegment[] = []

  for (const row of rows.value) {
    const start = parseClock(row.startInput)
    const end = parseClock(row.endInput)
    const text = row.text.trim()
    if (start === null || end === null || text === '') {
      continue
    }
    segments.push({
      start,
      end: end > start ? end : start + 0.01,
      text,
    })
  }

  return segments
})

const activeSegmentIndex = computed((): number =>
  findActiveSegmentIndex(previewSegments.value, currentTime.value),
)

const targetRowIndex = computed((): number => {
  if (activeSegmentIndex.value >= 0) {
    return activeSegmentIndex.value
  }
  if (focusedRowIndex.value >= 0 && focusedRowIndex.value < rows.value.length) {
    return focusedRowIndex.value
  }
  return rows.value.length > 0 ? 0 : -1
})

const fieldErrors = reactive<Record<string, string>>({})
const timeFlashes = reactive<Record<string, number>>({})

function flashTime(rowId: string, field: 'start' | 'end'): void {
  const key = `${rowId}-${field}`
  timeFlashes[key] = (timeFlashes[key] ?? 0) + 1
}

function timeFlashClass(rowId: string, field: 'start' | 'end'): string {
  const count = timeFlashes[`${rowId}-${field}`]
  return count ? (count % 2 ? 'time-flash-a' : 'time-flash-b') : ''
}

function showButtonFeedback(event: MouseEvent): void {
  const button = (event.target as Element).closest('button')
  if (!button || button.disabled) return
  button.getAnimations?.().forEach((animation) => animation.cancel())
  const reducedMotion = window.matchMedia?.(
    '(prefers-reduced-motion: reduce)',
  ).matches
  button.animate?.(
    [
      {
        filter: 'brightness(0.8)',
        transform: reducedMotion ? 'none' : 'scale(0.96)',
      },
      { filter: 'brightness(1)', transform: 'scale(1)' },
    ],
    { duration: 350, easing: 'ease-out' },
  )
}

function clearRowError(rowId: string): void {
  delete fieldErrors[rowId]
}

function validateRows(): TranscriptSegment[] | null {
  formError.value = null
  Object.keys(fieldErrors).forEach((key) => {
    delete fieldErrors[key]
  })

  const segments: TranscriptSegment[] = []
  let hasInvalid = false

  for (const row of rows.value) {
    const text = row.text.trim()
    const start = parseClock(row.startInput)
    const end = parseClock(row.endInput)

    if (
      text === '' &&
      row.startInput.trim() === '' &&
      row.endInput.trim() === ''
    ) {
      continue
    }

    if (start === null || end === null) {
      fieldErrors[row.id] = 'Use time like 0:12.500'
      hasInvalid = true
      continue
    }

    if (text === '') {
      fieldErrors[row.id] = 'Subtitle text is required'
      hasInvalid = true
      continue
    }

    if (end <= start) {
      fieldErrors[row.id] = 'End must be after start'
      hasInvalid = true
      continue
    }

    segments.push({ start, end, text })
  }

  if (hasInvalid) {
    formError.value = 'Fix highlighted rows before saving.'
    return null
  }

  return segments
}

function addRowBefore(index: number): void {
  const current = rows.value[index]
  const end = current ? (parseClock(current.startInput) ?? 0) : 0
  const previous = rows.value[index - 1]
  const start = Math.min(
    end,
    previous ? (parseClock(previous.endInput) ?? 0) : 0,
  )
  const next = toEditRow({ start, end, text: '' })
  rows.value.splice(index, 0, next)
  focusedRowIndex.value = index
}

function addRowAfter(index: number): void {
  const current = rows.value[index]
  const after = current ? (parseClock(current.endInput) ?? 0) : 0
  const next = toEditRow(createEmptySegment(after))
  rows.value.splice(index + 1, 0, next)
}

function addRow(): void {
  const last = rows.value[rows.value.length - 1]
  const after = last ? (parseClock(last.endInput) ?? 0) : 0
  rows.value.push(toEditRow(createEmptySegment(after)))
}

function removeRow(index: number): void {
  const row = rows.value[index]
  if (row) {
    clearRowError(row.id)
  }

  if (rows.value.length <= 1) {
    rows.value = [toEditRow(createEmptySegment(0))]
    return
  }

  rows.value.splice(index, 1)
}

function usePreviousEnd(index: number): void {
  const row = rows.value[index]
  const previous = rows.value[index - 1]
  if (!row || !previous) return
  const end = parseClock(previous.endInput)
  if (end === null) return
  row.startInput = formatClockPrecise(end)
  flashTime(row.id, 'start')
  clearRowError(row.id)
}

function useCurrentTime(index: number, field: 'start' | 'end'): void {
  const row = rows.value[index]
  if (!row) {
    return
  }

  const stamp = formatClockPrecise(currentTime.value)
  if (field === 'start') {
    row.startInput = stamp
  } else {
    row.endInput = stamp
  }
  flashTime(row.id, field)
  clearRowError(row.id)
}

function onPlayerTimeUpdate(seconds: number): void {
  currentTime.value = seconds
}

function seekRow(index: number): void {
  const row = rows.value[index]
  if (!row) {
    return
  }

  const start = parseClock(row.startInput)
  if (start === null) {
    return
  }

  playerRef.value?.seekTo(start, true)
}

function focusRow(index: number): void {
  focusedRowIndex.value = index
}

onBeforeUnmount(() => {
  clearTimeout(toastTimer)
})

function save(): void {
  if (saving.value) return
  const segments = validateRows()
  if (segments === null) {
    return
  }

  saving.value = true
  router.put(
    appPath(`/home/media/${props.item.id}/transcript`),
    { segments },
    {
      stayOnPage: true,
      onSuccess: () => {
        showToast('Transcript saved.')
      },
      onFinish: () => {
        saving.value = false
      },
      onError: () => {
        showToast('Could not save transcript. Please try again.', true)
      },
    },
  )
}
</script>

<template>
  <Head :title="`Edit transcript — ${item.title}`" />
  <AppLayout
    :title="item.title"
    :hide-nav="true"
    @click.capture="showButtonFeedback"
  >
    <template #header>
      <header class="user-header media-transcript-edit-header">
        <Link
          :href="appPath(RoutePath.mediaDetail.replace(':id', String(item.id)))"
          class="user-header-back user-header-back--round"
          aria-label="Back"
          ><ArrowLeft :size="20" aria-hidden="true" /></Link
        >
        <div class="media-show-header-main">
          <h1>Edit transcript</h1>
          <p class="media-transcript-edit-subtitle">{{ item.title }}</p>
        </div>
        <button
          type="button"
          class="btn btn-sm"
          :disabled="saving"
          @click="save"
        >
          Save
        </button>
      </header>
    </template>

    <div
      v-if="toast"
      class="transcript-save-toast"
      :class="{ 'is-error': toast.error }"
      :role="toast.error ? 'alert' : 'status'"
    >
      {{ toast.message }}
    </div>
    <div class="media-transcript-edit-page">
      <div class="media-transcript-edit-main">
        <aside class="media-transcript-edit-player">
          <YouTubeSyncedPlayer
            v-if="canEmbedYoutube && item.source_id"
            ref="playerRef"
            :video-id="item.source_id"
            :title="item.title"
            @timeupdate="onPlayerTimeUpdate"
          />
          <p v-else class="muted media-transcript-edit-player-empty">
            No embedded player for this media.
          </p>
          <div v-if="canEmbedYoutube" class="media-transcript-edit-playback">
            <p class="media-transcript-edit-clock muted">
              Now: {{ formatClockPrecise(currentTime) }}
            </p>
          </div>
          <p v-else class="media-transcript-edit-clock muted">
            Now: {{ formatClockPrecise(currentTime) }}
          </p>
        </aside>

        <section
          class="media-transcript-edit-panel"
          aria-label="Edit transcript segments"
        >
          <p v-if="formError" class="media-transcript-edit-error" role="alert">
            {{ formError }}
          </p>

          <div class="media-transcript-edit-list">
            <article
              v-for="(row, index) in rows"
              :key="row.id"
              class="media-transcript-edit-row"
              :class="{
                'is-active':
                  index === activeSegmentIndex || index === targetRowIndex,
                'is-invalid': Boolean(fieldErrors[row.id]),
              }"
              @focusin="focusRow(index)"
              @pointerdown="focusRow(index)"
            >
              <div class="media-transcript-edit-times">
                <label class="media-transcript-edit-field">
                  <span>Start</span>
                  <input
                    v-model="row.startInput"
                    :class="timeFlashClass(row.id, 'start')"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    spellcheck="false"
                    placeholder="0:00.000"
                    @input="clearRowError(row.id)"
                  />
                </label>
                <label class="media-transcript-edit-field">
                  <span>End</span>
                  <input
                    v-model="row.endInput"
                    :class="timeFlashClass(row.id, 'end')"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    spellcheck="false"
                    placeholder="0:02.000"
                    @input="clearRowError(row.id)"
                  />
                </label>
              </div>

              <label
                class="media-transcript-edit-field media-transcript-edit-field--text"
              >
                <span>Subtitle</span>
                <textarea
                  v-model="row.text"
                  rows="2"
                  placeholder="Subtitle text"
                  spellcheck="false"
                  @input="clearRowError(row.id)"
                />
              </label>

              <p
                v-if="fieldErrors[row.id]"
                class="media-transcript-edit-row-error"
              >
                {{ fieldErrors[row.id] }}
              </p>

              <div class="media-transcript-edit-row-actions">
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  :disabled="
                    index === 0 ||
                    parseClock(rows[index - 1]?.endInput ?? '') === null
                  "
                  @click="usePreviousEnd(index)"
                >
                  Start = previous
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  @click="useCurrentTime(index, 'start')"
                >
                  Start = now
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  @click="useCurrentTime(index, 'end')"
                >
                  End = now
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  :disabled="!canEmbedYoutube"
                  @click="seekRow(index)"
                >
                  Play from start
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  @click="addRowBefore(index)"
                >
                  + Above
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  @click="addRowAfter(index)"
                >
                  + Below
                </button>
                <button
                  type="button"
                  class="btn btn-sm btn-secondary"
                  @click="removeRow(index)"
                >
                  Remove
                </button>
              </div>
            </article>
          </div>

          <div class="media-transcript-edit-footer">
            <button
              type="button"
              class="btn btn-sm btn-secondary"
              @click="addRow"
            >
              Add line
            </button>
            <button
              type="button"
              class="btn btn-sm"
              :disabled="saving"
              @click="save"
            >
              Save transcript
            </button>
          </div>
        </section>
      </div>
    </div>
  </AppLayout>
</template>

<style scoped>
.time-flash-a {
  animation: time-updated-a 800ms ease-out;
}
.time-flash-b {
  animation: time-updated-b 800ms ease-out;
}
@keyframes time-updated-a {
  from {
    background: color-mix(in srgb, var(--primary, #4361ee) 28%, var(--card));
    box-shadow: 0 0 0 2px var(--primary, #4361ee);
  }
}
@keyframes time-updated-b {
  from {
    background: color-mix(in srgb, var(--primary, #4361ee) 28%, var(--card));
    box-shadow: 0 0 0 2px var(--primary, #4361ee);
  }
}
@media (prefers-reduced-motion: reduce) {
  .time-flash-a,
  .time-flash-b {
    animation-duration: 150ms;
  }
}
.transcript-save-toast {
  position: fixed;
  bottom: calc(24px + env(safe-area-inset-bottom));
  left: 50%;
  transform: translateX(-50%);
  z-index: 100;
  max-width: calc(100vw - 32px);
  padding: 12px 20px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--card);
  color: var(--text);
  box-shadow: 0 4px 20px #0003;
}
.transcript-save-toast.is-error {
  color: var(--danger, #dc2626);
}
</style>
