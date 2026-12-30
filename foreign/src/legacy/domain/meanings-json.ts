import {
  classificationFields,
  INVALID_TOPIC,
  INVALID_WORD_LEVEL,
  isTopic,
  isWordLevel,
  TOPICS,
  WORD_LEVELS,
  type Topic,
  type WordLevel,
} from '../../modules/foreign/domain/topics'

export type Meaning = {
  part_of_speech: string | null
  definition: string
  definition_vi?: string
  example_translations?: Record<string, string>
  examples: string[]
  synonyms: string[]
  antonyms: string[]
}

export type PhraseEntry = DictionaryLookupResult & { meanings: Meaning[] }

export type DictionaryLookupResult = {
  phrases?: PhraseEntry[]
  word: string
  topic?: Topic
  level?: WordLevel
  phonetic?: string | null
  audio_url?: string | null
  example_translations?: Record<string, string>
  examples?: string[]
  meanings?: MeaningLike[]
  synonyms?: string[]
  antonyms?: string[]
  source?: string | null
  curated?: boolean
}

/** Loose meaning shape from API / Inertia props before normalization. */
export type MeaningLike = {
  part_of_speech?: string | null
  definition?: string | null
  example_translations?: Record<string, string>
  definition_vi?: string | null
  example?: string | null
  examples?: unknown
  synonyms?: unknown
  antonyms?: unknown
}

/**
 * Normalize AI/clipboard JSON into meanings for save.
 * Accepts a raw array, { meanings: [...] }, or markdown-fenced JSON.
 */
export function parseMeaningsJson(raw: string): Meaning[] {
  const trimmed = stripMarkdownFences(raw.trim())
  if (trimmed === '') {
    throw new Error('JSON is empty.')
  }

  let decoded: unknown
  try {
    decoded = JSON.parse(trimmed) as unknown
  } catch {
    throw new Error('Invalid JSON.')
  }

  let items: unknown[]
  if (Array.isArray(decoded)) {
    items = decoded
  } else if (
    decoded !== null &&
    typeof decoded === 'object' &&
    Array.isArray((decoded as { meanings?: unknown }).meanings)
  ) {
    items = (decoded as { meanings: unknown[] }).meanings
  } else {
    throw new Error('JSON must be a meanings array or { "meanings": [...] }.')
  }

  const meanings: Meaning[] = []
  for (const item of items) {
    if (item === null || typeof item !== 'object') {
      continue
    }
    const row = item as Record<string, unknown>
    const definition =
      typeof row.definition === 'string' ? row.definition.trim() : ''
    if (definition === '') {
      continue
    }

    const examples = stringList(row.examples)
    if (
      examples.length === 0 &&
      typeof row.example === 'string' &&
      row.example.trim() !== ''
    ) {
      examples.push(row.example.trim())
    }

    const pos =
      typeof row.part_of_speech === 'string' && row.part_of_speech.trim() !== ''
        ? row.part_of_speech.trim()
        : null

    meanings.push({
      part_of_speech: pos,
      definition,
      ...(typeof row.definition_vi === 'string'
        ? { definition_vi: row.definition_vi.trim() }
        : {}),
      ...(row.example_translations !== undefined
        ? { example_translations: translationMap(row.example_translations) }
        : {}),
      examples,
      synonyms: stringList(row.synonyms),
      antonyms: stringList(row.antonyms),
    })
  }

  if (meanings.length === 0) {
    throw new Error('Need at least one meaning with a definition.')
  }

  return meanings
}

export function meaningsToPrettyJson(meanings: readonly MeaningLike[]): string {
  const payload = meanings.map((m) => {
    const fromExamples = stringList(m.examples)
    const examples =
      fromExamples.length > 0
        ? fromExamples
        : typeof m.example === 'string' && m.example.trim() !== ''
          ? [m.example.trim()]
          : []

    return {
      part_of_speech:
        typeof m.part_of_speech === 'string' && m.part_of_speech.trim() !== ''
          ? m.part_of_speech.trim()
          : null,
      definition: typeof m.definition === 'string' ? m.definition : '',
      ...(typeof m.definition_vi === 'string'
        ? { definition_vi: m.definition_vi.trim() }
        : {}),
      ...(m.example_translations !== undefined
        ? {
            example_translations: normalizeExampleTranslations(
              m.example_translations,
            ),
          }
        : {}),
      examples,
      synonyms: stringList(m.synonyms),
      antonyms: stringList(m.antonyms),
    }
  })

  return JSON.stringify(payload, null, 2)
}

export function entryToPrettyJson(
  entry: DictionaryLookupResult,
  meanings: readonly MeaningLike[],
): string {
  return JSON.stringify(
    {
      ...classificationFields(entry.topic, entry.level),
      phonetic: entry.phonetic ?? '',
      audio_url: entry.audio_url ?? '',
      examples: entry.examples ?? [],
      ...(entry.example_translations !== undefined
        ? {
            example_translations: normalizeExampleTranslations(
              entry.example_translations,
            ),
          }
        : {}),
      synonyms: entry.synonyms ?? [],
      antonyms: entry.antonyms ?? [],
      meanings: JSON.parse(meaningsToPrettyJson(meanings)),
      phrases: (entry.phrases ?? []).map(
        ({ word, meanings, topic, level, ...metadata }) => ({
          word,
          ...metadata,
          ...classificationFields(topic, level),
          ...(metadata.example_translations !== undefined
            ? {
                example_translations: normalizeExampleTranslations(
                  metadata.example_translations,
                ),
              }
            : {}),
          meanings: JSON.parse(meaningsToPrettyJson(meanings)),
        }),
      ),
    },
    null,
    2,
  )
}

