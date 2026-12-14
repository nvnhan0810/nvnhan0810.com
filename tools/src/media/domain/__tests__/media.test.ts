import { describe, expect, it } from 'vitest'
import { describeError } from '../media'

describe('describeError', () => {
  const codes = ['invalid_url', 'invalid_range', 'range_too_long', 'unsupported_host', 'timeout', 'network', 'unknown'] as const
  it('returns a non-empty, distinct message per code', () => {
    const messages = codes.map((code) => describeError(code))
    messages.forEach((m) => expect(m.length).toBeGreaterThan(0))
    expect(new Set(messages).size).toBe(codes.length)
  })
})
