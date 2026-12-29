import { useId, useState } from 'react'
import { NavLink, Outlet } from 'react-router-dom'
import { Layers, LayoutDashboard, Link2, LogOut, Menu, Moon, ScrollText, Server, Settings, Sun, Users, X } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { useLogout, useMe } from '@/hooks/useAuth'
import { useTheme } from '@/hooks/useTheme'
import { cn } from '@/lib/utils'

const NAV = [
  { to: '/', label: 'Дашборд', icon: LayoutDashboard, end: true },
  { to: '/nodes', label: 'Ноды', icon: Server, end: false },
  { to: '/groups', label: 'Группы доступа', icon: Layers, end: false },
  { to: '/users', label: 'Пользователи', icon: Users, end: false },
  { to: '/subscription', label: 'Подписки', icon: Link2, end: false },
  { to: '/audit', label: 'Журнал', icon: ScrollText, end: false },
  { to: '/settings', label: 'Настройки', icon: Settings, end: false },
]

function MorokMark({ className }: { className?: string }) {
  const uid = useId().replace(/:/g, '')
  const gradId = `morokShellGrad-${uid}`
  const glowId = `morokShellGlow-${uid}`

  return (
    <span
      className={cn(
        'grid shrink-0 place-items-center overflow-hidden rounded-md bg-slate-950 p-1 ring-1 ring-white/10',
        className,
      )}
    >
      <svg
        viewBox="0 0 240 160"
        className="h-full w-full"
        fill="none"
        aria-label="Morok"
        role="img"
      >
        <defs>
          <linearGradient
            id={gradId}
            x1="120"
            y1="12"
            x2="120"
            y2="142"
            gradientUnits="userSpaceOnUse"
          >
            <stop offset="0%" stopColor="#22f2e2" />
            <stop offset="45%" stopColor="#38bdf8" />
            <stop offset="78%" stopColor="#8b5cf6" />
            <stop offset="100%" stopColor="#22f2e2" />
          </linearGradient>

          <filter id={glowId} x="-40%" y="-40%" width="180%" height="180%">
            <feGaussianBlur stdDeviation="2.4" result="blur" />
            <feMerge>
              <feMergeNode in="blur" />
              <feMergeNode in="SourceGraphic" />
            </feMerge>
          </filter>
        </defs>

        <g
          stroke={`url(#${gradId})`}
          strokeWidth="6.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M100 62 C86 58, 72 44, 24 16 C32 34, 48 44, 72 52" />
          <path d="M28 38 C38 50, 56 56, 78 60" />
          <path d="M36 62 C50 68, 68 70, 86 68" />
          <path d="M52 80 C66 84, 78 82, 92 76" />
          <path d="M52 44 L66 60 L74 74" strokeWidth="4.2" opacity="0.85" />

          <path d="M140 62 C154 58, 168 44, 216 16 C208 34, 192 44, 168 52" />
          <path d="M212 38 C202 50, 184 56, 162 60" />
          <path d="M204 62 C190 68, 172 70, 154 68" />
          <path d="M188 80 C174 84, 162 82, 148 76" />
          <path d="M188 44 L174 60 L166 74" strokeWidth="4.2" opacity="0.85" />

          <path d="M100 94 L88 114 L95 118 L106 98" />
          <path d="M110 98 L98 124 L106 128 L115 102" />
          <path d="M120 100 L111 128 L120 140 L129 128 Z" />
          <path d="M130 98 L142 124 L134 128 L125 102" />
          <path d="M140 94 L152 114 L145 118 L134 98" />

          <path d="M106 60 L114 38 C118 32, 130 33, 136 40 C139 40, 144 42, 146 46 C141 46, 135 46, 131 48 C131 53, 132 57, 136 62" />
          <path d="M124 41 L128 42" strokeWidth="5" />

          <path d="M98 70 L120 94 L142 70" />
          <path d="M104 62 L134 90" />
          <path d="M136 62 L106 90" />
          <path d="M112 58 L120 66 L128 58" />
          <path d="M110 78 L120 68 L130 78" />
        </g>

        <g fill="#7ef9ff" filter={`url(#${glowId})`}>
          <circle cx="52" cy="44" r="5" />
          <circle cx="66" cy="60" r="4.6" />
          <circle cx="74" cy="74" r="4.4" />
          <circle cx="188" cy="44" r="5" />
          <circle cx="174" cy="60" r="4.6" />
          <circle cx="166" cy="74" r="4.4" />
        </g>
      </svg>
    </span>
  )
}

export function AppShell() {
  const [open, setOpen] = useState(false)
  const me = useMe()
  const logout = useLogout()
  const { theme, toggle } = useTheme()

  return (
    <div className="min-h-screen md:flex">
      <header className="flex items-center justify-between border-b bg-card px-4 py-3 md:hidden">
        <div className="flex items-center gap-2 font-semibold">
          <MorokMark className="size-7" />
          <span>Morok</span>
        </div>
        <Button variant="ghost" size="icon" aria-label="Меню" onClick={() => setOpen((v) => !v)}>
          {open ? <X /> : <Menu />}
        </Button>
      </header>

      <aside
        className={cn(
          'w-full shrink-0 border-r bg-card md:sticky md:top-0 md:block md:h-screen md:w-60',
          open ? 'block' : 'hidden',
        )}
      >
        <div className="flex h-full flex-col p-3">
          <div className="hidden items-center gap-2.5 px-3 py-3 text-lg font-semibold md:flex">
            <MorokMark className="size-8" />
            <span>Morok</span>
          </div>
          <nav className="mt-2 flex flex-1 flex-col gap-1">
            {NAV.map(({ to, label, icon: Icon, end }) => (
              <NavLink
                key={to}
                to={to}
                end={end}
                onClick={() => setOpen(false)}
                className={({ isActive }) =>
                  cn(
                    'flex items-center gap-3 rounded-md px-3 py-2 text-sm font-medium transition-colors hover:bg-muted',
                    isActive && 'bg-muted text-primary',
                  )
                }
              >
                <Icon className="size-4" />
                {label}
              </NavLink>
            ))}
          </nav>
          <div className="mt-2 flex items-center justify-between gap-2 border-t px-2 pt-3">
            <span className="truncate text-sm text-muted-foreground" title={me.data?.username}>
              {me.data?.username}
            </span>
            <div className="flex gap-1">
              <Button variant="ghost" size="icon" aria-label="Сменить тему" onClick={toggle}>
                {theme === 'dark' ? <Sun /> : <Moon />}
              </Button>
              <Button variant="ghost" size="icon" aria-label="Выйти" disabled={logout.isPending} onClick={() => logout.mutate()}>
                <LogOut />
              </Button>
            </div>
          </div>
        </div>
      </aside>

      <main className="min-w-0 flex-1 p-4 md:p-8">
        <div className="mx-auto max-w-6xl">
          <Outlet />
        </div>
      </main>
    </div>
  )
}