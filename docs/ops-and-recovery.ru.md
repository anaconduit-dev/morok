[🇬🇧 English](ops-and-recovery) | [🇷🇺 Русский](ops-and-recovery.ru.md)

# Эксплуатация и восстановление

## Переменные окружения

### Control plane

Команда `xray-control-plane check-config` проверяет все перечисленные ниже параметры и сразу сообщает **обо всех** обнаруженных проблемах.

| Переменная | По умолчанию | Назначение / проверка |
|---|---|---|
| `DATABASE_URL` | - | DSN PostgreSQL 16+ (`postgres://` / `postgresql://`) |
| `HTTP_BIND_ADDR` | `127.0.0.1:8080` | административный API и SPA, подписки (`/<path>/<token>`, см. настройки панели), `/install/*`, `/healthz`, `/readyz` |
| `GRPC_BIND_ADDR` | `0.0.0.0:8443` | gRPC для узлов (mTLS) |
| `PUBLIC_GRPC_HOST` / `PUBLIC_GRPC_PORT` | - / `443` | домен/порт, к которому подключаются узлы; включается в SAN сертификата сервера |
| `PUBLIC_GRPC_FALLBACK_IPS` | пусто | IP через запятую: SAN сертификата + резервные адреса подключения |
| `ENROLLMENT_TTL_MINUTES` | `60` | 1–10080 |
| `JWT_SECRET` | - | не менее 32 байт; подписывает сессионную cookie администратора |
| `APP_MASTER_KEY` | - | ровно 32 байта (64 hex-символа или base64); шифрует секреты в БД |
| `ADMIN_USER`, `ADMIN_PASSWORD_HASH` | - | хеш Argon2id; **заключайте его в одинарные кавычки** (содержит `$`) |
| `SUB_BASE_URL` | - | публичная базовая часть ссылок подписки |
| `PUBLIC_PANEL_URL` | `SUB_BASE_URL` | публичный URL панели (команда установки, cookie с атрибутом `Secure` при https) |
| `TRUST_PROXY_HEADERS` | `false` | учитывать `X-Forwarded-For` / `X-Real-IP` (только при работе за вашим прокси) |
| `AGENT_DOWNLOAD_URL` | пусто | https URL бинарного файла агента для установщика; `{arch}` = `uname -m` |
| `AGENT_SHA256` | пусто | необязательная контрольная сумма (используйте, если URL не содержит `{arch}`) |
| `GITHUB_TOKEN` | пусто | необязательный токен GitHub API (список версий Xray); позволяет превысить анонимный лимит 60 запросов в час |
| `XRAY_RELEASES_URL` | `https://api.github.com/repos/XTLS/Xray-core/releases` | endpoint списка релизов (https); меняйте только для использования зеркала |
| `LOG_FORMAT`, `RUST_LOG` | `text`, `info` | настройки `tracing` |

Значения-заполнители (`CHANGE_ME`) отклоняются.

### Агент узла

Приоритет: флаг CLI > переменная окружения процесса > env-файл (`--env-file` / `ENV_FILE`, иначе `./.env`).

| Переменная / флаг | По умолчанию | Примечания |
|---|---|---|
| `NODE_DATA_DIR` / `--data-dir` | `/var/lib/xray-node-agent` | PKI, SQLite, конфигурация Xray |
| `XRAY_API_ADDR` / `--xray-api-addr` | `127.0.0.1:10085` | должен быть адресом сокета |
| `XRAY_BIN_DIR` / `--xray-bin-dir` | `<data_dir>/bin` | `xray-<ver>`, символьная ссылка `current`, geo-файлы |
| `SYNC_INTERVAL_SECS` / `--sync-interval-secs` | `300` | минимум 30 |
| `LOG_FORMAT`, `RUST_LOG` | `text`, `info` | |

`enroll`: `ENROLL_TOKEN` / `--token`, `PANEL_ENDPOINTS` / `--endpoint`, `--ca-cert-file`, `--hostname`, `--force`.

### Frontend (этап 5)

`VITE_API_BASE_URL` — только для dev-сервера (укажите в `frontend/.env.local`); production-сборка использует тот же origin и встроена в бинарный файл control-plane. См. [frontend.ru.md](frontend.ru.md).

## Команды control-plane

| Команда | Назначение |
|---|---|
| `serve` | применить миграции, загрузить/создать PKI, запустить gRPC + HTTP; при SIGTERM сначала закрываются потоки агентов |
| `migrate` | применить миграции и завершить работу |
| `check-config` | проверить конфигурацию окружения |
| `generate-secret` | 32 случайных байта (hex) |
| `hash-password` | хеш Argon2id для пароля, прочитанного из stdin |
| `create-node --name N [--ca-out FILE]` | вспомогательная команда первоначальной настройки (REST API выполняет то же самое) |

## systemd

