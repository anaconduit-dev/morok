[🇬🇧 English](nodes-and-routing) | [🇷🇺 Русский](nodes-and-routing.ru.md)

# Узлы, inbound, outbound и каскады

Примеры REST API (создание / получение списка / обновление / удаление узлов, inbound, outbound и каскадов): [rest-api-stage4.ru.md](rest-api-stage4.ru.md). На этой странице описаны модель и лежащие в её основе правила.

## Жизненный цикл узла

1. `POST /nodes` -> узел (`pending`) + одноразовый токен регистрации + команда установки.
2. На сервере выполните `curl -fsSL https://<panel>/install/<token> | sudo bash` (или `xray-node-agent enroll`). Агент получает сертификат, подключается и отображается как `degraded`, пока Xray не установлен.
3. `POST /nodes/{id}/xray/update` устанавливает ядро Xray (достаточно передать `{"version": "..."}`: панель определяет файл релиза для архитектуры узла и его SHA-256 на GitHub); добавьте inbound; панель компилирует и отправляет `base_config.json`; узел переходит в `online`.
4. Срок действия сертификатов — 365 дней. До истечения срока создайте новый токен регистрации и выполните `enroll --force` (автоматическое продление пока не реализовано).
5. `POST /nodes/{id}/revoke` немедленно блокирует узел; `DELETE /nodes/{id}` удаляет его (операция отклоняется, если на него ссылается каскад другого узла).

## Схема (миграции `0001`–`0005`)

| Миграция | Таблицы |
|---|---|
| `0001_pki_and_nodes` | `pki_root_ca`, `pki_server_certs`, `nodes`, `node_enrollment_tokens` |
| `0002_inbounds_outbounds` | `node_inbounds`, `node_outbounds`, `node_config_revisions` |
| `0003_access_groups_and_users` | `access_groups`, `access_group_inbounds`, `users`, `user_access_groups` |
| `0004_traffic_and_subscriptions` | `node_user_traffic_daily`, `node_traffic_batches_seen`, `subscription_settings`, `subscription_ua_rules`, `subscription_access_logs` |
| `0005_audit_logs` | `audit_logs` |

Удаление inbound, на который ссылается каскадный outbound, блокируется базой данных (`ON DELETE RESTRICT`); REST-слой (stage 4) сообщает, какие outbound ссылаются на него. Связи пользователей с группами доступа удаляются каскадно, поэтому REST-слой должен отправить `REMOVE` для затронутых пользователей до удаления.

## Компилятор (`compiler/`)

Чистые функции, детерминированный результат (отсортированные теги, стабильный порядок ключей), SHA-256 форматированного JSON.

Всегда генерируются: `log`, `api` (HandlerService, StatsService), `stats`, `policy` (счётчики user uplink/downlink/online), inbound dokodemo `api-in` на `127.0.0.1:<nodes.api_port>`, направленный в `api`, outbound `direct` (первый, по умолчанию) и `block`. Зарезервированные теги: `api`, `api-in`, `direct`, `block`.

Ошибки проверки (`CompileError`): повторяющийся тег (inbound и outbound используют одно пространство имён в пределах узла), зарезервированный тег, повторяющийся порт (включая API-порт), правило маршрутизации с неизвестным inbound/outbound, Reality для транспорта, отличного от tcp/grpc/xhttp, Reality без dest / serverNames / shortIds, цель каскада без `public_host`, отсутствующие учётные данные каскада.

Настройки протоколов inbound: vless `{"decryption":"none"}`, vmess, trojan, shadowsocks `{"network":"tcp,udp"}`; дополнительные параметры администратора из `protocol_settings` объединяются, `clients` всегда равен `[]`.

Каскадный outbound (`kind = 'cascade'`) указывает на `target_inbound_id`; адрес/порт берутся из `public_host` / `public_port` целевого inbound (`listen_port` используется по умолчанию); настройки потока — это *клиентская сторона* целевого inbound (для Reality: открытый ключ, первый serverName и shortId, fingerprint). Учётные данные хранятся в `settings`: `{"id": "<uuid>", "flow": "xtls-rprx-vision"}` (vless/vmess) или `{"password": "...", "method": "..."}`; `id` и `password` зашифрованы в базе данных. Учётные данные должны принадлежать пользователю, имеющему доступ к целевому inbound.

Маршрутизация (`nodes.routing_config`): упорядоченный список `[ {"inbound_tag": [...], "domain": [...], "ip": [...], "outbound_tag": "to-b"} ]`, размещаемый после правила API; трафик, не совпавший ни с одним правилом, направляется в `direct`.

## Защита от циклов

Вершины графа — узлы; включённый каскадный outbound узла A, направленный на inbound узла B, образует ребро A -> B. Любой цикл (`A -> B -> A`, более длинный или A -> A) приводит к ошибке `ConfigPublisher::check_no_cycles` с сообщением `cascade cycle between nodes: A -> B -> A`; публикация запрещается, пока граф не станет ацикличным.

## Публикация

`ConfigPublisher::publish_node`: проверка циклов -> загрузка и расшифровка -> компиляция -> сохранение новой записи `node_config_revisions`, только если хеш отличается от последнего -> отправка `ApplyBaseConfig`, если узел онлайн. Хранятся последние 20 ревизий. Изменение `public_host` целевого inbound также меняет скомпилированные outbound других узлов: вызовите `publish_all` (или опубликуйте конфигурации владельцев каскадов, ссылающихся на него).

## Первоначальная настройка без REST API (до stage 4)

```bash
xray-control-plane create-node --name de-1 --ca-out /tmp/panel-ca.crt
# выводит node_id, одноразовый токен и команду `xray-node-agent enroll ...`
```

Затем добавьте inbound через SQL (ключ Reality, зашифрованный панелью, обязателен, поэтому для первого теста используйте inbound `none`/tls или дождитесь API stage 4):

```sql
INSERT INTO node_inbounds (node_id, tag, protocol, listen_port, transport, security, public_host, public_port)
VALUES ('<node_id>', 'vless-tcp', 'vless', 8443, '{"kind":"tcp"}', '{"kind":"none"}', 'node.example.com', 8443);
```

## Безопасность изменений (REST)

Каждое изменение inbound / outbound / маршрутизации / API-порта сначала компилируется в режиме dry-run на основе полной конфигурации узла; некорректные результаты отклоняются с кодом `422` до сохранения. Удаление inbound, на который ссылается каскад, или узла, которому принадлежит такой inbound, отклоняется с кодом `409` и перечнем зависимостей. После структурных изменений затронутые узлы получают `FullUserSync`; отдельные изменения пользователей передаются через `UserDelta`.
