[🇬🇧 English](rest-api-stage4) | [🇷🇺 Русский](rest-api-stage4.ru.md)

# REST API (этап 4, часть 1) — добавьте в docs/nodes-and-routing.md / users-and-access.md либо оставьте отдельным файлом

Базовый путь: `/api/v1`. Во всех примерах предполагается:

```bash
PANEL=https://panel.example.com
# Cookie jar + CSRF-заголовок (обязателен для каждого запроса, кроме GET):
H=(-H 'Content-Type: application/json' -H 'X-Requested-With: curl')
```

Ошибки всегда имеют вид `{"error":{"code":"...","message":"..."}}`:
`400 invalid_request`, `401 unauthorized`, `403 forbidden` (отсутствует CSRF-заголовок), `404 not_found`, `409 conflict` (дубликаты, циклы каскадов, объекты, на которые ещё есть ссылки), `422 invalid_config` (изменение привело бы к некорректной конфигурации Xray), `429 rate_limited` (+ `Retry-After`).

## Аутентификация

```bash
# Вход: устанавливает сессионную cookie HttpOnly (12 ч). 10 попыток за 5 мин с одного IP.
curl -sS -c jar "${H[@]}" -X POST $PANEL/api/v1/auth/login \
  -d '{"username":"admin","password":"your password"}'

curl -sS -b jar $PANEL/api/v1/auth/me
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/auth/logout
```

Создайте хеш пароля командой `printf '%s\n' 'your password' | xray-control-plane hash-password` и задайте его в `ADMIN_PASSWORD_HASH`, **заключив значение в одинарные кавычки**.

## Узлы

```bash
# Создать узел. Ответ содержит одноразовый токен регистрации и команду установки.
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes -d '{"name":"de-1","traffic_multiplier":1.0}'
# -> {"node":{...},"enrollment":{"token":"enr_...","install_command":"curl -fsSL .../install/enr_... | sudo bash",...}}

curl -sS -b jar $PANEL/api/v1/nodes                          # list (online flag + runtime)
curl -sS -b jar $PANEL/api/v1/nodes/$NODE                    # one node
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/nodes/$NODE \
  -d '{"traffic_multiplier":1.5,"routing_config":[{"inbound_tag":["vless-reality"],"outbound_tag":"to-nl"}]}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/enrollment-token   # new token (old ones die)
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/revoke             # revoke certificate, drop stream
curl -sS -b jar $PANEL/api/v1/nodes/$NODE/config             # compiled base_config.json (read-only)
curl -sS -b jar "${H[@]}" -X POST "$PANEL/api/v1/nodes/$NODE/publish?force=true"
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/nodes/$NODE                  # 204; 409 if it is a cascade target

# Обновить ядро Xray на одном узле или на всех узлах онлайн (не указывайте node_ids)
# Настройки панели: публичный путь ссылок подписки (применяется немедленно; старый путь продолжает работать)
curl -sS -b jar $PANEL/api/v1/settings
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/settings -d '{"sub_path":"vpn/sub"}'
# удалить предыдущий путь (его ссылки начнут возвращать 404)
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/settings -d '{"sub_legacy_paths":[]}'
# Перезапустить Xray на узле (асинхронно; результат записывается в аудит)
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/xray/restart
# Версии, доступные на GitHub (кэш 30 мин; ?refresh=true повторно обращается к GitHub, не чаще раза в 30 с)
curl -sS -b jar $PANEL/api/v1/xray/releases | jq '.releases[:5]'
# Самый простой способ обновления: укажите только версию. Панель выбирает официальный файл
# для архитектуры каждого узла и получает его URL и SHA-256 из релиза GitHub.
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/xray/update -d '{"version":"25.1.1"}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/xray/update -d '{"version":"25.1.1"}'   # all online nodes
# Ручной режим (собственное зеркало / фиксированный хеш): укажите download_url и sha256 вместе
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/xray/update \
  -d '{"version":"25.1.1","download_url":"https://github.com/XTLS/Xray-core/releases/download/v25.1.1/Xray-linux-64.zip","sha256":"<sha256 of the zip>"}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/xray/update \
  -d '{"version":"25.1.1","download_url":"https://...zip","sha256":"..."}'
```

Установочный скрипт общедоступен, но требует токен: `GET /install/{token}` (404 для неизвестных, использованных или просроченных токенов; 20–30 запросов в минуту с IP). На панели должен быть задан `AGENT_DOWNLOAD_URL`.

## Входящие подключения (inbound)

