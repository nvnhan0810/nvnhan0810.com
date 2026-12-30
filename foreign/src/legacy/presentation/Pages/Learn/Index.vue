<script setup lang="ts">
import { Volume2, Search } from 'lucide-vue-next'
import { RoutePath } from '../../../../app/router/paths'
import {
  classificationFields,
  isTopic,
  isWordLevel,
  TOPIC_LABELS,
  WORD_LEVEL_LABELS,
  type Topic,
  type WordLevel,
} from '../../../../modules/foreign/domain/topics'

import { Head, Link, useForm } from '@/application/navigation'
import DictionaryEntry from '@/Components/DictionaryEntry.vue'
import {
  buildMeaningsAiPrompt,
  copyTextToClipboard,
  entryToPrettyJson,
  parseEntryJson,
  parseMeaningsJson,
  type DictionaryLookupResult,
  type Meaning,
  type PhraseEntry,
} from '@/domain/meanings-json'
import {
  clearLookupSession,
  loadLookupSession,
  saveLookupSession,
  type WebLookupSession,
} from '@/infrastructure/lookup-session'
import {
  fetchDictionaryPronounceUrl,
  playPronunciation,
} from '@/infrastructure/pronunciation'
import AppLayout from '@/Layouts/AppLayout.vue'
import { appPath } from '@/path'
import { computed, onMounted, ref, watch } from 'vue'

const MeaningsViewMode = {
  Ui: 'ui',
  Json: 'json',
} as const

type MeaningsViewModeValue =
  (typeof MeaningsViewMode)[keyof typeof MeaningsViewMode]

type SaveMeaningPayload = {
  part_of_speech: string
  definition: string
  definition_vi?: string
  example_translations?: Record<string, string>
  example: string
  examples: string[]
  synonyms: string[]
  antonyms: string[]
}

const props = withDefaults(
  defineProps<{
    entityKind?: 'word' | 'phrase'
    suggestions?: { word: string; kind: 'word' | 'phrase' }[]
    word?: string
    result?: DictionaryLookupResult | null
    saved?: boolean
    savedVocabularyId?: number | string | null
    draft?: boolean
    /** Trimmed `q` from the URL when present (Apple Reader / deep link). */
    queryWord?: string
    /** Optional language pair hint (reserved; not used by dictionary yet). */
    lang?: string | null
    /** Slim WebView sheet: no nav/header, compact actions only. */
    embed?: boolean
  }>(),
  {
    entityKind: 'word',
    suggestions: () => [],
    word: '',
    result: null,
    saved: false,
    savedVocabularyId: null,
    draft: false,
    queryWord: '',
    lang: null,
    embed: false,
  },
)

const searchForm = useForm<{ word: string }>({
  word: props.word || '',
})

const activeResult = ref<DictionaryLookupResult | null>(props.result)
const activeKind = ref<'word' | 'phrase'>(props.entityKind)
watch(
  () => props.entityKind,
  (kind) => {
    activeKind.value = kind
  },
)
const isDraft = ref<boolean>(props.draft)
const isSaved = ref<boolean>(props.saved)
const savedVocabularyId = ref<number | string | null>(props.savedVocabularyId)
const searchInputRef = ref<HTMLInputElement | null>(null)

const meaningsViewMode = ref<MeaningsViewModeValue>(MeaningsViewMode.Ui)
const jsonText = ref<string>('[]')
const savedEntryJson = ref<string | null>(null)
const localMeanings = ref<Meaning[]>([])
const localSynonyms = ref<string[]>([])
const localAntonyms = ref<string[]>([])
const jsonError = ref<string>('')
const copyPromptLabel = ref<string>('Copy prompt')
const copyPromptBusy = ref<boolean>(false)
let persistTimer: ReturnType<typeof setTimeout> | null = null
let skipNextPersist = false
/** Prevents double auto-search if Vue remounts with the same queryWord. */
let lastAutoSearchKey: string | null = null