/** Legacy arrays update meanings only; omitted entry fields preserve existing values. */
export function parseEntryJson(
  raw: string,
): Partial<DictionaryLookupResult> & { meanings: Meaning[] } {
  const meanings = parseMeaningsJson(raw)
  const decoded = JSON.parse(stripMarkdownFences(raw.trim()))
  if (Array.isArray(decoded)) return { meanings }
  const { topic, level }: { topic?: unknown; level?: unknown } = decoded
  if (topic != null && !isTopic(topic)) throw new Error(INVALID_TOPIC)
  if (level != null && !isWordLevel(level)) throw new Error(INVALID_WORD_LEVEL)
  const result: Partial<DictionaryLookupResult> & { meanings: Meaning[] } = {
    meanings,
    ...classificationFields(topic, level),
  }
  for (const key of ['phonetic', 'audio_url'] as const) {
    if (!(key in decoded)) continue
    if (decoded[key] !== null && typeof decoded[key] !== 'string')
      throw new Error(`${key} must be a string or null.`)
    result[key] = decoded[key]?.trim() ?? ''
  }
  if (result.audio_url) {
    let url: URL
    try {
      url = new URL(result.audio_url)
    } catch {
      throw new Error('audio_url must be an HTTPS URL or empty.')
    }
    if (url.protocol !== 'https:' || url.username || url.password)
      throw new Error('audio_url must be an HTTPS URL or empty.')
  }
  for (const key of ['examples', 'synonyms', 'antonyms'] as const) {
    if (!(key in decoded)) continue
    if (
      !Array.isArray(decoded[key]) ||
      decoded[key].some((v: unknown) => typeof v !== 'string')
    )
      throw new Error(`${key} must be an array of strings.`)
    result[key] = stringList(decoded[key])
  }
  if ('example_translations' in decoded)
    result.example_translations = translationMap(decoded.example_translations)
  if ('phrases' in decoded) {
    if (!Array.isArray(decoded.phrases) || decoded.phrases.length > 100)
      throw new Error('phrases must be an array with at most 100 entries.')
    const seen = new Set<string>()
    result.phrases = decoded.phrases.map((phrase: unknown): PhraseEntry => {
      if (!phrase || typeof phrase !== 'object')
        throw new Error('Invalid phrase.')
      const row = phrase as Record<string, unknown>
      const word =
        typeof row.word === 'string' ? row.word.trim().toLowerCase() : ''
      if (!word || word.length > 100 || !/^[a-z '\-]+$/.test(word))
        throw new Error('Each phrase needs a valid English word field.')
      if (seen.has(word)) throw new Error('Duplicate phrase.')
      seen.add(word)
      if ('phrases' in row) throw new Error('Nested phrases are not supported.')
      return { ...parseEntryJson(JSON.stringify(row)), word }
    })
  }
  return result
}

export function buildMeaningsAiPrompt(
  word: string,
  currentMeanings: readonly MeaningLike[] = [],
  entry: Partial<DictionaryLookupResult> = {},
  kind: 'word' | 'phrase' = word.trim().split(/\s+/).length > 1
    ? 'phrase'
    : 'word',
): string {
  const isPhrase = kind === 'phrase'
  const schema = isPhrase
    ? `{
  "topic": "people",
  "level": "medium",
  "phonetic": "",
  "audio_url": "",
  "examples": ["We broke the ice by introducing ourselves."],
  "example_translations": {"We broke the ice by introducing ourselves.": "Chúng tôi làm quen bằng cách tự giới thiệu."},
  "synonyms": [],
  "antonyms": [],
  "phrases": [],
  "meanings": [{
    "part_of_speech": "idiom",
    "definition": "To make people feel more relaxed when meeting or starting a conversation",
    "definition_vi": "Làm cho mọi người cảm thấy thoải mái hơn khi mới gặp hoặc bắt đầu trò chuyện.",
    "examples": ["Her joke helped break the ice."],
    "example_translations": {"Her joke helped break the ice.": "Câu đùa của cô ấy giúp mọi người bớt ngại ngùng."},
    "synonyms": [],
    "antonyms": []
  }]
}`
    : `{
  "topic": "people",
  "level": "easy",
  "phonetic": "/ˈhæpi/",
  "audio_url": "",
  "examples": ["She looks happy today."],
  "example_translations": {"She looks happy today.": "Hôm nay cô ấy trông vui vẻ."},
  "synonyms": ["joyful"],
  "antonyms": ["sad"],
  "phrases": [{"word":"look forward to","topic":"people","level":"medium","meanings":[{"part_of_speech":"phrasal verb","definition":"To feel pleased about a future event","definition_vi":"Cảm thấy vui và mong chờ một sự kiện sắp diễn ra.","examples":["I look forward to seeing you."],"example_translations":{"I look forward to seeing you.":"Tôi mong được gặp bạn."},"synonyms":[],"antonyms":[]}]}],
  "meanings": [{
    "part_of_speech": "adjective",
    "definition": "Feeling or showing pleasure",
    "definition_vi": "Cảm thấy hoặc thể hiện niềm vui, sự hài lòng.",
    "examples": ["I am happy to help."],
    "example_translations": {"I am happy to help.": "Tôi rất vui được giúp đỡ."},
    "synonyms": ["glad"],
    "antonyms": ["unhappy"]
  }]
}`
  return `You are helping curate ${isPhrase ? 'a standalone English phrase / idiom / sentence' : 'an English dictionary entry'} for FLC.
Word / phrase: ${word.trim() || '{WORD}'}
Current dictionary JSON (preserve valid information and improve missing details):
${entryToPrettyJson({ ...entry, word }, currentMeanings)}

Return ONLY a valid JSON object, without markdown or commentary, using this schema:
${schema}
Rules:
${
  kind === 'word'
    ? '- Suggest useful related phrases, phrasal verbs, idioms and clause patterns in phrases. Each needs word and meanings with definitions and examples. Preserve useful existing phrases. Use [] if none are relevant.'
    : '- This is a standalone phrase / idiom / sentence saved independently. Describe only this phrase and return phrases: []; do not suggest or change other words or phrases. Do not create or save a word entry, choose a parent word, or attach this expression to any specific word. Put the explanation of the complete expression directly in top-level meanings, never inside phrases.'
}
- Describe the requested ${isPhrase ? 'expression, not the example idiom' : 'word, not the example word'} in the schema.
- Choose exactly one topic (${TOPICS.join(', ')}) and one level (${WORD_LEVELS.join(', ')}) for the main entry and for each related phrase.
- phonetic is IPA for the whole ${isPhrase ? 'expression' : 'word'}. Use an empty string if unknown.
- audio_url is a verified HTTPS pronunciation audio URL. Preserve a valid existing URL; never invent a URL. Use an empty string if unavailable.
- Top-level examples, synonyms, and antonyms apply to the whole ${isPhrase ? 'expression' : 'word'}. Sense-specific examples and related words belong inside meanings.
- All examples, synonyms, and antonyms MUST be arrays of strings; use [] when empty.
- Include at least one meaning with a non-empty definition and all distinct useful senses without duplication.
- For EVERY meaning, including each related phrase meaning, provide definition in English and definition_vi in natural Vietnamese. Explain exactly the same sense, including its usage or nuance when helpful; never merge distinct senses or put a word-wide translation at the top level.
- For EVERY English example, provide its natural Vietnamese translation in example_translations, an object mapping the exact English sentence to its Vietnamese translation at the same level as examples (entry, each meaning, and related phrases). Translate according to that specific sense. Preserve examples as English strings.
- Keep examples, synonyms, antonyms, and part_of_speech in English. Use IPA for phonetic.
- Use examples (plural), never example. Do not add extra keys.`
}

export async function copyTextToClipboard(text: string): Promise<void> {
  if (navigator.clipboard?.writeText) {
    await navigator.clipboard.writeText(text)
    return
  }

  const area = document.createElement('textarea')
  area.value = text
  area.setAttribute('readonly', '')
  area.style.position = 'fixed'
  area.style.left = '-9999px'
  document.body.appendChild(area)
  area.select()
  document.execCommand('copy')
  document.body.removeChild(area)
}

function stripMarkdownFences(text: string): string {
  const fenced = text.match(/^```(?:json)?\s*([\s\S]*?)\s*```$/i)
  const body = fenced?.[1]
  if (typeof body === 'string') {
    return body.trim()
  }
  return text
}

function stringList(value: unknown): string[] {
  if (!Array.isArray(value)) {
    return []
  }
  const out: string[] = []
  for (const item of value) {
    if (typeof item !== 'string') {
      continue
    }
    const trimmed = item.trim()
    if (trimmed !== '') {
      out.push(trimmed)
    }
  }
  return out
}

function translationMap(value: unknown): Record<string, string> {
  if (!value || typeof value !== 'object' || Array.isArray(value))
    throw new Error(
      'example_translations must map English sentences to Vietnamese strings.',
    )
  const entries = Object.entries(value)
  if (entries.some(([, translation]) => typeof translation !== 'string'))
    throw new Error('example_translations values must be strings.')
  return Object.fromEntries(
    entries.map(([text, translation]) => [
      text.trim(),
      (translation as string).trim(),
    ]),
  )
}

/** API and cached data may contain null or legacy empty arrays for this field. */
function normalizeExampleTranslations(value: unknown): Record<string, string> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {}
  return Object.fromEntries(
    Object.entries(value)
      .filter(
        (entry): entry is [string, string] => typeof entry[1] === 'string',
      )
      .map(([text, translation]) => [text.trim(), translation.trim()]),
  )
}
