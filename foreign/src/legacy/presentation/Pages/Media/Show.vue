<script setup lang="ts">
import { ArrowLeft } from 'lucide-vue-next'
import { RoutePath } from '../../../../app/router/paths'

import { appPath } from '@/path'
import { Head, Link, usePage, useForm, router } from '@/application/navigation'
import { computed, ref, watch, onMounted, onUnmounted } from 'vue'
import {
  ChevronDown,
  ChevronUp,
  ClipboardList,
  Columns2,
  LoaderCircle,
  RectangleHorizontal,
  X,
} from 'lucide-vue-next'
import AppLayout from '@/Layouts/AppLayout.vue'
import YouTubeSyncedPlayer from '@/Components/media/YouTubeSyncedPlayer.vue'
import TimedTranscriptList from '@/Components/media/TimedTranscriptList.vue'
import {
  findActiveSegmentIndex,
  parseTranscriptSegments,
  type TranscriptSegment,
} from '@/domain/transcript-sync'
import {
  EXAM_LEVELS,
  EXAM_LEVEL_LABELS,
  EXAM_SOURCE_LABELS,
  defaultExamLevel,
  formatExamDate,
  isExamRequestActive,
  type ExamLevel,
  type ExamRequest,
  type ExamSummary,
} from '../../../../modules/foreign/domain/listening-exam'

type MediaShowItem = {
  id: number
  title: string
  type: string
  source_id: string | null
  url: string | null
  frequency: string | null
  difficulty: string | null
  difficulty_label: string | null
  transcript: string | null
  transcript_segments: TranscriptSegment[] | null
  analysis_status: string | null
  transcript_status?: string | null
  transcript_error?: string | null
  transcript_verified_at?: string | null
}

const props = withDefaults(
  defineProps<{
    item: MediaShowItem
    exams?: ExamSummary[]
    exam_request?: ExamRequest | null
  }>(),
  { exams: () => [], exam_request: null },
)

const examActive = computed(() => isExamRequestActive(props.exam_request))

const transcriptPending = computed(() =>
  ['queued', 'running'].includes(props.item.transcript_status || ''),
)
let pollTimer: ReturnType<typeof setInterval> | undefined
let polling = false
const needsPolling = computed(() => transcriptPending.value || examActive.value)
watch(
  needsPolling,
  (pending) => {
    clearInterval(pollTimer)
    if (pending)
      pollTimer = setInterval(async () => {
        if (polling) return
        polling = true
        try {
          await router.reload({ background: true })
        } catch {
          /* Retry transient polling failures on the next tick. */
        } finally {
          polling = false
        }
      }, 2000)
  },
  { immediate: true },
)
onUnmounted(() => clearInterval(pollTimer))
const listened = useForm({})
const verifyForm = useForm({})
const examForm = useForm({ level: defaultExamLevel(props.item.difficulty) })
const deleteForm = useForm({})
const page0 = usePage()
const actionError = computed((): string => {
  const errors = page0.props.errors as Record<string, string> | undefined
  return errors?.request ?? errors?.error ?? ''
})

const isVerified = computed((): boolean =>
  Boolean(props.item.transcript_verified_at),
)
const hasTranscript = computed(
  (): boolean =>
    Boolean(props.item.transcript?.trim()) ||
    parseTranscriptSegments(props.item.transcript_segments).length > 0,
)

function toggleVerified(): void {
  verifyForm.clearErrors()
  const path = appPath(`/home/media/${props.item.id}/verify-transcript`)
  if (isVerified.value) verifyForm.delete(path)
  else verifyForm.post(path)
}

function selectLevel(level: ExamLevel): void {
  examForm.level = level
}

function createExam(): void {
  examForm.clearErrors()
  examForm.post(appPath(`/home/media/${props.item.id}/exams`))
}

function deleteExam(exam: ExamSummary): void {
  if (!window.confirm('Xóa đề này?')) return
  deleteForm.clearErrors()
  deleteForm.delete(appPath(`/home/media/${props.item.id}/exams/${exam.id}`))
}

