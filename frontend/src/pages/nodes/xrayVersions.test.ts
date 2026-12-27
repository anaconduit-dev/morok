import { describe, expect, it } from 'vitest'
import { installedVersions, latestStable, releaseLabel, visibleReleases } from './xrayVersions'
import type { XrayRelease } from '@/types/api'

const rel = (version: string, prerelease = false, published_at: string | null = null): XrayRelease => ({
  version, prerelease, published_at, notes_url: null,
})
const list = [rel('26.11.0-rc1', true), rel('26.10.31'), rel('26.9.1')]

describe('xray versions', () => {
  it('hides pre-releases unless asked', () => {
    expect(visibleReleases(list, false).map((r) => r.version)).toEqual(['26.10.31', '26.9.1'])
    expect(visibleReleases(list, true)).toHaveLength(3)
  })

  it('finds the latest stable release', () => {
    expect(latestStable(list)?.version).toBe('26.10.31')
    expect(latestStable([rel('1.0-rc', true)])).toBeNull()
    expect(latestStable([])).toBeNull()
  })

  it('labels options', () => {
    expect(releaseLabel(rel('26.10.31', false, '2026-10-31T10:00:00Z'), '26.10.31', ['26.10.31'])).toMatch(
      /^26\.10\.31 · последний · .+ · установлена$/,
    )
    expect(releaseLabel(rel('26.11.0-rc1', true), '26.10.31', [])).toBe('26.11.0-rc1 · pre-release')
    expect(releaseLabel(rel('26.9.1'), '26.10.31', ['26.10.31'])).toBe('26.9.1')
  })

  it('collects installed versions', () => {
    expect(installedVersions(['26.10.31', null, ' ', '26.10.31', undefined, '26.9.1'])).toEqual(['26.10.31', '26.9.1'])
  })
})
