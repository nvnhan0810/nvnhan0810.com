export const MAX_CLIP_MS = 600_000
export const MIN_CLIP_MS = 100

export interface ClipRange {
  startMs: number
  endMs: number
}

export type ClipRangeError =
  | 'start_negative'
  | 'end_not_after_start'
  | 'end_exceeds_duration'
  | 'too_long'

export type ClipHandle = 'start' | 'end'

export function validateRange(range: ClipRange, durationMs: number): ClipRangeError | null {
  if (range.startMs < 0) return 'start_negative'
  if (range.endMs <= range.startMs) return 'end_not_after_start'
  if (range.endMs > durationMs) return 'end_exceeds_duration'
  if (range.endMs - range.startMs > MAX_CLIP_MS) return 'too_long'
  return null
}

function defaultRange(durationMs: number): ClipRange {
  return { startMs: 0, endMs: Math.min(durationMs, MAX_CLIP_MS) }
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max)
}

export function clampRange(range: ClipRange, durationMs: number): ClipRange {
  if (!Number.isFinite(range.startMs) || !Number.isFinite(range.endMs) || durationMs <= 0) {
    return defaultRange(durationMs)
  }
  const startMs = clamp(range.startMs, 0, durationMs)
  const endMs = clamp(range.endMs, 0, durationMs)
  if (endMs <= startMs) return defaultRange(durationMs)
  const clamped = { startMs, endMs }
  if (validateRange(clamped, durationMs) !== null) return defaultRange(durationMs)
  return clamped
}

export function moveHandle(
  range: ClipRange,
  handle: ClipHandle,
  valueMs: number,
  durationMs: number,
): ClipRange {
  if (handle === 'start') {
    const min = Math.max(0, range.endMs - MAX_CLIP_MS)
    const max = Math.max(min, range.endMs - MIN_CLIP_MS)
    return { startMs: clamp(valueMs, min, max), endMs: range.endMs }
  }
  const min = range.startMs + MIN_CLIP_MS
  const max = Math.max(min, Math.min(durationMs, range.startMs + MAX_CLIP_MS))
  return { startMs: range.startMs, endMs: clamp(valueMs, min, max) }
}
