import type { Reveal } from '../../../legacy/domain/models'
import type { Topic, WordLevel } from './topics'

export interface Streak {
  current: number
  longest: number
  active_today: boolean
}

export interface TopicSummary {
  topic: Topic
  item_count: number
  steps_total: number
  steps_passed: number
  progress: number
  needs_review: boolean
}

export interface TopicsOverview {
  streak: Streak
  points: number
  unclassified_count: number
  topics: TopicSummary[]
}

export type StepStatus = 'locked' | 'available' | 'passed'

export interface TopicStep {
  id: number
  number: number
  level: WordLevel
  item_count: number
  status: StepStatus
  best_score: number | null
  strength: number
  needs_review: boolean
  attempts: number
}

export interface TopicRoadmap {
  topic: Topic
  progress: number
  steps: TopicStep[]
}

export interface StepItem {
  kind: 'word' | 'phrase'
  id: number
  reveal: Reveal
}

export interface StepDetail {
  id: number
  topic: Topic
  number: number
  level: WordLevel
  items: StepItem[]
}

export interface StepQuestion {
  index: number
  type: 'meaning' | 'word'
  prompt: string
  options: string[]
}

export interface StepAttempt {
  attempt_id: number
  total: number
  questions: StepQuestion[]
}

export interface AnswerResult {
  correct: boolean
  /** Index into the question options. */
  correct_option: number
  reveal: Reveal
  answered: number
  total: number
  result: StepResult | null
}

export interface StepResult {
  score: number
  passed: boolean
  points: number
  attempt_number: number
  best_score: number
  next_step_id: number | null
  streak: Streak
}
