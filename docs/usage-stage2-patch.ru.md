[🇬🇧 English](usage-stage2-patch) | [🇷🇺 Русский](usage-stage2-patch.ru.md)

# Применить к docs/usage.ru.md

1. В таблице рабочей области замените строку node-agent на:
   | `crates/node-agent` | агент на прокси-узлах | **этап 2 завершён** |
2. Добавьте после раздела «Содержимое этапа 1»:

## Содержимое этапа 2 (`crates/node-agent`)

`cli`/`config`/`logging` (env-файл + CLI), `enroll` + `pki` (локальный ключ, CSR, идентификация mTLS), `storage/` (SQLite WAL: пользователи, состояние, буфер трафика, встроенные миграции), `xray/` (пути, вспомогательные бинарные файлы, локальный gRPC-клиент, watchdog-supervisor), `apply/` (ApplyBaseConfig, дельты пользователей / полная синхронизация / восстановление, UpdateXrayCore с откатом), `traffic/` (сборщик, отчёт о подключениях), `control/` (переподключающийся клиент ControlStream, цикл сессии, обработчики сообщений), `run` (связывание компонентов и корректное завершение работы). Подробности: [agent-and-pki.ru.md](agent-and-pki.ru.md).