function examHref(exam: ExamSummary): string {
  return RoutePath.mediaExam
    .replace(':id', String(props.item.id))
    .replace(':examId', String(exam.id))
}
const captionForm = useForm({})
function markListened() {
  listened.post(appPath(`/home/media/${props.item.id}/listened`))
}
function fetchCaptions() {
  captionForm.post(appPath(`/home/media/${props.item.id}/captions`))
}
const page = usePage()
const isFlcApp = computed(() =>
  Boolean((page.props as { isFlcApp?: boolean }).isFlcApp),
)

const youtubeWatchUrl = computed((): string | null => {
  if (props.item.url) {
    return props.item.url
  }
  if (props.item.source_id) {
    return `https://www.youtube.com/watch?v=${props.item.source_id}`
  }
  return null
})

const youtubeThumbUrl = computed((): string | null => {
  if (!props.item.source_id) {
    return null
  }
  return `https://i.ytimg.com/vi/${props.item.source_id}/hqdefault.jpg`
})

const currentTime = ref(0)
const playerRef = ref<InstanceType<typeof YouTubeSyncedPlayer> | null>(null)

const segments = computed((): TranscriptSegment[] =>
  parseTranscriptSegments(props.item.transcript_segments),
)

const hasTimedTranscript = computed((): boolean => segments.value.length > 0)

const activeSegmentIndex = computed((): number =>
  findActiveSegmentIndex(segments.value, currentTime.value),
)

const difficultyLabel = computed((): string => {
  if (props.item.difficulty_label) {
    return props.item.difficulty_label
  }
  if (props.item.difficulty === 'beginner') {
    return 'Beginner'
  }
  if (props.item.difficulty === 'advanced') {
    return 'Advanced'
  }
  return 'Intermediate'
})

const canEmbedYoutube = computed(
  (): boolean =>
    props.item.type === 'youtube' &&
    Boolean(props.item.source_id) &&
    !isFlcApp.value,
)

const VIDEO_WIDE_KEY = 'foreign.media.videoWide'
const TRANSCRIPT_COLLAPSED_KEY = 'foreign.media.transcriptCollapsed'

function readFlag(key: string): boolean {
  try {
    return window.localStorage.getItem(key) === '1'
  } catch {
    return false
  }
}

function writeFlag(key: string, value: boolean): void {
  try {
    window.localStorage.setItem(key, value ? '1' : '0')
  } catch {
    /* Storage may be unavailable (private mode); keep in-memory state. */
  }
}

const videoWide = ref(readFlag(VIDEO_WIDE_KEY))
const transcriptCollapsed = ref(readFlag(TRANSCRIPT_COLLAPSED_KEY))
watch(videoWide, (value) => writeFlag(VIDEO_WIDE_KEY, value))
watch(transcriptCollapsed, (value) =>
  writeFlag(TRANSCRIPT_COLLAPSED_KEY, value),
)

const EXAM_DIALOG_LABEL = 'Đề luyện nghe'
const EXAM_DIALOG_CLOSE_LABEL = 'Đóng'
const EXAM_OPEN_LABEL = 'Đề'
const ESCAPE_KEY = 'Escape'

const examDialogOpen = ref(false)

function openExamDialog(): void {
  examDialogOpen.value = true
}

function closeExamDialog(): void {
  examDialogOpen.value = false
}

function onExamDialogKeydown(event: KeyboardEvent): void {
  if (event.key === ESCAPE_KEY && examDialogOpen.value) closeExamDialog()
}

onMounted(() => document.addEventListener('keydown', onExamDialogKeydown))
onUnmounted(() => document.removeEventListener('keydown', onExamDialogKeydown))

function toggleVideoWide(): void {
  videoWide.value = !videoWide.value
}

function toggleTranscript(): void {
  transcriptCollapsed.value = !transcriptCollapsed.value
}

function onPlayerTimeUpdate(seconds: number): void {
  currentTime.value = seconds
}

function onTranscriptSeek(seconds: number): void {
  playerRef.value?.seekTo(seconds, true)
}
</script>

