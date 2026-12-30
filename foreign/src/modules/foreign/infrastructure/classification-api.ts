import type { Classification, UnclassifiedItem } from '../domain/classification'
import { foreignRequest } from './foreign-api'

const CLASSIFICATION_BATCH_LIMIT = 50

export type UnclassifiedBatch = {
  items: UnclassifiedItem[]
  total: number
}

export const classificationApi = {
  list(): Promise<UnclassifiedBatch> {
    return foreignRequest(
      `/vocabularies/unclassified?limit=${CLASSIFICATION_BATCH_LIMIT}`,
    )
  },
  save(items: Classification[]): Promise<{ updated: number }> {
    return foreignRequest('/vocabularies/classify', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ items }),
    })
  },
}