const saveForm = useForm<{
  word: string
  phonetic: string
  audio_url: string
  example_translations?: Record<string, string>
  examples: string[]
  synonyms: string[]
  antonyms: string[]
  meanings: SaveMeaningPayload[]
  topic: Topic | undefined
  level: WordLevel | undefined
  phrases: PhraseEntry[]
  kind: 'word' | 'phrase'
  embed: boolean
}>({
  word: '',
  phonetic: '',
  audio_url: '',
  example_translations: {} as Record<string, string>,
  examples: [],
  synonyms: [],
  antonyms: [],
  meanings: [],
  topic: undefined,
  level: undefined,
  phrases: [],
  kind: 'word',
  embed: false,
})

const isEmbed = computed((): boolean => props.embed === true)
const saveAction = computed((): string =>
  isEmbed.value ? appPath('/lookup/save') : appPath('/home/lookup/save'),
)

onMounted((): void => {
  // Server already resolved `?q=` into props — do not overlay a stale local session.
  if (props.result || (props.queryWord ?? '').trim() !== '') {
    if ((props.queryWord ?? '').trim() !== '') {
      lastAutoSearchKey = props.queryWord.trim().toLowerCase()
    }
    return
  }
  restoreFromSession()
  queueMicrotask((): void => {
    searchInputRef.value?.focus()
  })
})

watch(
  () => props.word,
  (value: string | undefined): void => {
    if (value) {
      searchForm.word = value
    }
  },
)

/**
 * Inertia client navigations that change `?q=` (same page component) should
 * re-sync results. Server performs the lookup; we only avoid restoring session
 * over a fresh query and skip duplicate work for the same key.
 */
watch(
  () => (props.queryWord ?? '').trim(),
  (queryWord: string): void => {
    if (queryWord === '') {
      return
    }
    const key = queryWord.toLowerCase()
    if (lastAutoSearchKey === key && props.result) {
      return
    }
    lastAutoSearchKey = key
    searchForm.word = props.word || queryWord
  },
)

watch(
  () =>
    [props.result, props.draft, props.saved, props.savedVocabularyId] as const,
  ([result, draft, saved, vocabId]): void => {
    if (!result) {
      return
    }
    isDraft.value = draft
    isSaved.value = saved
    savedVocabularyId.value = vocabId
    syncFromResult(result, draft)
    schedulePersist()
  },
  { immediate: true },
)

watch(
  [
    meaningsViewMode,
    jsonText,
    localMeanings,
    localSynonyms,
    localAntonyms,
    isDraft,
    isSaved,
    savedVocabularyId,
  ],
  (): void => {
    schedulePersist()
  },
  { deep: true },
)

watch(
  () => searchForm.word,
  (): void => {
    schedulePersist()
  },
)

function cleanWords(list: unknown): string[] {
  if (!Array.isArray(list)) {
    return []
  }

  return [
    ...new Set(
      list
        .filter(
          (item): item is string =>
            typeof item === 'string' && item.trim() !== '',
        )
        .map((item) => item.trim()),
    ),
  ]
}

function normalizeMeanings(result: DictionaryLookupResult): Meaning[] {
  return (result.meanings ?? []).map((meaning): Meaning => {
    const examples = cleanWords(meaning.examples)
    if (
      examples.length === 0 &&
      typeof meaning.example === 'string' &&
      meaning.example.trim() !== ''
    ) {
      examples.push(meaning.example.trim())
    }

    const synonyms = cleanWords(meaning.synonyms)
    const antonyms = cleanWords(meaning.antonyms)

    return {
      part_of_speech:
        typeof meaning.part_of_speech === 'string' &&
        meaning.part_of_speech.trim() !== ''
          ? meaning.part_of_speech.trim()
          : null,
      definition:
        typeof meaning.definition === 'string' ? meaning.definition : '',
      ...(typeof meaning.definition_vi === 'string'
        ? { definition_vi: meaning.definition_vi }
        : {}),
      ...(meaning.example_translations !== undefined
        ? { example_translations: meaning.example_translations }
        : {}),
      examples,
      synonyms,
      antonyms,
    }
  })
}

