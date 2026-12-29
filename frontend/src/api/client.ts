import { BASE_PATH } from '@/lib/basePath'
import type { ApiErrorBody } from '@/types/api'

export class ApiError extends Error {
  readonly status: number
  readonly code: string

  constructor(status: number, code: string, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

let onUnauthorized: (() => void) | null = null

/** Called once when any request (except the login itself) comes back 401. */
export function setUnauthorizedHandler(handler: (() => void) | null) {
  onUnauthorized = handler
}

type Method = 'GET' | 'POST' | 'PATCH' | 'PUT' | 'DELETE'

interface Options {
  signal?: AbortSignal
  /** Do not trigger the global "session expired" handler (used by login / me). */
  quiet?: boolean
}

export async function request<T>(method: Method, path: string, body?: unknown, opts: Options = {}): Promise<T> {
  const res = await fetch(`${BASE_PATH}/api/v1${path}`, {
    method,
    credentials: 'same-origin',
    signal: opts.signal,
    headers: {
      'Content-Type': 'application/json',
      // The panel requires this header on writes (CSRF defence).
      'X-Requested-With': 'xray-panel',
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  })

  if (res.status === 204) return undefined as T

  const text = await res.text()
  let data: unknown = null
  if (text) {
    try {
      data = JSON.parse(text)
    } catch {
      data = null
    }
  }

  if (!res.ok) {
    const err = (data as ApiErrorBody | null)?.error
    if (res.status === 401 && !opts.quiet) onUnauthorized?.()
    throw new ApiError(res.status, err?.code ?? 'http_error', err?.message ?? `HTTP ${res.status}`)
  }
  return data as T
}

export const get = <T>(path: string, opts?: Options) => request<T>('GET', path, undefined, opts)
export const post = <T>(path: string, body?: unknown, opts?: Options) => request<T>('POST', path, body ?? {}, opts)
export const patch = <T>(path: string, body: unknown) => request<T>('PATCH', path, body)
export const del = (path: string) => request<void>('DELETE', path)

/** `?a=1&b=2` from defined, non-empty values. */
export function qs(params: Record<string, string | number | undefined | null>): string {
  const sp = new URLSearchParams()
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && v !== '') sp.set(k, String(v))
  }
  const s = sp.toString()
  return s ? `?${s}` : ''
}
