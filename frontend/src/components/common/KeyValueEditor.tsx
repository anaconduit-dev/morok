import { Plus, Trash2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'

export interface Pair { key: string; value: string }

export const pairsFromRecord = (r: Record<string, string>): Pair[] => Object.entries(r).map(([key, value]) => ({ key, value }))

/** Later duplicates win; blank keys are dropped. */
export function recordFromPairs(pairs: Pair[]): Record<string, string> {
  const out: Record<string, string> = {}
  for (const { key, value } of pairs) {
    const k = key.trim()
    if (k) out[k] = value
  }
  return out
}

interface Props {
  value: Pair[]
  onChange: (pairs: Pair[]) => void
  keyPlaceholder?: string
  valuePlaceholder?: string
}

export function KeyValueEditor({ value, onChange, keyPlaceholder = 'Заголовок', valuePlaceholder = 'Значение' }: Props) {
  const set = (i: number, patch: Partial<Pair>) => onChange(value.map((p, idx) => (idx === i ? { ...p, ...patch } : p)))
  return (
    <div className="flex flex-col gap-2">
      {value.map((p, i) => (
        <div key={i} className="flex gap-2">
          <Input value={p.key} placeholder={keyPlaceholder} onChange={(e) => set(i, { key: e.target.value })} className="flex-1" />
          <Input value={p.value} placeholder={valuePlaceholder} onChange={(e) => set(i, { value: e.target.value })} className="flex-[2]" />
          <Button variant="ghost" size="icon" aria-label="Удалить строку" onClick={() => onChange(value.filter((_, idx) => idx !== i))}>
            <Trash2 />
          </Button>
        </div>
      ))}
      <div>
        <Button variant="outline" size="sm" onClick={() => onChange([...value, { key: '', value: '' }])}>
          <Plus /> Добавить
        </Button>
      </div>
    </div>
  )
}