function syncFromResult(
  result: DictionaryLookupResult | null,
  draftFlag: boolean,
): void {
  jsonError.value = ''
  activeResult.value = result
  if (!result) {
    localMeanings.value = []
    localSynonyms.value = []
    localAntonyms.value = []
    jsonText.value = '[]'
    meaningsViewMode.value = MeaningsViewMode.Ui
    savedEntryJson.value = null
    return
  }

  localMeanings.value = normalizeMeanings(result)
  localSynonyms.value = cleanWords(result.synonyms)
  localAntonyms.value = cleanWords(result.antonyms)
  jsonText.value = currentEntryJson()
  savedEntryJson.value = isSaved.value
    ? canonicalEntryJson(jsonText.value)
    : null
  meaningsViewMode.value =
    draftFlag || localMeanings.value.length === 0
      ? MeaningsViewMode.Json
      : MeaningsViewMode.Ui
}

function restoreFromSession(): void {
  const session = loadLookupSession()
  if (!session) {
    return
  }

  skipNextPersist = true
  searchForm.word = session.word
  activeResult.value = session.result
  isDraft.value = session.draft
  isSaved.value = session.saved
  savedVocabularyId.value = session.savedVocabularyId
  localMeanings.value = session.meanings
  localSynonyms.value = session.synonyms
  localAntonyms.value = session.antonyms
  activeKind.value = session.entityKind ?? 'word'
  jsonText.value = session.jsonText || currentEntryJson()
  savedEntryJson.value =
    session.savedEntryJson ??
    (session.saved ? canonicalEntryJson(currentEntryJson()) : null)
  meaningsViewMode.value =
    session.meaningsViewMode === MeaningsViewMode.Json
      ? MeaningsViewMode.Json
      : MeaningsViewMode.Ui
  queueMicrotask((): void => {
    skipNextPersist = false
  })
}

function schedulePersist(): void {
  if (skipNextPersist) {
    return
  }
  if (persistTimer !== null) {
    clearTimeout(persistTimer)
  }
  persistTimer = setTimeout((): void => {
    persistTimer = null
    persistSession()
  }, 200)
}

function persistSession(): void {
  if (!activeResult.value) {
    return
  }

  let meanings = localMeanings.value
  if (meaningsViewMode.value === MeaningsViewMode.Json) {
    try {
      const trimmed = jsonText.value.trim()
      if (trimmed !== '' && trimmed !== '[]') {
        meanings = parseMeaningsJson(jsonText.value)
      }
    } catch {
      // Keep last known meanings while JSON is mid-edit.
    }
  }

  const session: WebLookupSession = {
    entityKind: activeKind.value,
    word: searchForm.word || activeResult.value.word,
    result: {
      ...activeResult.value,
      meanings,
    },
    draft: isDraft.value,
    saved: isSaved.value,
    savedVocabularyId: savedVocabularyId.value,
    meaningsViewMode: meaningsViewMode.value,
    jsonText: jsonText.value,
    savedEntryJson: savedEntryJson.value,
    meanings,
    synonyms: localSynonyms.value,
    antonyms: localAntonyms.value,
    updatedAt: new Date().toISOString(),
  }
  saveLookupSession(session)
}

function submitSearch(): void {
  searchForm
    .transform((data) => ({
      ...data,
      embed: isEmbed.value,
    }))
    .post(RoutePath.lookup)
}

function clearWord(): void {
  lastAutoSearchKey = null
  searchForm.word = ''
  activeResult.value = null
  activeKind.value = 'word'
  isDraft.value = false
  isSaved.value = false
  savedVocabularyId.value = null
  savedEntryJson.value = null
  localMeanings.value = []
  localSynonyms.value = []
  localAntonyms.value = []
  jsonText.value = '[]'
  meaningsViewMode.value = MeaningsViewMode.Ui
  jsonError.value = ''
  clearLookupSession()
  queueMicrotask((): void => {
    searchInputRef.value?.focus()
  })
}

