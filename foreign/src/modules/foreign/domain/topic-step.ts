import type { Reveal } from '../../../legacy/domain/models'

export const PASS_SCORE = 80

export interface Sense {
  partOfSpeech: string
  definition: string
  example: string
  translation: string
}

/** Use the same first sense as the step quiz, preferring Vietnamese. */
export function senseOf(reveal: Reveal): Sense {
  const meaning = reveal.meanings?.[0]
  const example =
    [meaning?.example, ...(meaning?.examples ?? [])].find((value) =>
      value?.trim(),
    ) ?? ''
  return {
    partOfSpeech: meaning?.part_of_speech ?? reveal.part_of_speech ?? '',
    definition:
      meaning?.definition_vi?.trim() ||
      meaning?.definition?.trim() ||
      reveal.definition?.trim() ||
      '',
    example,
    translation: meaning?.example_translations?.[example] ?? '',
  }
}
