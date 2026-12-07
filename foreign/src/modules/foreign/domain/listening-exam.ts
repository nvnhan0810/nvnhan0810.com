export const EXAM_LEVELS = ['easy', 'medium', 'hard'] as const
export type ExamLevel = (typeof EXAM_LEVELS)[number]

export const EXAM_LEVEL_LABELS: Record<ExamLevel, string> = {
  easy: 'Dễ',
  medium: 'Trung bình',
  hard: 'Khó',
}

export type ExamSource = 'manual' | 'cron'
export const EXAM_SOURCE_LABELS: Record<ExamSource, string> = {
  manual: 'Tạo tay',
  cron: 'Tự động',
}

export type ExamQuestionType =
  'vocabulary' | 'context' | 'detail' | 'paraphrase'
export const QUESTION_TYPE_LABELS: Record<ExamQuestionType, string> = {
  vocabulary: 'Từ vựng',
  context: 'Ngữ cảnh',
  detail: 'Nội dung',
  paraphrase: 'Diễn đạt lại',
}

export type ExamRequestStatus = 'pending' | 'running' | 'failed'

export interface ExamSummary {
  id: number
  level: ExamLevel
  source: ExamSource
  question_count: number
  created_at: string
}

export interface ExamRequest {
  id: number
  level: ExamLevel
  status: ExamRequestStatus
  error: string | null
  created_at: string
}

export interface ExamQuestion {
  type: ExamQuestionType
  prompt: string
  options: string[]
  answer: number
  explanation: string
}

export interface ListeningExam {
  id: number
  level: ExamLevel
  source: ExamSource
  created_at: string
  questions: ExamQuestion[]
}

export const EXAM_SCORE_MAX = 10

const DIFFICULTY_LEVELS: Record<string, ExamLevel> = {
  beginner: 'easy',
  intermediate: 'medium',
  advanced: 'hard',
}

export function defaultExamLevel(difficulty: string | null): ExamLevel {
  return DIFFICULTY_LEVELS[difficulty ?? ''] ?? 'easy'
}

export function isExamRequestActive(request: ExamRequest | null): boolean {
  return request?.status === 'pending' || request?.status === 'running'
}

/** Answers are keyed by question index; undefined means unanswered. */
export function allAnswered(
  questions: ExamQuestion[],
  answers: Record<number, number>,
): boolean {
  return (
    questions.length > 0 &&
    questions.every((_, index) => answers[index] !== undefined)
  )
}

/** Score scaled to a /10 scale (rounded to one decimal). */
export function scoreExam(
  questions: ExamQuestion[],
  answers: Record<number, number>,
): number {
  if (questions.length === 0) return 0
  const correct = questions.filter(
    (question, index) => answers[index] === question.answer,
  ).length
  return Math.round((correct / questions.length) * EXAM_SCORE_MAX * 10) / 10
}

export function formatExamDate(value: string): string {
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleDateString('vi-VN')
}
