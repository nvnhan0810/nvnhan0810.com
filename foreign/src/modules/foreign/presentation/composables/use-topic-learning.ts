import { onScopeDispose, shallowRef, watch, type ShallowRef } from 'vue'
import type { TopicRoadmap, TopicsOverview } from '../../domain/topic-learning'
import { isTopic } from '../../domain/topics'
import { topicLearningApi } from '../../infrastructure/topic-learning-api'
import { ApiError } from '../../infrastructure/transport'

const TOPIC_NOT_FOUND = 'topic_not_found'

type LoadState<T> =
  { status: 'loading' | 'error' | 'not-found' } | { status: 'ready'; data: T }

interface TopicLoad<T> {
  state: ShallowRef<LoadState<T>>
  load: () => Promise<void>
}

function useTopicLoad<T>(request: () => Promise<T | null>): TopicLoad<T> {
  const state = shallowRef<LoadState<T>>({ status: 'loading' })
  let generation = 0

  async function load(): Promise<void> {
    const current = ++generation
    state.value = { status: 'loading' }
    try {
      const data = await request()
      if (current !== generation) return
      state.value =
        data === null ? { status: 'not-found' } : { status: 'ready', data }
    } catch (error) {
      if (current !== generation) return
      state.value = {
        status:
          error instanceof ApiError &&
          error.status === 404 &&
          error.code === TOPIC_NOT_FOUND
            ? 'not-found'
            : 'error',
      }
    }
  }

  onScopeDispose(() => {
    generation++
  })

  return { state, load }
}

export function useTopicsOverview(): TopicLoad<TopicsOverview> {
  const overview = useTopicLoad(topicLearningApi.getTopics)
  void overview.load()
  return overview
}

export function useTopicRoadmap(
  topicParam: () => unknown,
): TopicLoad<TopicRoadmap> {
  const roadmap = useTopicLoad(async () => {
    const topic = topicParam()
    if (!isTopic(topic)) return null
    const data = await topicLearningApi.getTopic(topic)
    return {
      ...data,
      steps: [...data.steps].sort((a, b) => a.number - b.number),
    }
  })
  watch(topicParam, roadmap.load, { immediate: true })
  return roadmap
}
