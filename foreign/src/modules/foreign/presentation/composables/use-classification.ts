import { onMounted, ref, type Ref } from 'vue'
import { copyTextToClipboard } from '../../../../legacy/domain/meanings-json'
import {
  buildClassificationPrompt,
  parseClassificationJson,
} from '../../domain/classification'
import {
  classificationApi,
  type UnclassifiedBatch,
} from '../../infrastructure/classification-api'

type ClassificationState = {
  batch: Ref<UnclassifiedBatch | null>
  jsonText: Ref<string>
  loading: Ref<boolean>
  saving: Ref<boolean>
  copied: Ref<boolean>
  error: Ref<string>
  load: () => Promise<void>
  copyPrompt: () => Promise<void>
  save: () => Promise<void>
}

export function useClassification(): ClassificationState {
  const batch = ref<UnclassifiedBatch | null>(null)
  const jsonText = ref('')
  const loading = ref(true)
  const saving = ref(false)
  const copied = ref(false)
  const error = ref('')

  async function load(): Promise<void> {
    loading.value = true
    error.value = ''
    copied.value = false
    batch.value = null
    try {
      batch.value = await classificationApi.list()
    } catch (cause: unknown) {
      error.value =
        cause instanceof Error ? cause.message : 'Could not load words.'
    } finally {
      loading.value = false
    }
  }

  async function copyPrompt(): Promise<void> {
    if (!batch.value?.items.length || saving.value) return
    error.value = ''
    copied.value = false
    try {
      await copyTextToClipboard(buildClassificationPrompt(batch.value.items))
      copied.value = true
    } catch (cause: unknown) {
      error.value =
        cause instanceof Error ? cause.message : 'Could not copy prompt.'
    }
  }

  async function save(): Promise<void> {
    if (!batch.value?.items.length || saving.value) return
    saving.value = true
    error.value = ''
    try {
      const items = parseClassificationJson(jsonText.value, batch.value.items)
      await classificationApi.save(items)
      jsonText.value = ''
      await load()
    } catch (cause: unknown) {
      error.value =
        cause instanceof Error ? cause.message : 'Could not save topics.'
    } finally {
      saving.value = false
    }
  }

  onMounted(load)

  return {
    batch,
    jsonText,
    loading,
    saving,
    copied,
    error,
    load,
    copyPrompt,
    save,
  }
}