<template>
  <Head :title="item.title" />
  <AppLayout :title="item.title">
    <template #header>
      <header class="user-header media-show-header">
        <Link
          :href="appPath(RoutePath.media)"
          class="user-header-back user-header-back--round"
          aria-label="Back"
          ><ArrowLeft :size="20" aria-hidden="true" /></Link
        >
        <div class="media-show-header-main">
          <h1>{{ item.title }}</h1>
        </div>
        <span class="user-header-spacer" aria-hidden="true" />
      </header>
    </template>

    <div class="media-show-page">
      <div
        class="media-show-main"
        :class="{
          'is-video-wide': videoWide,
          'is-transcript-collapsed': transcriptCollapsed,
        }"
      >
        <a
          v-if="
            item.type === 'youtube' &&
            item.source_id &&
            isFlcApp &&
            youtubeWatchUrl
          "
          :href="youtubeWatchUrl"
          class="video-embed video-embed--external"
          :aria-label="`Open ${item.title} in YouTube`"
        >
          <img
            v-if="youtubeThumbUrl"
            :src="youtubeThumbUrl"
            :alt="item.title"
            class="video-embed-thumb"
          />
          <span class="video-embed-play" aria-hidden="true">▶</span>
          <span class="video-embed-label">Open in YouTube</span>
        </a>
        <YouTubeSyncedPlayer
          v-else-if="canEmbedYoutube && item.source_id"
          ref="playerRef"
          :video-id="item.source_id"
          :title="item.title"
          @timeupdate="onPlayerTimeUpdate"
        >
          <template #toolbar-actions>
            <button
              type="button"
              class="media-layout-toggle"
              :aria-pressed="videoWide"
              :aria-label="
                videoWide ? 'Show transcript beside video' : 'Full width video'
              "
              :title="
                videoWide ? 'Show transcript beside video' : 'Full width video'
              "
              @click="toggleVideoWide"
            >
              <Columns2 v-if="videoWide" :size="20" aria-hidden="true" />
              <RectangleHorizontal v-else :size="20" aria-hidden="true" />
            </button>
          </template>
        </YouTubeSyncedPlayer>
        <p v-else-if="item.url" class="media-show-open-link">
          <a :href="item.url" target="_blank" rel="noopener" class="btn"
            >Open media</a
          >
        </p>

        <section class="transcript-panel" aria-label="Transcript">
          <div class="transcript-panel-head">
            <div class="transcript-panel-heading">
              <h2 class="transcript-panel-title">Transcript</h2>
              <span
                class="verify-badge"
                :class="{ 'verify-badge--on': isVerified }"
                >{{
                  isVerified ? 'Đã chuẩn hóa transcript' : 'Chưa chuẩn hóa'
                }}</span
              >
              <span
                class="difficulty-tag"
                :class="`difficulty-tag--${item.difficulty || 'intermediate'}`"
                >{{ difficultyLabel }}</span
              >
            </div>
            <div class="transcript-panel-actions">
              <button
                v-if="!item.transcript && !hasTimedTranscript"
                type="button"
                class="btn btn-sm btn-secondary"
                :disabled="captionForm.processing || transcriptPending"
                @click="fetchCaptions"
              >
                Fetch captions
              </button>
              <button
                type="button"
                class="btn btn-sm btn-secondary exam-open-btn"
                aria-haspopup="dialog"
                :aria-expanded="examDialogOpen"
                :aria-label="EXAM_DIALOG_LABEL"
                :title="EXAM_DIALOG_LABEL"
                @click="openExamDialog"
              >
                <ClipboardList :size="16" aria-hidden="true" />
                {{ EXAM_OPEN_LABEL }}
              </button>
              <Link
                :href="
                  appPath(
                    RoutePath.transcriptEdit.replace(':id', String(item.id)),
                  )
                "
                class="btn btn-sm btn-secondary"
              >
                {{ item.transcript || hasTimedTranscript ? 'Edit' : 'Add' }}
              </Link>
              <button
                type="button"
                class="transcript-collapse-toggle"
                :aria-expanded="!transcriptCollapsed"
                aria-controls="media-transcript-body"
                :aria-label="
                  transcriptCollapsed ? 'Show transcript' : 'Hide transcript'
                "
                :title="
                  transcriptCollapsed ? 'Show transcript' : 'Hide transcript'
                "
                @click="toggleTranscript"
              >
                <ChevronDown
                  v-if="transcriptCollapsed"
                  :size="18"
                  aria-hidden="true"
                />
                <ChevronUp v-else :size="18" aria-hidden="true" />
              </button>
            </div>
          </div>

          <div
            v-show="!transcriptCollapsed"
            id="media-transcript-body"
            class="transcript-scroll-panel"
          >
            <div class="transcript-view">
              <div
                v-if="transcriptPending && !hasTimedTranscript"
                class="transcript-queue-loading"
                role="status"
                aria-label="Fetching transcript"
              >
                <LoaderCircle
                  class="transcript-queue-spinner"
                  :size="32"
                  aria-hidden="true"
                />
              </div>
              <p
                v-else-if="
                  item.transcript_status === 'failed' && !hasTimedTranscript
                "
                class="alert alert-error"
                role="alert"
              >
                {{
                  item.transcript_error ||
                  'Could not fetch captions. Retry or add a transcript manually.'
                }}
              </p>
              <TimedTranscriptList
                v-else-if="hasTimedTranscript"
                :segments="segments"
                :active-index="activeSegmentIndex"
                @seek="onTranscriptSeek"
              />
              <div v-else-if="item.transcript" class="transcript-text">
                {{ item.transcript }}
              </div>
              <p v-else class="muted transcript-empty">No transcript yet.</p>
            </div>
          </div>
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            :disabled="verifyForm.processing || (!isVerified && !hasTranscript)"
            @click="toggleVerified"
          >
            {{ isVerified ? 'Bỏ đánh dấu' : 'Đánh dấu đã chuẩn hóa' }}
          </button>
          <button
            type="button"
            class="btn btn-sm btn-secondary"
            :disabled="listened.processing"
            @click="markListened"
          >
            Mark listened
          </button>
        </section>
      </div>

      <div
        v-if="examDialogOpen"
        class="exam-dialog-backdrop"
        @click.self="closeExamDialog"
      >
        <section
          class="exam-dialog"
          role="dialog"
          aria-modal="true"
          :aria-label="EXAM_DIALOG_LABEL"
        >
          <header class="exam-dialog-head">
            <h2 class="transcript-panel-title">{{ EXAM_DIALOG_LABEL }}</h2>
            <button
              type="button"
              class="transcript-collapse-toggle"
              :aria-label="EXAM_DIALOG_CLOSE_LABEL"
              :title="EXAM_DIALOG_CLOSE_LABEL"
              @click="closeExamDialog"
            >
              <X :size="18" aria-hidden="true" />
            </button>
          </header>
          <div class="exam-level-picker" role="group" aria-label="Chọn cấp độ">
            <button
              v-for="level in EXAM_LEVELS"
              :key="level"
              type="button"
              class="exam-level-option"
              :class="{ active: examForm.level === level }"
              :aria-pressed="examForm.level === level"
              @click="selectLevel(level)"
            >
              {{ EXAM_LEVEL_LABELS[level] }}
            </button>
          </div>
          <button
            type="button"
            class="btn exam-create"
            :disabled="!isVerified || examActive || examForm.processing"
            @click="createExam"
          >
            {{ examActive ? 'Đang tạo đề…' : 'Tạo đề' }}
          </button>
          <p v-if="!isVerified" class="muted exam-hint">
            Cần chuẩn hóa transcript trước
          </p>
          <p v-else-if="examActive" class="muted exam-hint">
            Đề sẽ được tạo trong vài phút
          </p>
          <p
            v-else-if="exam_request?.status === 'failed'"
            class="alert alert-error"
            role="alert"
          >
            {{ exam_request.error || 'Tạo đề thất bại. Hãy thử lại.' }}
          </p>
          <p v-if="actionError" class="alert alert-error" role="alert">
            {{ actionError }}
          </p>

          <p v-if="exams.length === 0" class="muted exam-empty">
            Chưa có đề nào
          </p>
          <ul v-else class="exam-list">
            <li v-for="exam in exams" :key="exam.id" class="exam-row">
              <Link :href="examHref(exam)" class="exam-row-link">
                <span
                  class="exam-level-badge"
                  :class="`exam-level-badge--${exam.level}`"
                  >{{ EXAM_LEVEL_LABELS[exam.level] }}</span
                >
                <span>{{ exam.question_count }} câu</span>
                <span class="muted">{{ formatExamDate(exam.created_at) }}</span>
                <span class="muted">{{ EXAM_SOURCE_LABELS[exam.source] }}</span>
              </Link>
              <button
                type="button"
                class="btn btn-sm btn-secondary"
                :disabled="deleteForm.processing"
                aria-label="Xóa đề"
                @click="deleteExam(exam)"
              >
                Xóa
              </button>
            </li>
          </ul>
        </section>
      </div>
    </div>
  </AppLayout>
