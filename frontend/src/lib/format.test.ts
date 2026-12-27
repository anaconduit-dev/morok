import { describe, expect, it } from 'vitest'
import {
  bytesToGb, daysUntil, formatBytes, formatRelative, formatUptime, fromLocalInput, gbToBytes, percent, splitList,
  toLocalInput,
} from './format'

describe('format', () => {
  it('formats bytes', () => {
    expect(formatBytes(0)).toBe('0 Б')
    expect(formatBytes(1536)).toBe('1.50 КБ')
    expect(formatBytes(5 * 1024 ** 3)).toBe('5.00 ГБ')
    expect(formatBytes(-10)).toBe('0 Б')
    expect(formatBytes(250 * 1024 ** 2)).toBe('250 МБ')
  })

  it('converts GB <-> bytes', () => {
    expect(gbToBytes(1)).toBe(1024 ** 3)
    expect(gbToBytes(0.5)).toBe(512 * 1024 ** 2)
    expect(bytesToGb(gbToBytes(12.34))).toBe(12.34)
  })

  it('formats uptime and relative time', () => {
    expect(formatUptime(59)).toBe('0 мин')
    expect(formatUptime(3 * 3600 + 120)).toBe('3 ч 2 мин')
    expect(formatUptime(2 * 86400 + 5 * 3600)).toBe('2 д 5 ч')
    const now = Date.parse('2026-01-01T12:00:00Z')
    expect(formatRelative('2026-01-01T11:59:50Z', now)).toBe('только что')
    expect(formatRelative('2026-01-01T11:30:00Z', now)).toBe('30 мин назад')
    expect(formatRelative('2026-01-01T07:00:00Z', now)).toBe('5 ч назад')
    expect(formatRelative('2025-12-30T12:00:00Z', now)).toBe('2 д назад')
    expect(formatRelative(null, now)).toBe('никогда')
  })

  it('computes days until and percent', () => {
    const now = Date.parse('2026-01-01T00:00:00Z')
    expect(daysUntil('2026-01-04T00:00:00Z', now)).toBe(3)
    expect(daysUntil('2025-12-31T00:00:00Z', now)).toBe(-1)
    expect(daysUntil(null, now)).toBeNull()
    expect(percent(50, 200)).toBe(25)
    expect(percent(500, 200)).toBe(100)
    expect(percent(5, 0)).toBe(0)
  })

  it('round-trips datetime-local values', () => {
    const iso = '2026-03-05T10:20:00.000Z'
    expect(fromLocalInput(toLocalInput(iso))).toBe(iso)
    expect(toLocalInput(null)).toBe('')
    expect(fromLocalInput('')).toBeNull()
  })

  it('splits lists', () => {
    expect(splitList('a, b\nc,, a ,')).toEqual(['a', 'b', 'c'])
    expect(splitList('')).toEqual([])
  })
})
