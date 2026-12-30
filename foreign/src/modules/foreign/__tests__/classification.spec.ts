import { describe, expect, it } from 'vitest'
import {
  buildClassificationPrompt,
  parseClassificationJson,
} from '../domain/classification'

const word = { kind: 'word' as const, id: 17, word: 'book' }
const phrase = { kind: 'phrase' as const, id: 29, word: 'book' }
const anotherPhrase = { kind: 'phrase' as const, id: 38, word: 'check in' }
const items = [word, phrase, anotherPhrase]
const wordAnswer = {
  kind: word.kind,
  word: '  BOOK ',
  topic: 'education',
  level: 'easy',
}
const phraseAnswer = {
  kind: phrase.kind,
  word: ' Book  ',
  topic: 'travel',
  level: 'medium',
}

describe('bulk classification JSON', () => {
  it('includes all input text and allowed values in the prompt', () => {
    const prompt = buildClassificationPrompt(items)
    for (const value of [
      ...items.map(({ word }) => word),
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
      'easy',
      'medium',
      'hard',
    ]) {
      expect(prompt).toMatch(new RegExp(`\\b${value}\\b`))
    }
  })

  it('matches normalized text by kind in fenced JSON and drops unknown entries', () => {
    const answers = [
      wordAnswer,
      phraseAnswer,
      { ...phraseAnswer, word: 'not in the list' },
      { ...wordAnswer, word: anotherPhrase.word },
    ]
    const fenced = ['```json', JSON.stringify(answers), '```'].join('\n')
    const result = parseClassificationJson(fenced, items)
    expect(result).toHaveLength(2)
    expect(result).toEqual(
      expect.arrayContaining([
        {
          kind: word.kind,
          id: word.id,
          topic: wordAnswer.topic,
          level: wordAnswer.level,
        },
        {
          kind: phrase.kind,
          id: phrase.id,
          topic: phraseAnswer.topic,
          level: phraseAnswer.level,
        },
      ]),
    )
  })

  it.each([
    ['{', /^Invalid JSON$/],
    ['{}', /^Classification must be an array$/],
    [
      JSON.stringify([{ ...wordAnswer, word: 'not in the list' }]),
      /^No matching words found$/,
    ],
    [
      JSON.stringify([{ ...wordAnswer, topic: 'unknown-topic' }]),
      /^topic must be one of:/,
    ],
    [
      JSON.stringify([{ ...wordAnswer, level: 'impossible' }]),
      /^level must be one of: easy, medium, hard$/,
    ],
  ])('rejects %s with the documented error', (json, error) => {
    expect(() => parseClassificationJson(json, items)).toThrow(error)
  })
})