Unit-файлы: `deploy/systemd/xray-control-plane.service`, `deploy/systemd/xray-node-agent.service` (`EnvironmentFile=`, `Restart=always`, `RestartSec=5s`, `TimeoutStopSec=30s`, `NoNewPrivileges=true`, `ProtectSystem=strict`, ограниченный `ReadWritePaths=`).

```bash
# panel
install -m 0755 xray-control-plane /usr/local/bin/
install -d -m 0750 /etc/xray-control-plane
install -m 0600 .env /etc/xray-control-plane/control-plane.env
install -m 0644 deploy/systemd/xray-control-plane.service /etc/systemd/system/
systemctl daemon-reload && systemctl enable --now xray-control-plane
journalctl -u xray-control-plane -f

# node: normally done by the install script (GET /install/<token>)
```

Работой Xray на узле управляет агент: никогда не запускайте отдельный `xray.service` одновременно с `xray-node-agent.service`. Чтобы использовать постоянного системного пользователя вместо `DynamicUser`, создайте его, выполните `chown` каталога состояния и замените `DynamicUser=yes` на `User=` / `Group=`.

## Reverse proxy

* **HTTP** (`HTTP_BIND_ADDR`, по умолчанию loopback) размещается за прокси, завершающим TLS. Устанавливайте `TRUST_PROXY_HEADERS=true` *только* в этом случае; прокси должен перезаписывать `X-Forwarded-For`:

  ```nginx
  server {
    listen 443 ssl http2;
    server_name panel.example.com sub.example.com;
    location / {
      proxy_pass http://127.0.0.1:8080;
      proxy_set_header Host $host;
      proxy_set_header X-Forwarded-For $remote_addr;   # overwrite, never append
      proxy_set_header X-Real-IP $remote_addr;
    }
  }
  ```
* Проксируйте весь сайт (`location /`): путь подписки можно менять во время работы, поэтому правило прокси только для фиксированного пути, например `/s/`, перестанет работать после изменения.
* **gRPC** (`GRPC_BIND_ADDR`) должен поступать на панель как обычный TCP-трафик: клиентские сертификаты узлов проверяет сама панель. Не завершайте TLS перед ней. В nginx используйте `stream { ... }` (`ssl_preread` + `proxy_pass`) либо просто откройте порт.
* В административном API нет CORS; для операций записи требуется заголовок `X-Requested-With` (защита от CSRF). Раздавайте SPA с того же origin (на этапе 5 она встраивается в приложение).

## Мониторинг и наблюдаемость

* `GET /healthz` — проверка работоспособности процесса; `GET /readyz` — доступность PostgreSQL и загруженность PKI (иначе 503).
* Журналы: `tracing`, `LOG_FORMAT=json` для систем сбора логов. Важные события: подключения / отключения узлов, принятие / отклонение конфигурации, дельты пользователей, превышения лимита трафика, ошибки 5xx подписок.
* Аудит: `GET /api/v1/audit` (действия администратора, события узлов, истечение сроков, предупреждения об ограничении устройств).
* Состояние узлов: `GET /api/v1/nodes` (`online`, `status`, `last_config_error`, `runtime`).
* Очистка (ежечасно): удаляются старые маркеры пакетов трафика (старше 30 дней) и журналы доступа к подпискам (старше 30 дней).

## Резервное копирование

Что необходимо сохранять и почему:

| Объект | Где находится | Примечания |
|---|---|---|
| База PostgreSQL | панель | все данные: пользователи, узлы, inbound, трафик, **зашифрованные** ключи CA / сервера / Reality |
| `APP_MASTER_KEY` | `.env` | **без него зашифрованные данные невозможно восстановить** (см. ниже) |
| `JWT_SECRET`, `ADMIN_PASSWORD_HASH` | `.env` | их потеря только завершит сеансы администраторов / потребует создать новый хеш пароля |
| `NODE_DATA_DIR` узла | каждый узел | необязательно: неотправленные пакеты трафика; сертификаты (их можно выпустить повторно) |

**Храните `APP_MASTER_KEY` отдельно от дампов базы данных** (в менеджере паролей / secret store). Дамп вместе с ключом позволяет восстановить систему целиком; один дамп не позволяет восстановить секреты.

```bash
# nightly logical backup (consistent snapshot, compressed custom format)
pg_dump --format=custom --no-owner --file=/backup/xray_panel-$(date -u +%F).dump "$DATABASE_URL"
# keep e.g. 14 dailies; copy off-host and encrypt (age / gpg) before it leaves the machine
find /backup -name 'xray_panel-*.dump' -mtime +14 -delete
```

Для восстановления на определённый момент времени используйте встроенное архивирование WAL PostgreSQL / `pg_basebackup`; панель не хранит состояние за пределами базы данных. Проверяйте резервные копии: ежемесячно восстанавливайте последний дамп во временную базу и выполняйте для неё `xray-control-plane check-config` + `migrate`.

## Восстановление

### Потерян сервер панели (дамп базы и ключ доступны)

