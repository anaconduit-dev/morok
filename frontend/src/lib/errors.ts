import { ApiError } from '@/api/client'

/** Human-readable (Russian) text for any thrown value. */
export function errorMessage(e: unknown): string {
  if (e instanceof ApiError) {
    switch (e.code) {
      case 'unauthorized':
        return 'Требуется вход в систему'
      case 'forbidden':
        return `Доступ запрещён: ${e.message}`
      case 'not_found':
        return `Не найдено: ${e.message}`
      case 'conflict':
        return `Конфликт: ${e.message}`
      case 'invalid_config':
        return `Недопустимая конфигурация: ${e.message}`
      case 'invalid_request':
        return `Некорректный запрос: ${e.message}`
      case 'rate_limited':
        return 'Слишком много запросов, повторите позже'
      default:
        return e.message
    }
  }
  if (e instanceof TypeError) return 'Нет связи с сервером'
  if (e instanceof Error) return e.message
  return String(e)
}
