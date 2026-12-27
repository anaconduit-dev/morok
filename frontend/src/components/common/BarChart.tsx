import { formatBytes } from '@/lib/format'
import type { DailyPoint } from '@/types/api'

/** Dependency-free SVG bar chart of billed traffic per UTC day. */
export function BarChart({ data }: { data: DailyPoint[] }) {
  const max = Math.max(1, ...data.map((d) => d.billed_bytes))
  const W = 640
  const H = 160
  const gap = 4
  const bw = data.length > 0 ? Math.max(2, (W - gap * (data.length - 1)) / data.length) : 0
  return (
    <div>
      <svg viewBox={`0 0 ${W} ${H + 20}`} className="w-full" role="img" aria-label="Трафик по дням">
        {data.map((d, i) => {
          const h = Math.max(1, (d.billed_bytes / max) * H)
          const x = i * (bw + gap)
          return (
            <g key={d.day}>
              <rect x={x} y={H - h} width={bw} height={h} rx={2} className="fill-primary/80">
                <title>{`${d.day}: ${formatBytes(d.billed_bytes)}`}</title>
              </rect>
            </g>
          )
        })}
        {data.length > 0 && (
          <>
            <text x={0} y={H + 14} className="fill-muted-foreground text-[10px]">{data[0].day.slice(5)}</text>
            <text x={W} y={H + 14} textAnchor="end" className="fill-muted-foreground text-[10px]">{data[data.length - 1].day.slice(5)}</text>
          </>
        )}
      </svg>
      <p className="mt-1 text-xs text-muted-foreground">Максимум за день: {formatBytes(max)}</p>
    </div>
  )
}
