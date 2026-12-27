import type { XrayRelease } from '@/types/api'

/** Releases to offer: stable ones, plus pre-releases on request. GitHub returns them newest first. */
export function visibleReleases(releases: XrayRelease[], includePre: boolean): XrayRelease[] {
  return releases.filter((r) => includePre || !r.prerelease)
}

export function latestStable(releases: XrayRelease[]): XrayRelease | null {
  return releases.find((r) => !r.prerelease) ?? null
}

/** Option text of the version picker: "26.10.31 · последний · 31.10.2026 · установлена". */
export function releaseLabel(r: XrayRelease, latest: string | null, installed: string[]): string {
  const parts = [r.version]
  if (r.version === latest) parts.push('последний')
  if (r.prerelease) parts.push('pre-release')
  if (r.published_at) {
    const d = new Date(r.published_at)
    if (!Number.isNaN(d.getTime())) parts.push(d.toLocaleDateString('ru-RU'))
  }
  if (installed.includes(r.version)) parts.push('установлена')
  return parts.join(' · ')
}

/** Versions currently reported by the nodes (deduplicated, empty ones dropped). */
export function installedVersions(versions: (string | null | undefined)[]): string[] {
  return [...new Set(versions.map((v) => (v ?? '').trim()).filter(Boolean))]
}
