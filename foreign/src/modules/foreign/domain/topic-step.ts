import type { Reveal } from '../../../legacy/domain/models'

export const PASS_SCORE = 80

export interface Sense {
  partOfSpeech: string
  definition: string
  example: string
  translation: string
}

/** Meanings of a card, Vietnamese definition first and English as fallback. */
export function sensesOf(reveal: Reveal): Sense[] {
  const meanings = reveal.meanings?.length
    ? reveal.meanings
    : [
        {
          definition: reveal.definition ?? '',
          part_of_speech: reveal.part_of_speech ?? null,
        },
      ]
  return meanings.map((meaning) => {
    const example =
      [meaning.example, ...(meaning.examples ?? [])].find((value) =>
        value?.trim(),
      ) ?? ''
    return {
      partOfSpeech: meaning.part_of_speech ?? '',
      definition: meaning.definition_vi?.trim() || meaning.definition,
      example,
      translation: meaning.example_translations?.[example] ?? '',
    }
  })
}