</template>

<style scoped>
.verify-badge,
.exam-level-badge {
  display: inline-block;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 700;
  background: var(--btn-secondary-bg);
  color: var(--muted);
}
.verify-badge--on,
.exam-level-badge--easy {
  background: var(--success-bg);
  color: var(--success-text);
}
.exam-level-badge--medium {
  background: var(--primary-soft);
  color: var(--primary);
}
.exam-level-badge--hard {
  background: var(--danger-bg);
  color: var(--danger-text);
}
.exam-dialog-backdrop {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 16px;
  background: rgb(0 0 0 / 0.45);
}
.exam-dialog {
  display: flex;
  flex-direction: column;
  gap: 12px;
  width: min(480px, 100%);
  max-height: 85vh;
  overflow: auto;
  padding: 16px;
  background: var(--card);
  border: 1px solid var(--border);
  border-radius: 12px;
}
.exam-dialog-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.exam-open-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.exam-level-picker {
  display: flex;
  gap: 4px;
  padding: 4px;
  background: var(--btn-secondary-bg);
  border-radius: 10px;
}
.exam-level-option {
  flex: 1;
  min-height: 40px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text);
  font-weight: 600;
  cursor: pointer;
}
.exam-level-option.active {
  background: var(--card);
  color: var(--primary);
  box-shadow: 0 1px 3px var(--shadow-nav);
}
.exam-create {
  width: 100%;
}
.exam-hint,
.exam-empty {
  margin: 0;
  font-size: 13px;
}
.exam-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}
.exam-row {
  display: flex;
  align-items: center;
  gap: 8px;
}
.exam-row-link {
  display: flex;
  flex: 1;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 10px;
  min-width: 0;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  color: var(--text);
  text-decoration: none;
  font-size: 14px;
}
.media-layout-toggle,
.transcript-collapse-toggle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--primary);
  cursor: pointer;
}
.media-layout-toggle {
  width: 40px;
  height: 40px;
}
.transcript-collapse-toggle {
  width: 32px;
  height: 32px;
}
.media-layout-toggle:hover,
.transcript-collapse-toggle:hover {
  background: var(--primary-soft);
}
.media-layout-toggle:focus-visible,
.transcript-collapse-toggle:focus-visible {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}
/* Side-by-side layout only exists on wide screens. */
@media (max-width: 1023px) {
  .media-layout-toggle {
    display: none;
  }
}
.transcript-queue-loading {
  display: grid;
  place-items: center;
  min-height: 180px;
  color: var(--primary);
}
.transcript-queue-spinner {
  animation: transcript-queue-spin 0.8s linear infinite;
}
@keyframes transcript-queue-spin {
  to {
    transform: rotate(360deg);
  }
}
@media (prefers-reduced-motion: reduce) {
  .transcript-queue-spinner {
    animation: none;
  }
}
</style>
