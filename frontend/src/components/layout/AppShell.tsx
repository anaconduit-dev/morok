import { useState } from 'react'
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

export function AppShell() {
  const [open, setOpen] = useState(false)
  const me = useMe()
  const logout = useLogout()
  const { theme, toggle } = useTheme()

  return (
    <div className="min-h-screen md:flex">
      <header className="flex items-center justify-between border-b bg-card px-4 py-3 md:hidden">
        <span className="font-semibold">Xray Panel</span>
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
          <div className="hidden items-center gap-2 px-3 py-3 text-lg font-semibold md:flex">
            <span className="grid size-7 place-items-center rounded-md bg-primary text-sm text-primary-foreground">X</span>
            Xray Panel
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
