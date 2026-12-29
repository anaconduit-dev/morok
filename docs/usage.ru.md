[🇬🇧 English](usage) | [🇷🇺 Русский](usage.ru.md)

# Панель управления Xray с несколькими узлами — обзор

| Тема | Файл |
|---|---|
| Административная SPA: экраны, процесс разработки, встраивание | [frontend.ru.md](frontend.ru.md) |
| REST API с примерами `curl` | [rest-api-stage4.ru.md](rest-api-stage4.ru.md) |
| Узлы, inbound, outbound, каскады | [nodes-and-routing.ru.md](nodes-and-routing.ru.md) |
| Пользователи, группы доступа, трафик, ограничения устройств | [users-and-access.ru.md](users-and-access.ru.md) |
| Подписки `/<path>/{sub_token}` (path — настройка панели), правила User-Agent, заголовки | [subscriptions-and-ua.ru.md](subscriptions-and-ua.ru.md) |
| Агент, регистрация, PKI, протокол panel<->node | [agent-and-pki.ru.md](agent-and-pki.ru.md) |
| Эксплуатация: env, systemd, прокси, резервное копирование / восстановление, обновления | [ops-and-recovery.ru.md](ops-and-recovery.ru.md) |
| Выпуск релизов | [release.ru.md](release.ru.md) |

## Архитектура

```
 admin SPA / curl --HTTP--> control-plane (axum :HTTP_BIND_ADDR) --PostgreSQL
 VPN clients -/<path>/<token>-^        |
                                      | tonic gRPC :GRPC_BIND_ADDR  (mTLS, агент подключается сам)
                                      v
                    node-agent (на каждом узле) --127.0.0.1:10085--> xray-core (дочерний процесс)
                         \--> SQLite WAL (нужные пользователи, применённая конфигурация, неотправленный трафик)
```

| Путь | Назначение | Статус |
|---|---|---|
| `crates/common` | контракты `.proto` и общие типы | готово |
| `crates/node-agent` | агент на прокси-узлах | готово |
| `crates/control-plane` | PKI, компилятор, gRPC, REST, подписки | готово |
| `migrations/` | схема PostgreSQL (5 миграций) | готово |
| `frontend/` | React SPA, встроенная через `rust-embed` | готово |
| `deploy/` | systemd units, шаблоны env | готово |

## Быстрый запуск (одна панель, один узел)

```bash
# 1. PostgreSQL 16+ и база данных
createdb xray_panel

# 2. Конфигурация (.env исключён из git)
cp .env.example .env
xray-control-plane generate-secret          # -> APP_MASTER_KEY
xray-control-plane generate-secret          # -> JWT_SECRET
printf '%s\n' 'a long admin password' | xray-control-plane hash-password   # -> ADMIN_PASSWORD_HASH (кавычки сохранить)
$EDITOR .env
xray-control-plane check-config

# 3. Соберите административный интерфейс в бинарный файл (необязательно для режима только API), затем запустите
(cd frontend && npm ci && npm run build) && cargo build --release
# Запуск (применяет миграции, при первом запуске создаёт Root CA)
xray-control-plane serve

# 4. Войдите в систему, добавьте узел (ответ содержит команду установки)
# (или откройте http://127.0.0.1:8080 в браузере и авторизуйтесь)
curl -sS -c jar -H 'Content-Type: application/json' -H 'X-Requested-With: curl' \
  -d '{"username":"admin","password":"a long admin password"}' http://127.0.0.1:8080/api/v1/auth/login
curl -sS -b jar -H 'Content-Type: application/json' -H 'X-Requested-With: curl' \
  -d '{"name":"de-1"}' http://127.0.0.1:8080/api/v1/nodes
# 5. Выполните выведенную команду `curl ... | sudo bash` на сервере, затем установите Xray,
#    добавьте inbound, группу и пользователя -> см. rest-api-stage4.ru.md; sub_url пользователя — ссылка подписки.
```

## Окружение

В репозитории хранятся только `.env.example` и `deploy/node-agent.env.example`. Приоритет: флаги CLI > переменные окружения процесса > env-файл (`dotenvy`; явный путь через `--env-file` / `ENV_FILE`). Полный справочник и правила проверки: [ops-and-recovery.ru.md](ops-and-recovery.ru.md).

## Локальные проверки

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432/xray_test cargo test --workspace
```
