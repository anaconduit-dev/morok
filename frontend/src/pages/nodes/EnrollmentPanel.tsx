import { CodeBlock } from '@/components/common/CopyButton'
import type { Enrollment } from '@/types/api'

/** One-time token and the commands that use it. The token is shown only once. */
export function EnrollmentPanel({ enrollment }: { enrollment: Enrollment }) {
  return (
    <div className="flex flex-col gap-4">
      <div className="rounded-md border border-warning/40 bg-warning/10 px-3 py-2 text-sm">
        Токен одноразовый, действует {enrollment.expires_in_minutes} мин и больше не будет показан. Сохраните команду сейчас.
      </div>
      {enrollment.install_command ? (
        <div>
          <p className="mb-1 text-sm font-medium">Установка на сервер (от root)</p>
          <CodeBlock value={enrollment.install_command} />
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">
          Автоустановка не настроена (на панели не задан <code>AGENT_DOWNLOAD_URL</code>). Установите <code>xray-node-agent</code> вручную и выполните команду ниже.
        </p>
      )}
      <div>
        <p className="mb-1 text-sm font-medium">Ручная регистрация</p>
        <CodeBlock value={enrollment.enroll_command} />
      </div>
      <div>
        <p className="mb-1 text-sm font-medium">Токен</p>
        <CodeBlock value={enrollment.token} />
      </div>
    </div>
  )
}
