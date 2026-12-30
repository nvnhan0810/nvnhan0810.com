import { describe, expect, it } from 'vitest'
import {
  buildMeaningsAiPrompt,
  entryToPrettyJson,
  parseEntryJson,
} from '../../../legacy/domain/meanings-json'

const topics = [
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
]
const levels = ['easy', 'medium', 'hard']
const meanings = [
  {
    definition: 'To reserve in advance.',
    part_of_speech: 'verb',
    examples: [],
    synonyms: [],
    antonyms: [],
  },
]
const phrase = { word: 'book a room', meanings }
const entry = { word: 'book', meanings, phrases: [phrase] }
const wordClassification = { topic: 'education', level: 'easy' } as const
const phraseClassification = { topic: 'travel', level: 'medium' } as const

describe('entry topic and level JSON', () => {
  it.each(['word', 'phrase'] as const)(
    'lists classification fields and allowed values in the %s prompt',
    (kind) => {
      const prompt = buildMeaningsAiPrompt(
        kind === 'word' ? entry.word : phrase.word,
        meanings,
        {},
        kind,
      )
      expect(prompt).toMatch(/\btopic\b/)
      expect(prompt).toMatch(/\blevel\b/)
      for (const value of [...topics, ...levels]) {
        expect(prompt).toMatch(new RegExp(`\\b${value}\\b`))
      }
    },
  )

  it('keeps independent classification on the entry and its related phrase', () => {
    const parsed = parseEntryJson(
      JSON.stringify({
        ...entry,
        ...wordClassification,
        phrases: [{ ...phrase, ...phraseClassification }],
      }),
    )
    expect(parsed).toMatchObject({
      ...wordClassification,
      phrases: [{ ...phrase, ...phraseClassification }],
    })
  })

  it.each([{}, { topic: null, level: null }])(
    'omits absent or null classification keys (%j)',
    (fields) => {
      const parsed = parseEntryJson(
        JSON.stringify({
          ...entry,
          ...fields,
          phrases: [{ ...phrase, ...fields }],
        }),
      )
      expect(parsed.phrases).toHaveLength(1)
      for (const target of [parsed, parsed.phrases?.[0]]) {
        expect(target).not.toHaveProperty('topic')
        expect(target).not.toHaveProperty('level')
      }
    },
  )

  it.each([
    { fields: { topic: 'unknown-topic' }, error: /^topic must be one of:/ },
    {
      fields: { level: 'impossible' },
      error: /^level must be one of: easy, medium, hard$/,
    },
  ])(
    'rejects invalid classification at either depth ($fields)',
    ({ fields, error }) => {
      expect(() =>
        parseEntryJson(JSON.stringify({ ...entry, ...fields })),
      ).toThrow(error)
      expect(() =>
        parseEntryJson(
          JSON.stringify({
            ...entry,
            phrases: [{ ...phrase, ...fields }],
          }),
        ),
      ).toThrow(error)
    },
  )

  it('round trips both classification fields at both depths', () => {
    const classified = {
      ...entry,
      ...wordClassification,
      phrases: [{ ...phrase, ...phraseClassification }],
    }
    expect(
      parseEntryJson(entryToPrettyJson(classified, meanings)),
    ).toMatchObject({
      ...wordClassification,
      phrases: [{ ...phrase, ...phraseClassification }],
    })
  })

  it('omits classification keys from pretty JSON for unclassified entries and phrases', () => {
    const payload: unknown = JSON.parse(entryToPrettyJson(entry, meanings))
    expect(payload).toHaveProperty('phrases.0.word', phrase.word)
    for (const key of [
      'topic',
      'level',
      'phrases.0.topic',
      'phrases.0.level',
    ]) {
      expect(payload).not.toHaveProperty(key)
    }
  })
})
