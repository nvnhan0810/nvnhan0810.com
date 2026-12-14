const MS_PER_SECOND = 1000
const SECONDS_PER_MINUTE = 60
const MINUTES_PER_HOUR = 60
const MS_PER_MINUTE = SECONDS_PER_MINUTE * MS_PER_SECOND
const MS_PER_HOUR = MINUTES_PER_HOUR * MS_PER_MINUTE
const MS_DIGITS = 3
const MAX_PARTS = 3

const SECONDS_PATTERN = /^\d+(?:\.\d{1,3})?$/
const INTEGER_PATTERN = /^\d+$/

function parseSeconds(part: string): number | null {
  if (!SECONDS_PATTERN.test(part)) return null
  const [whole, fraction = ''] = part.split('.')
  const ms = fraction === '' ? 0 : Number(fraction.padEnd(MS_DIGITS, '0'))
  return Number(whole) * MS_PER_SECOND + ms
}

function parseInteger(part: string): number | null {
  return INTEGER_PATTERN.test(part) ? Number(part) : null
}

/** Parses `ss[.mmm]`, `mm:ss[.mmm]` or `h:mm:ss[.mmm]` into milliseconds. */
export function parseTimestamp(input: string): number | null {
  const text = input.trim()
  if (text === '') return null
  const parts = text.split(':')
  if (parts.length > MAX_PARTS) return null

  const lastPart = parts[parts.length - 1] ?? ''
  const seconds = parseSeconds(lastPart)
  if (seconds === null) return null
  if (parts.length === 1) return seconds
  if (seconds >= SECONDS_PER_MINUTE * MS_PER_SECOND) return null

  const minutesText = parts[parts.length - 2] ?? ''
  const minutes = parseInteger(minutesText)
  if (minutes === null) return null

  if (parts.length === 2) return minutes * MS_PER_MINUTE + seconds
  if (minutes >= MINUTES_PER_HOUR) return null

  const hours = parseInteger(parts[0] ?? '')
  if (hours === null) return null
  return hours * MS_PER_HOUR + minutes * MS_PER_MINUTE + seconds
}

function pad(value: number, width: number): string {
  return String(value).padStart(width, '0')
}

/** Formats milliseconds as `mm:ss.mmm`, or `h:mm:ss.mmm` from one hour up. */
export function formatTimestamp(ms: number): string {
  const total = Math.max(0, Math.floor(ms))
  const hours = Math.floor(total / MS_PER_HOUR)
  const minutes = Math.floor((total % MS_PER_HOUR) / MS_PER_MINUTE)
  const seconds = Math.floor((total % MS_PER_MINUTE) / MS_PER_SECOND)
  const millis = total % MS_PER_SECOND
  const tail = `${pad(seconds, 2)}.${pad(millis, MS_DIGITS)}`
  if (hours > 0) return `${hours}:${pad(minutes, 2)}:${tail}`
  return `${pad(minutes, 2)}:${tail}`
}
