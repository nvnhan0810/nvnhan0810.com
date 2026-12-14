import { computed, getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'
import { exportClip, loadMedia } from '../media/application/media'
import type { ExportedFile } from '../media/application/media'
import { clampRange, moveHandle, validateRange } from '../media/domain/clip'
import type { ClipHandle, ClipRange } from '../media/domain/clip'
import { describeError, OutputFormat } from '../media/domain/media'
import type { MediaErrorCode, MediaInfo } from '../media/domain/media'
import { formatTimestamp, parseTimestamp } from '../media/domain/time'
import { createHttpMediaGateway, MEDIA_API_BASE } from '../media/infrastructure/httpMediaGateway'
import type { MediaGateway } from '../media/application/media'

const INVALID_TIME_MESSAGE = 'Thời gian không hợp lệ. Dùng dạng giây, mm:ss hoặc h:mm:ss (vd 01:23.500).'

export const Phase = {
  Idle: 'idle',
  Loading: 'loading',
  Ready: 'ready',
} as const
export type Phase = (typeof Phase)[keyof typeof Phase]

function rangeErrorCode(range: ClipRange, durationMs: number): MediaErrorCode | null {
  const error = validateRange(range, durationMs)
  if (error === null) return null
  return error === 'too_long' ? 'range_too_long' : 'invalid_range'
}

export function useMediaCutter(gateway: MediaGateway = createHttpMediaGateway(MEDIA_API_BASE)) {
  const url = ref('')
  const info = ref<MediaInfo | null>(null)
  const format = ref<OutputFormat>(OutputFormat.Audio)
  const range = ref<ClipRange>({ startMs: 0, endMs: 0 })
  const startText = ref('')
  const endText = ref('')
  const startError = ref<string | null>(null)
  const endError = ref<string | null>(null)
  const loading = ref(false)
  const exporting = ref(false)
  const previewing = ref(false)
  const errorMessage = ref<string | null>(null)
  const previewUrl = ref<string | null>(null)

  const phase = computed<Phase>(() => {
    if (loading.value) return Phase.Loading
    return info.value === null ? Phase.Idle : Phase.Ready
  })
  const durationMs = computed(() => info.value?.durationMs ?? 0)
  const clipLengthMs = computed(() => range.value.endMs - range.value.startMs)
  const rangeCode = computed(() => (info.value === null ? null : rangeErrorCode(range.value, durationMs.value)))
  const rangeMessage = computed(() => (rangeCode.value === null ? null : describeError(rangeCode.value)))
  const hasInputError = computed(() => startError.value !== null || endError.value !== null)
  const canExport = computed(
    () =>
      info.value !== null &&
      rangeCode.value === null &&
      !hasInputError.value &&
      !exporting.value &&
      !previewing.value,
  )
  const isYoutube = computed(() => info.value?.videoId != null)

  function revokePreview(): void {
    if (previewUrl.value !== null) URL.revokeObjectURL(previewUrl.value)
    previewUrl.value = null
  }

  function syncTexts(): void {
    startText.value = formatTimestamp(range.value.startMs)
    endText.value = formatTimestamp(range.value.endMs)
    startError.value = null
    endError.value = null
  }

  function setRange(next: ClipRange): void {
    range.value = next
    syncTexts()
  }

  watch(range, revokePreview)
  watch(format, revokePreview)

  function reset(): void {
    revokePreview()
    url.value = ''
    info.value = null
    format.value = OutputFormat.Audio
    range.value = { startMs: 0, endMs: 0 }
    startText.value = ''
    endText.value = ''
    startError.value = null
    endError.value = null
    loading.value = false
    exporting.value = false
    previewing.value = false
    errorMessage.value = null
  }

  async function load(): Promise<void> {
    errorMessage.value = null
    loading.value = true
    const result = await loadMedia(gateway, url.value)
    loading.value = false
    if (!result.ok) {
      errorMessage.value = describeError(result.error)
      return
    }
    revokePreview()
    info.value = result.value
    setRange(clampRange({ startMs: 0, endMs: result.value.durationMs }, result.value.durationMs))
  }

  function moveTo(handle: ClipHandle, valueMs: number): void {
    setRange(moveHandle(range.value, handle, valueMs, durationMs.value))
  }

  function commitText(handle: ClipHandle): void {
    const text = handle === 'start' ? startText.value : endText.value
    const parsed = parseTimestamp(text)
    const target = handle === 'start' ? startError : endError
    if (parsed === null) {
      target.value = INVALID_TIME_MESSAGE
      return
    }
    const candidate: ClipRange =
      handle === 'start' ? { startMs: parsed, endMs: range.value.endMs } : { startMs: range.value.startMs, endMs: parsed }
    const code = rangeErrorCode(candidate, durationMs.value)
    if (code !== null) {
      target.value = describeError(code)
      return
    }
    setRange(candidate)
  }

  async function runExport(): Promise<ExportedFile | null> {
    if (info.value === null) return null
    errorMessage.value = null
    const result = await exportClip(gateway, {
      url: url.value,
      format: format.value,
      range: range.value,
      durationMs: durationMs.value,
    })
    if (!result.ok) {
      errorMessage.value = describeError(result.error)
      return null
    }
    return result.value
  }

  async function preview(): Promise<void> {
    if (!canExport.value) return
    previewing.value = true
    const file = await runExport()
    previewing.value = false
    if (file === null) return
    revokePreview()
    previewUrl.value = URL.createObjectURL(file.blob)
  }

  function triggerDownload(file: ExportedFile): void {
    const objectUrl = URL.createObjectURL(file.blob)
    const link = document.createElement('a')
    link.href = objectUrl
    link.download = file.fileName
    document.body.appendChild(link)
    link.click()
    link.remove()
    URL.revokeObjectURL(objectUrl)
  }

  async function exportAndDownload(): Promise<void> {
    if (!canExport.value) return
    exporting.value = true
    const file = await runExport()
    exporting.value = false
    if (file === null) return
    triggerDownload(file)
    reset()
  }

  // Only register the hook inside a component; the composable can also run outside setup() (e.g. in tests).
  if (getCurrentInstance() !== null) onBeforeUnmount(revokePreview)

  return {
    url, info, format, range, startText, endText, startError, endError, errorMessage, previewUrl,
    phase, durationMs, clipLengthMs, rangeMessage, canExport, isYoutube, loading, exporting, previewing,
    load, moveTo, commitText, preview, exportAndDownload, reset,
  }
}
