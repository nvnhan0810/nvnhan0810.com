export const TOPICS = [
  'daily-life',
  'food',
  'travel',
  'work',
  'technology',
  'education',
  'health',
  'nature',
  'people',
  'entertainment',
  'society',
  'other',
] as const

export const WORD_LEVELS = ['easy', 'medium', 'hard'] as const

export type Topic = (typeof TOPICS)[number]
export type WordLevel = (typeof WORD_LEVELS)[number]

export const TOPIC_LABELS: Readonly<Record<Topic, string>> = {
  'daily-life': 'Daily Life',
  food: 'Food',
  travel: 'Travel',
  work: 'Work',
  technology: 'Technology',
  education: 'Education',
  health: 'Health',
  nature: 'Nature',
  people: 'People',
  entertainment: 'Entertainment',
  society: 'Society',
  other: 'Other',
}

export const WORD_LEVEL_LABELS: Readonly<Record<WordLevel, string>> = {
  easy: 'Easy',
  medium: 'Medium',
  hard: 'Hard',
}

export const INVALID_TOPIC = `topic must be one of: ${TOPICS.join(', ')}`
export const INVALID_WORD_LEVEL = `level must be one of: ${WORD_LEVELS.join(', ')}`

export function isTopic(value: unknown): value is Topic {
  return TOPICS.some((topic) => topic === value)
}

export function isWordLevel(value: unknown): value is WordLevel {
  return WORD_LEVELS.some((level) => level === value)
}

export function classificationFields(
  topic: unknown,
  level: unknown,
): {
  topic?: Topic
  level?: WordLevel
} {
  return {
    ...(isTopic(topic) ? { topic } : {}),
    ...(isWordLevel(level) ? { level } : {}),
  }
}