async function pronounce(): Promise<void> {
  const word = activeResult.value?.word || ''
  await playPronunciation({
    word,
    audioUrl: activeResult.value?.audio_url,
    fetchAudioUrl:
      word !== '' ? () => fetchDictionaryPronounceUrl(word) : undefined,
  })
}

function setMeaningsViewMode(mode: MeaningsViewModeValue): void {
  if (mode === meaningsViewMode.value) {
    return
  }
  jsonError.value = ''

  try {
    if (mode === MeaningsViewMode.Json) {
      jsonText.value = currentEntryJson()
    } else {
      applyJsonToLocal(false)
    }
  } catch (error: unknown) {
    jsonError.value =
      error instanceof Error ? error.message : 'Could not switch view.'
    return
  }

  meaningsViewMode.value = mode
  schedulePersist()
}

function currentEntryJson(): string {
  return entryToPrettyJson(
    {
      ...activeResult.value,
      word: activeResult.value?.word ?? '',
      synonyms: localSynonyms.value,
      antonyms: localAntonyms.value,
    },
    localMeanings.value,
  )
}

/** Normalize field order and formatting while preserving entry fields in legacy arrays. */
function canonicalEntryJson(raw: string): string {
  try {
    const update = parseEntryJson(raw)
    return entryToPrettyJson(
      {
        ...activeResult.value,
        word: activeResult.value?.word ?? '',
        synonyms: localSynonyms.value,
        antonyms: localAntonyms.value,
        ...update,
      },
      update.meanings,
    )
  } catch {
    // Invalid drafts still count as edits; submission displays validation errors.
    return raw.trim()
  }
}

function applyJsonToLocal(requireNonEmpty: boolean): void {
  const trimmed = jsonText.value.trim()
  if (trimmed === '' || trimmed === '[]') {
    if (requireNonEmpty) {
      throw new Error('Need at least one meaning with a definition.')
    }
    localMeanings.value = []
    return
  }

  const update = parseEntryJson(jsonText.value)
  if (activeResult.value)
    activeResult.value = { ...activeResult.value, ...update }
  localMeanings.value = update.meanings
  if (update.synonyms !== undefined) localSynonyms.value = update.synonyms
  if (update.antonyms !== undefined) localAntonyms.value = update.antonyms
}

function readCurrentMeanings(): Meaning[] {
  if (meaningsViewMode.value === MeaningsViewMode.Json) {
    applyJsonToLocal(true)
    return localMeanings.value
  }
  return localMeanings.value
}

async function copyMeaningsPrompt(): Promise<void> {
  const word = activeResult.value?.word
  if (!word) {
    return
  }
  jsonError.value = ''
  copyPromptBusy.value = true
  try {
    let meaningsForPrompt = localMeanings.value
    if (meaningsViewMode.value === MeaningsViewMode.Json) {
      try {
        const trimmed = jsonText.value.trim()
        if (trimmed !== '' && trimmed !== '[]') {
          meaningsForPrompt = parseMeaningsJson(jsonText.value)
        }
      } catch {
        // Keep UI meanings if JSON is mid-edit / invalid.
      }
    }
    await copyTextToClipboard(
      buildMeaningsAiPrompt(
        word,
        meaningsForPrompt,
        {
          ...activeResult.value,
          ...(meaningsViewMode.value === MeaningsViewMode.Json
            ? (() => {
                try {
                  return parseEntryJson(jsonText.value)
                } catch {
                  return {}
                }
              })()
            : {}),
        },
        activeKind.value,
      ),
    )
    copyPromptLabel.value = 'Copied ✓'
    setTimeout((): void => {
      copyPromptLabel.value = 'Copy prompt'
    }, 1500)
  } catch (error: unknown) {
    jsonError.value =
      error instanceof Error ? error.message : 'Could not copy prompt.'
  } finally {
    copyPromptBusy.value = false
  }
}