```bash
# VLESS + Reality (оставьте private_key и short_ids пустыми, чтобы они были сгенерированы)
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/inbounds -d '{
  "tag":"vless-reality","protocol":"vless","listen_port":443,
  "transport":{"kind":"tcp"},
  "security":{"kind":"reality","dest":"www.example.com:443","server_names":["www.example.com"],"private_key":"","short_ids":[]},
  "public_host":"de-1.example.com","public_port":443}'

# VLESS через WebSocket + TLS, Trojan через gRPC, VMess через HTTPUpgrade, VLESS через XHTTP ...
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/inbounds -d '{
  "tag":"vless-ws","protocol":"vless","listen_port":8443,
  "transport":{"kind":"ws","path":"/ws","host":"cdn.example.com"},
  "security":{"kind":"tls","server_name":"cdn.example.com","certificate_file":"/etc/ssl/cert.pem","key_file":"/etc/ssl/key.pem","alpn":["http/1.1"]}}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/inbounds -d '{
  "tag":"trojan-grpc","protocol":"trojan","listen_port":9443,
  "transport":{"kind":"grpc","service_name":"svc"},
  "security":{"kind":"tls","server_name":"example.com","certificate_file":"/etc/ssl/cert.pem","key_file":"/etc/ssl/key.pem"}}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/inbounds -d '{
  "tag":"vless-xhttp","protocol":"vless","listen_port":10443,
  "transport":{"kind":"xhttp","path":"/x","mode":"auto"},
  "security":{"kind":"reality","dest":"www.example.com:443","server_names":["www.example.com"]}}'

curl -sS -b jar $PANEL/api/v1/nodes/$NODE/inbounds           # list (private key shown as ***)
curl -sS -b jar $PANEL/api/v1/inbounds/$INBOUND
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/inbounds/$INBOUND -d '{"enabled":false}'
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/inbounds/$INBOUND -d '{"regenerate_keys":true}'
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/inbounds/$INBOUND            # 204; 409 if cascades use it
```

Изменение, которое привело бы к некорректной конфигурации (повторяющийся tag/port, Reality поверх WebSocket, правило маршрутизации, указывающее на удалённый inbound и т. п.), отклоняется с кодом `422` *до* сохранения каких-либо данных.

## Исходящие подключения (outbound) и каскады

```bash
# Ретрансляция через inbound другого узла. Учётные данные должны принадлежать пользователю, имеющему доступ к целевому inbound.
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/outbounds -d '{
  "tag":"to-nl","kind":"cascade","target_inbound_id":"'$TARGET_INBOUND'",
  "settings":{"id":"11111111-1111-1111-1111-111111111111","flow":"xtls-rprx-vision"}}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/outbounds -d '{"tag":"block-ads","kind":"blackhole"}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/outbounds -d '{
  "tag":"warp","kind":"proxy","settings":{"protocol":"socks","settings":{"servers":[{"address":"127.0.0.1","port":40000}]}}}'

curl -sS -b jar $PANEL/api/v1/nodes/$NODE/outbounds          # credentials shown as ***
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/outbounds/$OUTBOUND -d '{"enabled":false}'
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/outbounds/$OUTBOUND
```

Каскад, образующий цикл (`A -> B -> A` или более длинный), отклоняется с ошибкой `409 cascade cycle between nodes: A -> B -> A`.

## Группы доступа

```bash
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/groups -d '{"name":"premium","inbound_ids":["'$INBOUND_1'","'$INBOUND_2'"]}'
curl -sS -b jar $PANEL/api/v1/groups
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/groups/$GROUP -d '{"inbound_ids":["'$INBOUND_1'"]}'   # заменяет весь набор
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/groups/$GROUP
```

Изменение состава группы запускает повторную синхронизацию затронутых узлов (участники сразу получают или теряют доступ).

## Пользователи

```bash
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users -d '{
  "username":"alice","traffic_limit_bytes":107374182400,"max_devices":3,"expire_in_days":30,
  "group_ids":["'$GROUP'"],"telegram_id":123456789}'
# -> {... "sub_url":"https://sub.example.com/s/<token>", "group_ids":[...], "status":"active"}

curl -sS -b jar "$PANEL/api/v1/users?search=ali&status=active&group_id=$GROUP&limit=50&offset=0"
curl -sS -b jar $PANEL/api/v1/users/$USER
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/users/$USER -d '{"traffic_limit_bytes":0,"expire_at":null,"max_devices":5}'
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/users/$USER                  # немедленно удаляется с узлов

curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/reset-traffic
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/extend -d '{"days":30}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/disable
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/enable
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/rotate-credentials  # новый UUID/пароль
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/rotate-sub-token    # старая ссылка перестаёт работать

# Массовая операция (максимум 1000): reset_traffic | enable | disable | extend (days) | delete | rotate_sub_token
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/bulk \
  -d '{"user_ids":["'$U1'","'$U2'"],"action":"extend","days":30}'
# -> {"processed":2,"failed":[]}
```

