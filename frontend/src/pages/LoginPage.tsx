import { useId, useState, type FormEvent } from 'react'
import { Navigate, useLocation, useNavigate } from 'react-router-dom'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Field, FormError } from '@/components/common/Field'
import { useLogin, useMe } from '@/hooks/useAuth'
import { errorMessage } from '@/lib/errors'

function MorokLogo() {
  const uid = useId().replace(/:/g, '')
  const gradId = `morokGrad-${uid}`
  const glowId = `nodeGlow-${uid}`

  return (
    <div className="mx-auto mb-3 grid size-12 place-items-center overflow-hidden rounded-xl bg-slate-950 p-1.5 ring-1 ring-white/10">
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
          {/* Левое крыло */}
          <path d="M100 62 C86 58, 72 44, 24 16 C32 34, 48 44, 72 52" />
          <path d="M28 38 C38 50, 56 56, 78 60" />
          <path d="M36 62 C50 68, 68 70, 86 68" />
          <path d="M52 80 C66 84, 78 82, 92 76" />
          <path d="M52 44 L66 60 L74 74" strokeWidth="4.2" opacity="0.85" />

          {/* Правое крыло */}
          <path d="M140 62 C154 58, 168 44, 216 16 C208 34, 192 44, 168 52" />
          <path d="M212 38 C202 50, 184 56, 162 60" />
          <path d="M204 62 C190 68, 172 70, 154 68" />
          <path d="M188 80 C174 84, 162 82, 148 76" />
          <path d="M188 44 L174 60 L166 74" strokeWidth="4.2" opacity="0.85" />

          {/* Хвост */}
          <path d="M100 94 L88 114 L95 118 L106 98" />
          <path d="M110 98 L98 124 L106 128 L115 102" />
          <path d="M120 100 L111 128 L120 140 L129 128 Z" />
          <path d="M130 98 L142 124 L134 128 L125 102" />
          <path d="M140 94 L152 114 L145 118 L134 98" />

          {/* Голова и клюв */}
          <path d="M106 60 L114 38 C118 32, 130 33, 136 40 C139 40, 144 42, 146 46 C141 46, 135 46, 131 48 C131 53, 132 57, 136 62" />
          <path d="M124 41 L128 42" strokeWidth="5" />

          {/* Центральный узел */}
          <path d="M98 70 L120 94 L142 70" />
          <path d="M104 62 L134 90" />
          <path d="M136 62 L106 90" />
          <path d="M112 58 L120 66 L128 58" />
          <path d="M110 78 L120 68 L130 78" />
        </g>

        {/* Узлы сети */}
        <g fill="#7ef9ff" filter={`url(#${glowId})`}>
          <circle cx="52" cy="44" r="5" />
          <circle cx="66" cy="60" r="4.6" />
          <circle cx="74" cy="74" r="4.4" />
          <circle cx="188" cy="44" r="5" />
          <circle cx="174" cy="60" r="4.6" />
          <circle cx="166" cy="74" r="4.4" />
        </g>
      </svg>
    </div>
  )
}

export function LoginPage() {
  const me = useMe()
  const login = useLogin()
  const navigate = useNavigate()
  const location = useLocation()
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const from = (location.state as { from?: string } | null)?.from ?? '/'

  if (me.data) return <Navigate to={from} replace />

  const submit = (e: FormEvent) => {
    e.preventDefault()
    login.mutate({ username: username.trim(), password }, { onSuccess: () => navigate(from, { replace: true }) })
  }

  return (
    <div className="grid min-h-screen place-items-center p-4">
      <Card className="w-full max-w-sm">
        <CardContent className="p-6">
          <div className="mb-6 text-center">
            <MorokLogo />
            <h1 className="text-xl font-semibold">Morok</h1>
            <p className="mt-1 text-sm text-muted-foreground">Вход в панель управления</p>
          </div>
          <form onSubmit={submit} className="flex flex-col gap-4">
            <Field label="Логин" htmlFor="username">
              <Input id="username" autoComplete="username" autoFocus value={username} onChange={(e) => setUsername(e.target.value)} />
            </Field>
            <Field label="Пароль" htmlFor="password">
              <Input id="password" type="password" autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
            </Field>
            <FormError message={login.error ? errorMessage(login.error) : null} />
            <Button type="submit" disabled={login.isPending || !username || !password}>
              {login.isPending ? 'Вход…' : 'Войти'}
            </Button>
          </form>
        </CardContent>
      </Card>
    </div>
  )
}