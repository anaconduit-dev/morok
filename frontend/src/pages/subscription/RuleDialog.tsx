import { useState, type FormEvent } from 'react'
import { keys } from '@/api/keys'
import { createRule, updateRule } from '@/api/subscription'
import { Field, FormError } from '@/components/common/Field'
import { KeyValueEditor } from '@/components/common/KeyValueEditor'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input, Select, Switch } from '@/components/ui/input'
import { useApiMutation } from '@/hooks/useApiMutation'
import { errorMessage } from '@/lib/errors'
import { FORMAT_LABEL, MATCH_LABEL } from '@/lib/labels'
import type { ClientFormat, MatchKind, UaRule } from '@/types/api'
import { emptyRuleForm, formFromRule, testPattern, toRuleSpec, validateRuleForm, type RuleFormState } from './ruleForm'
import { TemplateEditor } from './TemplateEditor'

interface Props {
  rule?: UaRule | null
  open: boolean
  onOpenChange: (o: boolean) => void
}

export function RuleDialog({ rule, open, onOpenChange }: Props) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent wide>{open && <RuleForm key={rule?.id ?? 'new'} rule={rule ?? null} onClose={() => onOpenChange(false)} />}</DialogContent>
    </Dialog>
  )
}

function RuleForm({ rule, onClose }: { rule: UaRule | null; onClose: () => void }) {
  const editing = rule !== null
  const [f, setF] = useState<RuleFormState>(() => (rule ? formFromRule(rule) : emptyRuleForm()))
  const [sample, setSample] = useState('')
  const [showErrors, setShowErrors] = useState(false)
  const errors = validateRuleForm(f)
  const err = (k: string) => (showErrors ? errors[k] : undefined)
  const set = <K extends keyof RuleFormState>(k: K, v: RuleFormState[K]) => setF((p) => ({ ...p, [k]: v }))

  const save = useApiMutation(
    (state: RuleFormState) => (rule ? updateRule(rule.id, toRuleSpec(state)) : createRule(toRuleSpec(state))),
    { invalidate: [keys.rules], success: editing ? 'Правило сохранено' : 'Правило создано', onSuccess: onClose, silentError: true },
  )

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (Object.keys(errors).length > 0) {
      setShowErrors(true)
      return
    }
    save.mutate(f)
  }

  const match = testPattern(f.matchKind, f.pattern, sample)
  const templated = f.format === 'mihomo' || f.format === 'singbox'

  return (
    <form onSubmit={submit} noValidate>
      <DialogHeader>
        <DialogTitle>{editing ? 'Правило User-Agent' : 'Новое правило User-Agent'}</DialogTitle>
        <DialogDescription>Правила проверяются по возрастанию приоритета; первое совпавшее определяет формат, шаблон и заголовки.</DialogDescription>
      </DialogHeader>

      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Приоритет" htmlFor="r-prio" error={err('priority')} hint="Меньше — раньше">
          <Input id="r-prio" inputMode="numeric" value={f.priority} onChange={(e) => set('priority', e.target.value)} />
        </Field>
        <Field label="Совпадение" htmlFor="r-kind">
          <Select id="r-kind" value={f.matchKind} onChange={(e) => set('matchKind', e.target.value as MatchKind)}>
            {(Object.keys(MATCH_LABEL) as MatchKind[]).map((k) => <option key={k} value={k}>{MATCH_LABEL[k]}</option>)}
          </Select>
        </Field>
        <Field label="Шаблон" htmlFor="r-pat" error={err('pattern')} hint="Без учёта регистра" className="sm:col-span-2">
          <Input id="r-pat" className="font-mono" value={f.pattern} onChange={(e) => set('pattern', e.target.value)} />
        </Field>
        <Field label="Проверить на строке User-Agent" htmlFor="r-sample" className="sm:col-span-2" hint="Приблизительная проверка в браузере; точное совпадение определяет сервер">
          <div className="flex items-center gap-3">
            <Input id="r-sample" placeholder="Happ/1.5.0/ios" value={sample} onChange={(e) => setSample(e.target.value)} />
            {match !== null && <span className={`whitespace-nowrap text-sm ${match ? 'text-success' : 'text-muted-foreground'}`}>{match ? 'совпадает' : 'не совпадает'}</span>}
          </div>
        </Field>
        <Field label="Отдавать формат" htmlFor="r-format">
          <Select id="r-format" value={f.format} onChange={(e) => set('format', e.target.value as ClientFormat)}>
            {(Object.keys(FORMAT_LABEL) as ClientFormat[]).map((k) => <option key={k} value={k}>{FORMAT_LABEL[k]}</option>)}
          </Select>
        </Field>
        <label className="flex items-center justify-between gap-3 self-end pb-2 text-sm">
          Включено <Switch checked={f.enabled} onCheckedChange={(v) => set('enabled', v)} aria-label="Включено" />
        </label>
      </div>

      {templated && (
        <Field label="Свой шаблон для этих клиентов (необязательно)" error={err('template')} className="mt-4" hint="Пусто — общий шаблон из вкладки «Шаблоны»">
          <TemplateEditor format={f.format as 'mihomo' | 'singbox'} value={f.template} onChange={(v) => set('template', v)} rows={10} />
        </Field>
      )}

      <Field label="Дополнительные заголовки ответа" error={err('headers')} className="mt-4">
        <KeyValueEditor value={f.headers} onChange={(v) => set('headers', v)} />
      </Field>

      <div className="mt-4"><FormError message={save.error ? errorMessage(save.error) : null} /></div>
      <DialogFooter>
        <Button variant="outline" onClick={onClose}>Отмена</Button>
        <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Сохранение…' : 'Сохранить'}</Button>
      </DialogFooter>
    </form>
  )
}