```bash
createdb xray_panel
pg_restore --no-owner --dbname=xray_panel /backup/xray_panel-YYYY-MM-DD.dump
# install the binary, restore .env with the SAME APP_MASTER_KEY, then:
xray-control-plane check-config
systemctl start xray-control-plane      # migrations run automatically; PKI is loaded from the DB
```

* Агенты переподключатся самостоятельно: они доверяют **Root CA**, восстановленному вместе с базой данных, поэтому повторная регистрация узлов не требуется. Направьте DNS (`PUBLIC_GRPC_HOST`) на новый сервер.
* Если у нового сервера другое публичное имя/IP, задайте новые значения `PUBLIC_GRPC_HOST` / `PUBLIC_GRPC_FALLBACK_IPS` *до* запуска: сертификат сервера будет автоматически перевыпущен при изменении набора SAN. (Узлы сохраняют список адресов подключения, поэтому старое имя должно продолжать разрешаться через DNS либо узлы нужно перерегистрировать с `enroll --force`.)
* Допустимо использовать резервную копию, которая старше состояния узлов: агенты сообщат свои sequence/revision, а панель синхронизирует их (`FullUserSync`, отправка конфигурации). Трафик, учтённый после создания резервной копии, будет потерян.

### Утерян `APP_MASTER_KEY`

Зашифрованные столбцы невозможно прочитать: ключ Root CA, ключ сервера, приватные ключи Reality, пароли пользователей, учётные данные каскадов. Порядок восстановления:

1. Создайте новый ключ, очистите `pki_root_ca` / `pki_server_certs` (удалите строки) -> при запуске будет создан новый Root CA.
2. Каждый узел должен пройти **повторную регистрацию** (новый токен, `enroll --force`): старый CA утрачен.
3. Создайте новые ключи Reality (`PATCH` inbound с `{"regenerate_keys": true}`), перевыпустите учётные данные пользователей (`rotate-credentials`) и каскадов; клиентские конфигурации изменятся.

Поэтому обращайтесь с этим ключом так же внимательно, как с защищаемым им ключом CA.

### База данных утрачена, резервной копии нет

На панели восстановить данные невозможно. Узлы продолжают работать с последней конфигурацией и пользователями, пока панель недоступна; после создания новой базы повторно создайте узлы (`create-node`), зарегистрируйте их и заново создайте inbound / группы / пользователей. Делайте резервные копии.

### Узел потерян / диск заменён

* Самый простой вариант: подготовьте сервер, создайте новый токен регистрации для *того же* узла (`POST /nodes/{id}/enrollment-token`) и запустите установочный скрипт. Панель отправит настройки версии Xray, конфигурацию и пользователей; неотправленный трафик с неисправного диска будет потерян.
* Если потеряна только база агента (`agent.sqlite`), агент запустится с revision 0 и sequence 0 и будет полностью синхронизирован; для повторного подключения достаточно сертификатов из `pki/`.
* При компрометации узла выполните `POST /nodes/{id}/revoke`, затем замените всё, что могло стать известно злоумышленнику (учётные данные пользователей его inbound, ключи Reality его inbound, учётные данные каскадов).

### Истечение срока действия сертификата

Сертификаты узлов действуют 365 дней; сертификат сервера автоматически обновляется за 30 дней до истечения (изменение применяется при следующем перезапуске). Обновите сертификаты узлов повторной регистрацией (`POST /nodes/{id}/enrollment-token`, `enroll --force`) до истечения срока; просроченный узел не сможет подключиться, пока не будет зарегистрирован повторно.

## Обновление

1. Создайте резервную копию (база данных + убедитесь, что ключ также сохранён).
2. Сначала соберите frontend (`cd frontend && npm ci && npm run build`), чтобы новый бинарный файл содержал соответствующий интерфейс; затем замените бинарный файл и выполните `systemctl restart xray-control-plane` (миграции применяются при запуске и выполняются только вперёд: чтобы откатить бинарный файл после миграции, восстановите дамп, созданный до обновления).
3. Агенты совместимы между patch-релизами (`PROTOCOL_VERSION` в `xray_common::consts`); обновите узлы повторным запуском установщика либо заменой `/usr/local/bin/xray-node-agent` и перезапуском.
4. Ядра Xray: `POST /api/v1/nodes/xray/update` (при сбое выполняется автоматический откат).

## CI

`.github/workflows/ci.yml`: fmt, check, clippy (`-D warnings`), тесты; миграции на PostgreSQL 16 (если существуют `migrations/*.sql`); frontend `tsc` / lint / build (если существует `frontend/package.json`); сборка релиза. Добавьте `TEST_DATABASE_URL` в задачу Rust, чтобы запускать тесты базы данных в CI:

```yaml
    services:
      postgres:
        image: postgres:16
        env: { POSTGRES_PASSWORD: postgres, POSTGRES_DB: xray_test }
        ports: ["5432:5432"]
    env:
      TEST_DATABASE_URL: postgres://postgres:postgres@127.0.0.1:5432/xray_test
```
