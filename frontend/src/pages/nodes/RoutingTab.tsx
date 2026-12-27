import { useMemo, useState } from 'react'
import { ArrowDown, ArrowUp, Plus, Save, Trash2 } from 'lucide-react'
import { keys } from '@/api/keys'
import { updateNode } from '@/api/nodes'
import { Field } from '@/components/common/Field'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox, Select, Textarea } from '@/components/ui/input'
import { useInbounds, useOutbounds } from '@/hooks/nodes'
import { useApiMutation } from '@/hooks/useApiMutation'
import { splitList } from '@/lib/format'
import type { PanelNode, RoutingRule } from '@/types/api'

interface RuleState {
  inbound_tag: string[]
  domain: string
  ip: string
  outbound_tag: string
}

const toState = (r: RoutingRule): RuleState => ({
  inbound_tag: r.inbound_tag ?? [],
  domain: (r.domain ?? []).join('\n'),
  ip: (r.ip ?? []).join('\n'),
  outbound_tag: r.outbound_tag,
})

// JSONB returns object keys in its own order, so compare through a fixed-order projection.
const fingerprint = (r: RoutingRule) =>
  JSON.stringify([r.inbound_tag ?? [], r.domain ?? [], r.ip ?? [], r.outbound_tag])

const toRule = (s: RuleState): RoutingRule => ({
  inbound_tag: s.inbound_tag,
  domain: splitList(s.domain),
  ip: splitList(s.ip),
  outbound_tag: s.outbound_tag,
})

export function RoutingTab({ node }: { node: PanelNode }) {
  const inbounds = useInbounds(node.id)
  const outbounds = useOutbounds(node.id)
  const initial = useMemo(() => node.routing_config.map(toState), [node.routing_config])
  const [rules, setRules] = useState<RuleState[]>(initial)

  const outboundTags = ['direct', 'block', ...(outbounds.data ?? []).map((o) => o.tag)]
  const inboundTags = (inbounds.data ?? []).map((i) => i.tag)
  const dirty = rules.map((r) => fingerprint(toRule(r))).join('|') !== node.routing_config.map(fingerprint).join('|')
  const invalid = rules.some((r) => !outboundTags.includes(r.outbound_tag))

  const save = useApiMutation(() => updateNode(node.id, { routing_config: rules.map(toRule) }), {
    invalidate: [keys.node(node.id), keys.nodeConfig(node.id), keys.nodes],
    success: 'Маршрутизация сохранена и отправлена на ноду',
  })

  const patch = (i: number, p: Partial<RuleState>) => setRules((rs) => rs.map((r, idx) => (idx === i ? { ...r, ...p } : r)))
  const move = (i: number, d: -1 | 1) =>
    setRules((rs) => {
      const j = i + d
      if (j < 0 || j >= rs.length) return rs
      const next = [...rs]
      ;[next[i], next[j]] = [next[j], next[i]]
      return next
    })
  const toggleTag = (i: number, tag: string, on: boolean) =>
    patch(i, { inbound_tag: on ? [...rules[i].inbound_tag, tag] : rules[i].inbound_tag.filter((t) => t !== tag) })

  return (
    <>
      <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
        <p className="max-w-2xl text-sm text-muted-foreground">
          Правила проверяются сверху вниз; трафик, не подошедший ни под одно, уходит в <code>direct</code>. Пустые условия означают «любой».
          Так трафик инбаунда направляется в каскад.
        </p>
        <div className="flex gap-2">
          <Button variant="outline" onClick={() => setRules((r) => [...r, { inbound_tag: [], domain: '', ip: '', outbound_tag: 'direct' }])}>
            <Plus /> Правило
          </Button>
          <Button disabled={!dirty || invalid || save.isPending} onClick={() => save.mutate(undefined)}>
            <Save /> {save.isPending ? 'Сохранение…' : 'Сохранить'}
          </Button>
        </div>
      </div>

      {rules.length === 0 && <p className="rounded-xl border border-dashed py-10 text-center text-sm text-muted-foreground">Правил нет — весь трафик идёт напрямую.</p>}

      <div className="flex flex-col gap-3">
        {rules.map((r, i) => (
          <Card key={i}>
            <CardContent className="grid gap-4 p-4 md:grid-cols-[1fr_1fr_1fr_auto]">
              <Field label="Инбаунды" className="md:col-span-1">
                <div className="flex flex-col gap-1 text-sm">
                  {inboundTags.length === 0 && <span className="text-muted-foreground">нет инбаундов</span>}
                  {inboundTags.map((tag) => (
                    <label key={tag} className="flex items-center gap-2">
                      <Checkbox checked={r.inbound_tag.includes(tag)} onChange={(e) => toggleTag(i, tag, e.target.checked)} /> {tag}
                    </label>
                  ))}
                </div>
              </Field>
              <Field label="Домены" hint="По одному в строке: geosite:ru, domain:example.com">
                <Textarea rows={3} className="font-mono text-xs" value={r.domain} onChange={(e) => patch(i, { domain: e.target.value })} />
              </Field>
              <Field label="IP / подсети" hint="geoip:ru, 10.0.0.0/8">
                <Textarea rows={3} className="font-mono text-xs" value={r.ip} onChange={(e) => patch(i, { ip: e.target.value })} />
              </Field>
              <div className="flex flex-col gap-2">
                <Field label="Направить в">
                  <Select value={r.outbound_tag} aria-invalid={!outboundTags.includes(r.outbound_tag)} onChange={(e) => patch(i, { outbound_tag: e.target.value })}>
                    {!outboundTags.includes(r.outbound_tag) && <option value={r.outbound_tag}>{r.outbound_tag} (нет такого)</option>}
                    {outboundTags.map((t) => <option key={t} value={t}>{t}</option>)}
                  </Select>
                </Field>
                <div className="flex gap-1">
                  <Button variant="ghost" size="icon" aria-label="Выше" disabled={i === 0} onClick={() => move(i, -1)}><ArrowUp /></Button>
                  <Button variant="ghost" size="icon" aria-label="Ниже" disabled={i === rules.length - 1} onClick={() => move(i, 1)}><ArrowDown /></Button>
                  <Button variant="ghost" size="icon" aria-label="Удалить правило" onClick={() => setRules((rs) => rs.filter((_, idx) => idx !== i))}><Trash2 /></Button>
                </div>
              </div>
            </CardContent>
          </Card>
        ))}
      </div>
    </>
  )
}
