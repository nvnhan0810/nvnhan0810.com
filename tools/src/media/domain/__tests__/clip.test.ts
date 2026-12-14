import { describe, expect, it } from 'vitest'
import { MAX_CLIP_MS, clampRange, moveHandle, validateRange } from '../clip'

const DURATION = 1_200_000

describe('validateRange', () => {
  it('accepts a valid range', () => {
    expect(validateRange({ startMs: 1000, endMs: 5000 }, DURATION)).toBeNull()
  })
  it('rejects negative start', () => {
    expect(validateRange({ startMs: -1, endMs: 5000 }, DURATION)).toBe('start_negative')
  })
  it('rejects end not after start', () => {
    expect(validateRange({ startMs: 5000, endMs: 5000 }, DURATION)).toBe('end_not_after_start')
    expect(validateRange({ startMs: 6000, endMs: 5000 }, DURATION)).toBe('end_not_after_start')
  })
  it('rejects end beyond duration', () => {
    expect(validateRange({ startMs: 0, endMs: 5001 }, 5000)).toBe('end_exceeds_duration')
  })
  it('rejects too long clips', () => {
    expect(validateRange({ startMs: 0, endMs: MAX_CLIP_MS + 1 }, DURATION)).toBe('too_long')
  })
  it('accepts exactly the max length', () => {
    expect(validateRange({ startMs: 0, endMs: MAX_CLIP_MS }, DURATION)).toBeNull()
  })
})

describe('clampRange', () => {
  it('pulls out-of-bounds values into [0, duration]', () => {
    expect(clampRange({ startMs: -500, endMs: 9000 }, 5000)).toEqual({ startMs: 0, endMs: 5000 })
  })
  it('resets inverted range to [0, min(duration, max)]', () => {
    expect(clampRange({ startMs: 4000, endMs: 1000 }, DURATION)).toEqual({ startMs: 0, endMs: MAX_CLIP_MS })
    expect(clampRange({ startMs: 4000, endMs: 1000 }, 5000)).toEqual({ startMs: 0, endMs: 5000 })
  })
})

describe('moveHandle', () => {
  const range = { startMs: 10_000, endMs: 20_000 }
  it('stops start 100ms before end', () => {
    expect(moveHandle(range, 'start', 30_000, DURATION)).toEqual({ startMs: 19_900, endMs: 20_000 })
  })
  it('stops end 100ms after start', () => {
    expect(moveHandle(range, 'end', 0, DURATION)).toEqual({ startMs: 10_000, endMs: 10_100 })
  })
  it('does not leave [0, duration]', () => {
    expect(moveHandle(range, 'start', -5000, DURATION).startMs).toBe(0)
    expect(moveHandle(range, 'end', DURATION + 5000, 25_000).endMs).toBe(25_000)
  })
  it('limits the clip to the max length', () => {
    expect(moveHandle(range, 'end', 900_000, DURATION)).toEqual({ startMs: 10_000, endMs: 10_000 + MAX_CLIP_MS })
    expect(moveHandle(range, 'start', 0, DURATION).endMs - 0).toBeLessThanOrEqual(MAX_CLIP_MS)
  })
})