function submitSave(): void {
  if (!activeResult.value || saveForm.processing || !canSave.value) {
    return
  }
  jsonError.value = ''

  let meanings: Meaning[]
  try {
    meanings = readCurrentMeanings()
  } catch (error: unknown) {
    jsonError.value =
      error instanceof Error ? error.message : 'Invalid meanings JSON.'
    meaningsViewMode.value = MeaningsViewMode.Json
    return
  }

  localMeanings.value = meanings
  jsonText.value = currentEntryJson()
  schedulePersist()

  saveForm.word = activeResult.value.word || ''
  saveForm.phonetic = activeResult.value.phonetic || ''
  saveForm.audio_url = activeResult.value.audio_url || ''
  saveForm.example_translations = activeResult.value.example_translations ?? {}
  saveForm.examples = activeResult.value.examples ?? []
  saveForm.synonyms = localSynonyms.value
  saveForm.antonyms = localAntonyms.value
  saveForm.meanings = meanings.map((meaning): SaveMeaningPayload => ({
    part_of_speech: meaning.part_of_speech || '',
    definition: meaning.definition || '',
    ...(meaning.definition_vi !== undefined
      ? { definition_vi: meaning.definition_vi }
      : {}),
    example: meaning.examples[0] ?? '',
    ...(meaning.example_translations !== undefined
      ? { example_translations: meaning.example_translations }
      : {}),
    examples: meaning.examples,
    synonyms: meaning.synonyms,
    antonyms: meaning.antonyms,
  }))
  saveForm.kind = activeKind.value
  const { topic, level } = classificationFields(
    activeResult.value.topic,
    activeResult.value.level,
  )
  saveForm.topic = topic
  saveForm.level = level
  saveForm.phrases = (activeResult.value.phrases ?? []).map(
    ({ topic, level, ...phrase }) => ({
      ...phrase,
      ...classificationFields(topic, level),
    }),
  )
  saveForm.embed = isEmbed.value
  const submittedWord = saveForm.word
  const submittedJson = canonicalEntryJson(currentEntryJson())
  saveForm.post(saveAction.value, {
    onSuccess: () => {
      if (activeResult.value?.word !== submittedWord) return
      isSaved.value = true
      savedEntryJson.value = submittedJson
      schedulePersist()
    },
  })
}

const isJsonMode = computed(
  (): boolean => meaningsViewMode.value === MeaningsViewMode.Json,
)
const hasChanges = computed((): boolean => {
  if (!activeResult.value || !isSaved.value) return false
  const current =
    meaningsViewMode.value === MeaningsViewMode.Json
      ? jsonText.value
      : currentEntryJson()
  return canonicalEntryJson(current) !== savedEntryJson.value
})
const canSave = computed(
  (): boolean =>
    activeResult.value !== null &&
    (!isSaved.value || hasChanges.value || saveForm.processing),
)
const saveButtonLabel = computed((): string => {
  if (saveForm.processing) return isSaved.value ? 'Updating…' : 'Saving…'
  return isSaved.value ? 'Update' : 'Save'
})
</script>

