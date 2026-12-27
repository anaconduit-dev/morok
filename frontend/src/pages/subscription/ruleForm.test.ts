import { describe, expect, it } from 'vitest'
import { emptyRuleForm, formFromRule, testPattern, toRuleSpec, validateRuleForm } from './ruleForm'

describe('rule form', () => {
  it('tests patterns locally', () => {
    expect(testPattern('contains', 'happ', 'Happ/1.5.0')).toBe(true)
    expect(testPattern('exact', 'happ', 'Happ/1.5.0')).toBe(false)
    expect(testPattern('regex', '^happ/\\d', 'Happ/1.5.0')).toBe(true)
    expect(testPattern('regex', '(', 'x')).toBeNull()
    expect(testPattern('contains', '', 'x')).toBeNull()
  })

  it('validates', () => {
    const f = emptyRuleForm()
    expect(validateRuleForm(f).pattern).toBeTruthy()
    f.pattern = 'happ'
    expect(validateRuleForm(f)).toEqual({})
    f.matchKind = 'regex'
    f.pattern = '('
    expect(validateRuleForm(f).pattern).toMatch(/Некорректное/)
    f.matchKind = 'contains'
    f.pattern = 'x'
    f.headers = [{ key: 'Content-Length', value: '1' }]
    expect(validateRuleForm(f).headers).toBeTruthy()
    f.headers = [{ key: 'X-A', value: '1' }]
    f.template = 'tpl'
    f.format = 'html'
    expect(validateRuleForm(f).template).toBeTruthy()
    f.priority = '1.5'
    expect(validateRuleForm(f).priority).toBeTruthy()
  })

  it('builds a spec and round-trips', () => {
    const f = emptyRuleForm()
    f.pattern = ' happ '
    f.format = 'mihomo'
    f.template = 'proxies:\n  {{PROXIES}}\n'
    f.headers = [{ key: 'X-A', value: '1' }, { key: ' ', value: 'ignored' }]
    const spec = toRuleSpec(f)
    expect(spec).toMatchObject({ priority: 100, match_kind: 'contains', pattern: 'happ', format: 'mihomo', headers: { 'X-A': '1' }, enabled: true })
    const back = formFromRule({ id: 'r', created_at: '', ...spec, template: spec.template ?? null, headers: spec.headers ?? {} })
    expect(back.pattern).toBe('happ')
    expect(back.headers).toEqual([{ key: 'X-A', value: '1' }])
  })
})
