import type {
  AnswerResult,
  StepAttempt,
  StepDetail,
  TopicRoadmap,
  TopicsOverview,
} from '../domain/topic-learning'
import type { Topic } from '../domain/topics'
import { foreignRequest } from './foreign-api'

const TOPICS_ENDPOINT = '/topics'
const ATTEMPTS_ENDPOINT = '/topic-attempts'

function topicPath(topic: Topic): string {
  return `${TOPICS_ENDPOINT}/${encodeURIComponent(topic)}`
}

function stepPath(topic: Topic, stepId: number): string {
  return `${topicPath(topic)}/steps/${stepId}`
}

export const topicLearningApi = {
  getTopics(): Promise<TopicsOverview> {
    return foreignRequest(TOPICS_ENDPOINT)
  },
  getTopic(topic: Topic): Promise<TopicRoadmap> {
    return foreignRequest(topicPath(topic))
  },
  getStep(topic: Topic, stepId: number): Promise<StepDetail> {
    return foreignRequest(stepPath(topic, stepId))
  },
  startAttempt(topic: Topic, stepId: number): Promise<StepAttempt> {
    return foreignRequest(`${stepPath(topic, stepId)}/attempts`, {
      method: 'POST',
    })
  },
  answerQuestion(
    attemptId: number,
    question: number,
    option: string,
  ): Promise<AnswerResult> {
    return foreignRequest(`${ATTEMPTS_ENDPOINT}/${attemptId}/answers`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ question, option }),
    })
  },
}