Правила статусов: вручную можно задавать только `active` / `disabled`. Состояниями `expired` / `traffic_exceeded` управляет система; они снимаются автоматически, когда изменение устраняет причину (новый `expire_at`, увеличение лимита, сброс трафика). Проверка срока действия выполняется каждую минуту.

## Инструменты и аудит

```bash
curl -sS -b jar $PANEL/api/v1/tools/reality-keys     # {"private_key","public_key","short_id"}
curl -sS -b jar $PANEL/api/v1/tools/uuid
curl -sS -b jar "$PANEL/api/v1/tools/short-id?bytes=8"
curl -sS -b jar "$PANEL/api/v1/tools/password?bytes=18"
curl -sS -b jar "$PANEL/api/v1/audit?entity_type=user&limit=100"
```

## Проверки доступности

`GET /healthz` (проверка работоспособности процесса) и `GET /readyz` (доступность базы данных + PKI; иначе `503`).

## Настройки подписок и правила User-Agent

```bash
curl -sS -b jar $PANEL/api/v1/subscription/settings          # incl. "defaults": the built-in templates
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/subscription/settings -d '{
  "brand_name":"My VPN","support_url":"https://t.me/my_support","profile_update_interval_h":6,
  "app_links":{"happ":"https://www.happ.su/","hiddify":"https://hiddify.com/","v2rayng":"https://github.com/2dust/v2rayNG/releases"},
  "custom_headers":{"Support-Url":"https://t.me/my_support","Profile-Web-Page-Url":"https://my.example.com"}}'

# Шаблоны: null или "" сбрасывает значение на встроенный шаблон. Синтаксис проверяется перед сохранением (422 с ошибкой парсера).
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/subscription/validate-template \
  -d '{"format":"mihomo","template":"proxies:\n  {{PROXIES}}\n"}'
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/subscription/settings \
  -d '{"singbox_template": null, "mihomo_template": "mixed-port: 7890\nproxies:\n  {{PROXIES}}\nproxy-groups:\n  - name: PROXY\n    type: select\n    proxies:\n      {{PROXY_NAMES}}\nrules:\n  - MATCH,PROXY\n"}'

# Правила User-Agent (сначала меньший номер приоритета; действует первое совпадение)
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/subscription/ua-rules -d '{
  "priority":10,"match_kind":"regex","pattern":"^MyApp/\\d+","format":"singbox",
  "headers":{"Routing-Url":"https://example.com/routing.json"}}'
curl -sS -b jar $PANEL/api/v1/subscription/ua-rules
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/subscription/ua-rules/$RULE -d '{"enabled":false}'
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/subscription/ua-rules/$RULE

# Предварительный просмотр ответа для пользователя (или заданного User-Agent); данные не записываются в журнал
curl -sS -b jar "$PANEL/api/v1/subscription/preview?user_id=$USER&format=mihomo"
curl -sS -b jar -G "$PANEL/api/v1/subscription/preview" --data-urlencode "user_id=$USER" --data-urlencode "user_agent=Happ/1.5.0"
```

Пользовательские заголовки должны быть корректными HTTP-заголовками; `Content-Type`, `Content-Length`, `Content-Encoding`, `Transfer-Encoding`, `Connection`, `Host`, `Set-Cookie` и `Subscription-Userinfo` зарезервированы (отклоняются с кодом 400). Заголовки правила переопределяют глобальные заголовки с тем же именем.

## Статистика панели

```bash
curl -sS -b jar $PANEL/api/v1/stats/overview
# {"nodes":{"total":3,"online":2,"degraded":0,"offline":1,"pending":0,"revoked":0,"connected":2},
#  "users":{"total":120,"active":110,"disabled":2,"expired":6,"traffic_exceeded":2,"online_now":17},
#  "traffic":{"today_bytes":...,"yesterday_bytes":...,"month_bytes":...}}
curl -sS -b jar "$PANEL/api/v1/stats/traffic-daily?days=30"   # по дням UTC: исходящий/входящий/оплачиваемый объём в байтах
```

Значения трафика указаны в *оплачиваемых* байтах (исходные байты, умноженные на коэффициент соответствующего узла) и сгруппированы по дням UTC. Поэтому «сегодня» и «вчера» — календарные дни UTC, а не скользящие 24-часовые интервалы.

## Публичные endpoints (без cookie)

| Путь | Назначение |
|---|---|
| `GET /<path>/{sub_token}` | подписка; `<path>` — настройка панели, по умолчанию `s` (см. `subscriptions-and-ua.ru.md`) |
| `GET /settings`, `PATCH /settings` | настройки панели (путь ссылок подписки) |
| `GET /install/{token}` | установочный скрипт узла |
| `GET /healthz`, `GET /readyz` | проверки доступности |
