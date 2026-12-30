import {
  INVALID_TOPIC,
  INVALID_WORD_LEVEL,
  isTopic,
  isWordLevel,
  TOPICS,
  WORD_LEVELS,
  type Topic,
  type WordLevel,
} from './topics'

export type UnclassifiedItem = {
  kind: 'word' | 'phrase'
  id: number
  word: string
}

export type Classification = Pick<UnclassifiedItem, 'kind' | 'id'> & {
  topic: Topic
  level: WordLevel
}

export function buildClassificationPrompt(
  items: readonly UnclassifiedItem[],
): string {
  return `Classify each English word or phrase in the list below for vocabulary study.
Return only a valid JSON array of objects with exactly these fields: "word", "kind", "topic", "level".
Copy "word" and "kind" exactly from the input. Return one object for each item.
Choose exactly one topic: ${TOPICS.join(', ')}.
Choose exactly one level: ${WORD_LEVELS.join(', ')}.

Items:
${JSON.stringify(
  items.map(({ word, kind }) => ({ word, kind })),
  null,
  2,
)}`
}

function normalizeWord(word: string): string {
  return word.trim().toLowerCase()
}

export function parseClassificationJson(
  text: string,
  items: readonly UnclassifiedItem[],
): Classification[] {
  const trimmed = text.trim()
  const body =
    trimmed.match(/^```(?:json)?\s*([\s\S]*?)\s*```$/i)?.[1] ?? trimmed
  let decoded: unknown
  try {
    decoded = JSON.parse(body)
  } catch {
    throw new Error('Invalid JSON')
  }
  if (!Array.isArray(decoded))
    throw new Error('Classification must be an array')

  const classifications = new Map<UnclassifiedItem, Classification>()
  const rows: unknown[] = decoded
  for (const row of rows) {
    if (
      row === null ||
      typeof row !== 'object' ||
      !('word' in row) ||
      typeof row.word !== 'string' ||
      !('kind' in row)
    )
      continue

    const { kind, word } = row
    const normalizedWord = normalizeWord(word)
    const matches = items.filter(
      (item) =>
        item.kind === kind && normalizeWord(item.word) === normalizedWord,
    )
    if (matches.length === 0) continue

    const topic = 'topic' in row ? row.topic : undefined
    const level = 'level' in row ? row.level : undefined
    if (!isTopic(topic)) throw new Error(INVALID_TOPIC)
    if (!isWordLevel(level)) throw new Error(INVALID_WORD_LEVEL)

    for (const item of matches) {
      classifications.set(item, { kind: item.kind, id: item.id, topic, level })
    }
  }

  if (classifications.size === 0) throw new Error('No matching words found')
  return [...classifications.values()]
}