<template>
  <Head :title="isEmbed ? 'Dictionary' : 'Lookup'" />
  <AppLayout
    title="Lookup"
    heading="Lookup"
    :hide-nav="isEmbed"
    :hide-header="isEmbed"
    :disable-pull-to-refresh="isEmbed"
  >
    <div
      class="lookup-page"
      :class="{ 'lookup-embed': isEmbed, 'lookup-has-save': canSave }"
    >
      <div
        v-if="!isEmbed && !activeResult && !suggestions.length"
        class="study-intro"
      >
        <span class="study-monogram" aria-hidden="true">Aa</span>
        <h2>Explore a word or phrase</h2>
        <p>Discover meanings, pronunciation and examples in context.</p>
      </div>
      <form
        class="flc-form-submit lookup-search"
        @submit.prevent="submitSearch"
      >
        <div class="form-group lookup-search-group">
          <div class="input-with-clear">
            <input
              ref="searchInputRef"
              v-model="searchForm.word"
              type="text"
              name="word"
              aria-label="Word, phrase or sentence"
              class="form-control"
              placeholder="Type or paste a word, phrase or sentence..."
              autocomplete="off"
              enterkeyhint="search"
              :autofocus="!(queryWord || '').trim()"
            />
            <button
              v-show="searchForm.word"
              type="button"
              class="input-clear"
              aria-label="Clear"
              @click="clearWord"
            >
              <svg
                xmlns="http://www.w3.org/2000/svg"
                width="18"
                height="18"
                viewBox="0 0 24 24"
                aria-hidden="true"
              >
                <path
                  fill="currentColor"
                  d="M19 6.41 17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z"
                />
              </svg>
            </button>
          </div>
        </div>
        <button
          type="submit"
          class="btn btn-block"
          :disabled="searchForm.processing"
        >
          <Search v-if="!isEmbed" :size="18" aria-hidden="true" />
          Look up
        </button>
      </form>

      <section
        v-if="suggestions.length"
        class="card"
        aria-label="Search suggestions"
      >
        <h2 class="card-title">Words and phrases</h2>
        <p class="muted">Select a match to view its meanings.</p>
        <div
          v-for="item in suggestions"
          :key="`${item.kind}-${item.word}`"
          class="meaning-block"
        >
          <Link
            :href="`${RoutePath.lookup}?q=${encodeURIComponent(item.word)}${item.kind === 'phrase' ? '&kind=phrase' : ''}`"
            >{{ item.word }}</Link
          >
          <span class="pos-tag">{{
            item.kind === 'phrase' ? 'Phrase / clause' : 'Word'
          }}</span>
        </div>
      </section>
      <div
        v-if="activeResult && !suggestions.length"
        class="lookup-result-panel"
      >
        <div class="card lookup-result-card">
          <div class="lookup-word-row">
            <p class="card-title lookup-word-title">{{ activeResult.word }}</p>
            <button
              v-if="activeResult.audio_url"
              type="button"
              class="btn btn-secondary btn-sm"
              title="Pronounce"
              aria-label="Pronounce"
              @click="pronounce"
            >
              <Volume2 :size="20" aria-hidden="true" />
            </button>
          </div>
          <p v-if="isTopic(activeResult.topic)" class="pos-tag">
            {{ TOPIC_LABELS[activeResult.topic] }}
          </p>
          <p v-if="isWordLevel(activeResult.level)" class="pos-tag">
            {{ WORD_LEVEL_LABELS[activeResult.level] }}
          </p>
          <p v-if="activeKind === 'phrase'" class="pos-tag">Phrase / idiom</p>
          <p v-if="activeResult.phonetic" class="card-subtitle lookup-phonetic">
            {{ activeResult.phonetic }}
          </p>

          <p v-if="isDraft" class="muted lookup-draft-hint">
            <template v-if="activeKind === 'phrase'">
              Copy prompt to ask AI for an explanation, then paste its JSON
              below and Save to Phrases.
            </template>
            <template v-else>
              No dictionary entry yet. Add meanings with JSON or Copy prompt.
            </template>
          </p>

          <div class="meanings-header">
            <div
              class="meanings-mode-toggle"
              role="group"
              aria-label="Meanings view"
            >
              <button
                type="button"
                class="btn btn-sm"
                :class="{ 'btn-secondary': isJsonMode }"
                :aria-pressed="!isJsonMode"
                @click="setMeaningsViewMode(MeaningsViewMode.Ui)"
              >
                UI
              </button>
              <button
                type="button"
                class="btn btn-sm"
                :class="{ 'btn-secondary': !isJsonMode }"
                :aria-pressed="isJsonMode"
                @click="setMeaningsViewMode(MeaningsViewMode.Json)"
              >
                JSON
              </button>
            </div>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="copyPromptBusy"
              @click="copyMeaningsPrompt"
            >
              {{ copyPromptLabel }}
            </button>
          </div>

          <DictionaryEntry
            v-show="!isJsonMode"
            :meanings="localMeanings"
            :synonyms="localSynonyms"
            :antonyms="localAntonyms"
            :extra-examples="activeResult?.examples ?? []"
            :example-translations="activeResult?.example_translations ?? {}"
            :prefer-detail="false"
            :link-related="!isEmbed"
          />

          <section
            v-if="
              !isJsonMode &&
              activeKind !== 'phrase' &&
              activeResult.phrases?.length
            "
            aria-label="Related phrases"
          >
            <h2 class="card-title">Related phrases / clauses</h2>
            <article
              v-for="phrase in activeResult.phrases"
              :key="phrase.word"
              class="meaning-block"
            >
              <Link
                :href="`${RoutePath.lookup}?q=${encodeURIComponent(phrase.word)}&kind=phrase`"
                >{{ phrase.word }}</Link
              >
              <p v-if="isTopic(phrase.topic)" class="pos-tag">
                {{ TOPIC_LABELS[phrase.topic] }}
              </p>
              <p v-if="isWordLevel(phrase.level)" class="pos-tag">
                {{ WORD_LEVEL_LABELS[phrase.level] }}
              </p>
              <DictionaryEntry
                :meanings="phrase.meanings"
                :prefer-detail="false"
                :link-related="!isEmbed"
              />
            </article>
          </section>
          <div v-show="isJsonMode" class="lookup-json-wrap">
            <textarea
              v-model="jsonText"
              class="form-control lookup-json-input"
              :rows="isEmbed ? 10 : 12"
              spellcheck="false"
              placeholder='{"phonetic":"","audio_url":"","examples":[],"synonyms":[],"antonyms":[],"meanings":[{"definition":"...","definition_vi":"Giải thích tiếng Việt cho nghĩa này"}]}'
            />
            <p class="muted lookup-json-hint">
              <template v-if="activeKind === 'phrase'">
                Paste the AI JSON, then Save or Update this phrase / idiom. It
                is saved independently without linking it to a word.
              </template>
              <template v-else>
                Edit phonetic, audio_url, examples, synonyms, antonyms, meanings
                (definition + definition_vi per sense) and phrases, then Save or
                Update. Removing a phrase only unlinks it; it stays in Phrases.
              </template>
            </p>
          </div>
        </div>

        <p v-if="jsonError" class="alert alert-error lookup-json-error">
          {{ jsonError }}
        </p>

        <form
          v-if="canSave"
          class="lookup-save-form"
          @submit.prevent="submitSave"
        >
          <button
            type="submit"
            class="btn btn-secondary btn-block"
            :disabled="saveForm.processing"
          >
            {{ saveButtonLabel }}
          </button>
        </form>

        <p v-if="isSaved" class="muted lookup-saved-status">
          Saved
          <template v-if="!isEmbed && savedVocabularyId">
            ·
            <Link
              :href="
                RoutePath.vocabularyDetail.replace(
                  ':id',
                  String(savedVocabularyId),
                )
              "
              >View detail</Link
            >
          </template>
        </p>
      </div>
    </div>
  </AppLayout>
</template>

<style scoped>
.lookup-has-save {
  padding-bottom: 88px;
}
.lookup-save-form {
  display: flex;
  justify-content: center;
  position: fixed;
  bottom: var(--user-nav-height);
  left: 0;
  right: 0;
  z-index: 90;
  margin: 0;
  padding: 12px max(16px, var(--sal)) 12px max(16px, var(--sar));
  background: var(--card);
  border-top: 1px solid var(--border);
  box-shadow: 0 -4px 16px var(--shadow-sticky);
}
.lookup-save-form button {
  max-width: 640px;
  margin-inline: auto;
}
.lookup-embed .lookup-save-form {
  bottom: 0;
  padding-bottom: max(12px, var(--sab));
}
@media (min-width: 1024px) {
  .lookup-save-form {
    left: var(--desktop-rail, 216px);
    bottom: 0;
    padding-bottom: max(12px, var(--sab));
  }
  .lookup-embed .lookup-save-form {
    left: 0;
  }
}
</style>
