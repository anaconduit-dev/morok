// Client-side validation. Every function returns an error message (Russian) or `null`.
// The server validates again; these exist to give immediate feedback.

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
const TAG_RE = /^[A-Za-z0-9._-]{1,64}$/
const HEX_RE = /^[0-9a-fA-F]+$/
const B64URL_RE = /^[A-Za-z0-9_-]+$/
const HOST_RE = /^(?=.{1,253}$)([A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?)(\.[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?)*$/
const IPV4_RE = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/

export function required(value: string, label: string): string | null {
  return value.trim() ? null : `${label}: обязательное поле`
}

export function validateTag(tag: string): string | null {
  return TAG_RE.test(tag) ? null : 'Тег: 1–64 символа из набора A–Z a–z 0–9 . _ -'
}

export function validatePort(value: string | number, label = 'Порт'): string | null {
  const n = typeof value === 'number' ? value : Number(value)
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? null : `${label}: целое число 1–65535`
}

export function validateIp(value: string): string | null {
  const v4 = IPV4_RE.exec(value)
  if (v4) return v4.slice(1).every((p) => Number(p) <= 255) ? null : 'Некорректный IPv4-адрес'
  if (value.includes(':') && /^[0-9a-fA-F:.]+$/.test(value)) return null
  return 'Укажите IP-адрес (например 0.0.0.0)'
}

export function validateHost(value: string, label = 'Хост'): string | null {
  return IPV4_RE.test(value) || HOST_RE.test(value) || (value.includes(':') && /^[0-9a-fA-F:]+$/.test(value))
    ? null
    : `${label}: укажите домен или IP-адрес`
}

export function validateUuid(value: string): string | null {
  return UUID_RE.test(value) ? null : 'Некорректный UUID'
}

/** Reality shortId: 2–16 hex characters, even length. */
export function validateShortId(value: string): string | null {
  return value.length >= 2 && value.length <= 16 && value.length % 2 === 0 && HEX_RE.test(value)
    ? null
    : `shortId «${value}»: 2–16 hex-символов, чётная длина`
}

/** x25519 key in base64url without padding (32 bytes = 43 characters). */
export function validateRealityKey(value: string): string | null {
  return value.length === 43 && B64URL_RE.test(value) ? null : 'Ключ x25519: 43 символа base64url'
}

export function validateHttpUrl(value: string, label = 'URL'): string | null {
  try {
    const u = new URL(value)
    return u.protocol === 'https:' || u.protocol === 'http:' ? null : `${label}: допустимы только http(s)`
  } catch {
    return `${label}: некорректный адрес`
  }
}

export function validateHttpsUrl(value: string, label = 'URL'): string | null {
  return validateHttpUrl(value, label) === null && value.startsWith('https://') ? null : `${label}: нужен https-адрес`
}

export function validateSha256(value: string): string | null {
  return /^[0-9a-fA-F]{64}$/.test(value) ? null : 'SHA-256: 64 hex-символа'
}

export function validateXrayVersion(value: string): string | null {
  return /^[A-Za-z0-9][A-Za-z0-9._-]{0,31}$/.test(value) ? null : 'Версия: 1–32 символа [A-Za-z0-9._-]'
}

export function validateJson(text: string): string | null {
  try {
    const v: unknown = JSON.parse(text)
    return v !== null && typeof v === 'object' ? null : 'Ожидается JSON-объект'
  } catch (e) {
    return `Некорректный JSON: ${e instanceof Error ? e.message : String(e)}`
  }
}

export function validateUsername(value: string): string | null {
  if (value.length < 1 || value.length > 64) return 'Имя: 1–64 символа'
  if (value.trim() !== value) return 'Имя не должно начинаться или заканчиваться пробелом'
  return null
}

export function validateSubToken(value: string): string | null {
  return /^[A-Za-z0-9_-]{16,64}$/.test(value) ? null : 'Токен: 16–64 символа [A-Za-z0-9_-]'
}

export function validateNonNegativeNumber(value: string, label: string): string | null {
  if (value.trim() === '') return null
  const n = Number(value)
  return Number.isFinite(n) && n >= 0 ? null : `${label}: число не меньше 0`
}

/** Returns the first error among several validations. */
export function firstError(...errors: (string | null)[]): string | null {
  return errors.find((e) => e !== null) ?? null
}

/** First path segments the panel keeps for itself (mirror of the server list). */
const RESERVED_PATHS = ['api', 'assets', 'install', 'healthz', 'readyz', 'login', 'nodes', 'groups', 'users', 'subscription', 'settings', 'audit']

export function normalizeSubPath(input: string): string {
  return input.trim().replace(/^\/+|\/+$/g, '')
}

/** Public path of subscription links: 1-5 segments of [A-Za-z0-9_-], first one not reserved. */
export function validateSubPath(input: string): string | null {
  const path = normalizeSubPath(input)
  if (!path) return 'Путь не может быть пустым'
  const segments = path.split('/')
  if (segments.length > 5) return 'Не больше 5 частей пути'
  if (segments.some((s) => !/^[A-Za-z0-9_-]{1,32}$/.test(s))) return 'Каждая часть пути: 1–32 символа из A–Z a–z 0–9 _ -'
  if (RESERVED_PATHS.includes(segments[0].toLowerCase())) return `«${segments[0]}» зарезервировано панелью`
  return null
}
