import type { Pair } from '@/components/common/KeyValueEditor'
import { pairsFromRecord, recordFromPairs } from '@/components/common/KeyValueEditor'
import type { ClientFormat, MatchKind, UaRule, UaRuleSpec } from '@/types/api'

export interface RuleFormState {
  priority: string
  matchKind: MatchKind
  pattern: string
  format: ClientFormat
  template: string
  headers: Pair[]
  enabled: boolean
}

export function emptyRuleForm(): RuleFormState {
  return { priority: '100', matchKind: 'contains', pattern: '', format: 'base64_uri', template: '', headers: [], enabled: true }
}

export function formFromRule(r: UaRule): RuleFormState {
  return {
    priority: String(r.priority),
    matchKind: r.match_kind,
    pattern: r.pattern,
    format: r.format,
    template: r.template ?? '',
    headers: pairsFromRecord(r.headers),
    enabled: r.enabled,
  }
}

/** Approximate local check of a pattern against a sample User-Agent (browser regex dialect). */
export function testPattern(kind: MatchKind, pattern: string, sample: string): boolean | null {
  if (!pattern || !sample) return null
  switch (kind) {
    case 'exact':
      return pattern.toLowerCase() === sample.toLowerCase()
    case 'contains':
      return sample.toLowerCase().includes(pattern.toLowerCase())
    case 'regex':
      try {
        return new RegExp(pattern, 'i').test(sample)
      } catch {
        return null
      }
  }
}

export function validateRuleForm(f: RuleFormState): Record<string, string> {
  const e: Record<string, string> = {}
  const p = Number(f.priority)
  if (!Number.isInteger(p) || p < -100000 || p > 100000) e.priority = 'Приоритет: целое число'
  if (!f.pattern.trim()) e.pattern = 'Укажите шаблон'
  else if (f.pattern.length > 200) e.pattern = 'Не длиннее 200 символов'
  if (f.matchKind === 'regex') {
    try {
      new RegExp(f.pattern)
    } catch (err) {
      e.pattern = `Некорректное выражение: ${err instanceof Error ? err.message : String(err)}`
    }
  }
  const names = f.headers.map((h) => h.key.trim()).filter(Boolean)
  if (names.some((n) => !/^[A-Za-z0-9!#$%&'*+.^_`|~-]+$/.test(n))) e.headers = 'Недопустимое имя заголовка'
  const reserved = ['content-type', 'content-length', 'content-encoding', 'transfer-encoding', 'connection', 'host', 'set-cookie', 'subscription-userinfo']
  if (names.some((n) => reserved.includes(n.toLowerCase()))) e.headers = 'Служебные заголовки менять нельзя'
  if (f.template.trim() && f.format !== 'mihomo' && f.format !== 'singbox') e.template = 'Шаблон поддерживается только для Mihomo и sing-box'
  return e
}

export function toRuleSpec(f: RuleFormState): UaRuleSpec {
  return {
    priority: Number(f.priority),
    match_kind: f.matchKind,
    pattern: f.pattern.trim(),
    format: f.format,
    template: f.template.trim() ? f.template : null,
    headers: recordFromPairs(f.headers),
    enabled: f.enabled,
  }
}
