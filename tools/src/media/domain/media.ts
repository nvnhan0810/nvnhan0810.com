export type MediaPlatform = 'youtube' | 'facebook'

export interface MediaInfo {
  title: string
  durationMs: number
  thumbnailUrl: string | null
  videoId: string | null
  platform: MediaPlatform
}

export const OutputFormat = {
  Audio: 'audio',
  Video: 'video',
} as const
export type OutputFormat = (typeof OutputFormat)[keyof typeof OutputFormat]

export const MEDIA_ERROR_CODES = [
  'invalid_url',
  'unsupported_host',
  'invalid_range',
  'range_too_long',
  'media_unavailable',
  'tool_missing',
  'timeout',
  'network',
  'unknown',
] as const
export type MediaErrorCode = (typeof MEDIA_ERROR_CODES)[number]

export function isMediaErrorCode(value: unknown): value is MediaErrorCode {
  return typeof value === 'string' && (MEDIA_ERROR_CODES as readonly string[]).includes(value)
}

const ERROR_MESSAGES: Record<MediaErrorCode, string> = {
  invalid_url: 'Liên kết không hợp lệ. Vui lòng nhập liên kết YouTube hoặc Facebook.',
  unsupported_host: 'Chỉ hỗ trợ liên kết từ YouTube và Facebook.',
  invalid_range: 'Khoảng thời gian cắt không hợp lệ.',
  range_too_long: 'Đoạn cắt quá dài. Tối đa 10 phút.',
  media_unavailable: 'Không thể tải nội dung này. Video có thể bị riêng tư hoặc đã bị xóa.',
  tool_missing: 'Máy chủ chưa sẵn sàng xử lý media. Vui lòng thử lại sau.',
  timeout: 'Xử lý quá thời gian. Vui lòng thử lại.',
  network: 'Lỗi kết nối mạng. Vui lòng kiểm tra và thử lại.',
  unknown: 'Đã xảy ra lỗi không xác định. Vui lòng thử lại.',
}

export function describeError(code: MediaErrorCode): string {
  return ERROR_MESSAGES[code]
}
