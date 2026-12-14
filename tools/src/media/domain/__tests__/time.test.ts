import { describe, expect, it } from 'vitest'
import { formatTimestamp, parseTimestamp } from '../time'

describe('parseTimestamp', () => {
  const valid: Array<[string, number]> = [
    ['90', 90000],
    ['1.5', 1500],
    ['1:30', 90000],
    ['01:30.250', 90250],
    ['1:02:03', 3723000],
    ['1:02:03.5', 3723500],
  ]
  it.each(valid)('parses %s', (input, expected) => {
    expect(parseTimestamp(input)).toBe(expected)
  })

  const invalid = ['', 'abc', '-5', '1:60', '1:2:3:4', '1::2']
  it.each(invalid)('returns null for %j', (input) => {
    expect(parseTimestamp(input)).toBeNull()
  })
})

describe('formatTimestamp', () => {
  it('formats zero', () => expect(formatTimestamp(0)).toBe('00:00.000'))
  it('formats minutes', () => expect(formatTimestamp(90250)).toBe('01:30.250'))
  it('formats hours', () => expect(formatTimestamp(3723500)).toBe('1:02:03.500'))
})
