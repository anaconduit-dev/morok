[🇬🇧 English](users-and-access.md) | [🇷🇺 Русский](users-and-access.ru.md)

# Users, access groups, traffic

REST examples: [rest-api-stage4.md](rest-api-stage4.md) (users, bulk actions, groups).

## Model

* **Access group** = a tariff: a set of inbounds (on any nodes). A user belongs to any number of
  groups and can use the union of their inbounds.
* **User**: `username`, `vless_uuid` (VLESS/VMess id), a generated password (trojan/shadowsocks,
  stored encrypted), `flow`, `sub_token`, optional `telegram_id`, quota (`traffic_limit_bytes`, 0 =
  unlimited), `used_bytes`, `max_devices` (0 = unlimited), `expire_at` (UTC, null = never), `status`.
* The Xray identifier of a user is `u-<uuid without dashes>` (`users.xray_email`).

## Statuses

`active`, `disabled`, `expired`, `traffic_exceeded` (`xray_common::types::UserStatus`). Only `active`,
unexpired users exist in Xray; every other state removes the user from all nodes.

* Admins may set only `active` / `disabled`. `expired` and `traffic_exceeded` are system states.
* An edit that fixes the reason brings a user back to `active` automatically: a new `expire_at`,
  a higher `traffic_limit_bytes`, `extend`, `reset-traffic`. `disabled` stays until `enable`.
* A sweeper runs every minute and expires users whose `expire_at` has passed.
* Activating a user whose expiry is in the past, or whose quota is used up, is refused with 400.

## How changes reach the nodes

For each user change the panel compares where the user could be (all inbounds reachable through its
groups, any status) with where it should be now (active users only) and sends `REMOVE` / `UPSERT`
deltas per (node, inbound). Group edits and inbound changes resync whole nodes instead.
Offline nodes catch up with a `FullUserSync` when they reconnect (sequence mismatch).

## Traffic accounting

- Agents poll Xray every 10 s (`reset = true`) and send batches; the panel de-duplicates them by
  `(node, batch id, window)`, acknowledges after commit, and the agent deletes the batch only then.
- Billed bytes = `(up + down) * node.traffic_multiplier`, rounded; added to `users.used_bytes` and to
  `node_user_traffic_daily` (UTC day of the batch's end).
- Crossing `traffic_limit_bytes` flips the user to `traffic_exceeded` and removes it from all nodes.
- `reset-traffic` zeroes `used_bytes` and stamps `traffic_reset_at`; daily history is kept.
  Automatic periodic resets are not implemented; use the bulk `reset_traffic` action (cron + `curl`).
- All timestamps are UTC; "today" / "this month" in the statistics are UTC calendar periods.

## Device limit (`max_devices`)

Agents report which IPs each user is connected from (`GetStatsOnlineIpList`, needs a recent Xray).
The panel keeps a 5-minute sliding window of distinct IPs per user across all nodes. Policy `warn`
(the only one implemented): when the count exceeds `max_devices` it logs and writes an
`user.device_limit_exceeded` audit record, at most once per 10 minutes per user. Enforcement
(temporary removal for a cooldown) is a planned extension of the settings.

## Credentials

`rotate-credentials` issues a new UUID and password (old client configs stop working);
`rotate-sub-token` replaces the subscription link. Both are audited.
