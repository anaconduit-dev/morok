import { describe, expect, it } from 'vitest'
import {
  firstError, validateHost, validateHttpUrl, validateHttpsUrl, validateIp, validateJson, validatePort,
  validateRealityKey, validateSha256, validateShortId, validateSubToken, validateTag, validateUsername,
  validateUuid, validateXrayVersion, normalizeSubPath, validateSubPath,
} from './validators'

describe('validators', () => {
  it('tags and ports', () => {
    expect(validateTag('vless-reality.1')).toBeNull()
    expect(validateTag('bad tag')).not.toBeNull()
    expect(validateTag('')).not.toBeNull()
    expect(validatePort(443)).toBeNull()
    expect(validatePort('65535')).toBeNull()
    expect(validatePort(0)).not.toBeNull()
    expect(validatePort('70000')).not.toBeNull()
    expect(validatePort('1.5')).not.toBeNull()
  })

  it('addresses', () => {
    expect(validateIp('0.0.0.0')).toBeNull()
    expect(validateIp('::')).toBeNull()
    expect(validateIp('300.1.1.1')).not.toBeNull()
    expect(validateIp('example.com')).not.toBeNull()
    expect(validateHost('node.example.com')).toBeNull()
    expect(validateHost('203.0.113.5')).toBeNull()
    expect(validateHost('bad host')).not.toBeNull()
  })

  it('identifiers and keys', () => {
    expect(validateUuid('11111111-1111-1111-1111-111111111111')).toBeNull()
    expect(validateUuid('nope')).not.toBeNull()
    expect(validateShortId('ab12')).toBeNull()
    expect(validateShortId('abc')).not.toBeNull()
    expect(validateShortId('zz')).not.toBeNull()
    expect(validateShortId('a'.repeat(18))).not.toBeNull()
    expect(validateRealityKey('A'.repeat(43))).toBeNull()
    expect(validateRealityKey('short')).not.toBeNull()
    expect(validateSubToken('a'.repeat(32))).toBeNull()
    expect(validateSubToken('short')).not.toBeNull()
  })

  it('urls, hashes, versions, json, usernames', () => {
    expect(validateHttpUrl('https://x.example')).toBeNull()
    expect(validateHttpUrl('ftp://x')).not.toBeNull()
    expect(validateHttpUrl('not a url')).not.toBeNull()
    expect(validateHttpsUrl('http://x.example')).not.toBeNull()
    expect(validateSha256('a'.repeat(64))).toBeNull()
    expect(validateSha256('abc')).not.toBeNull()
    expect(validateXrayVersion('25.1.1')).toBeNull()
    expect(validateXrayVersion('../x')).not.toBeNull()
    expect(validateJson('{"a":1}')).toBeNull()
    expect(validateJson('[1]')).toBeNull()
    expect(validateJson('{ nope')).not.toBeNull()
    expect(validateJson('5')).not.toBeNull()
    expect(validateUsername('alice')).toBeNull()
    expect(validateUsername(' alice')).not.toBeNull()
    expect(validateUsername('')).not.toBeNull()
  })

  it('firstError', () => {
    expect(firstError(null, 'a', 'b')).toBe('a')
    expect(firstError(null, null)).toBeNull()
  })

  it('subscription path', () => {
    expect(normalizeSubPath(' /vpn/sub/ ')).toBe('vpn/sub')
    expect(validateSubPath('s')).toBeNull()
    expect(validateSubPath('/my-sub/v2/')).toBeNull()
    for (const bad of ['', '/', 'a//b', 'a b', 'a.b', 'путь', 'a/b/c/d/e/f', 'api', 'API/x', 'settings', 'nodes']) {
      expect(validateSubPath(bad)).not.toBeNull()
    }
    expect(validateSubPath('a'.repeat(33))).not.toBeNull()
    expect(validateSubPath('apix')).toBeNull()
  })
})
