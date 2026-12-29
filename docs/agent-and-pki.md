[🇬🇧 English](agent-and-pki.md) | [🇷🇺 Русский](agent-and-pki.ru.md)

# Agent, enrollment and PKI

Contracts: `crates/common/proto/{enrollment,control,config,users,traffic}.proto`.
Implementation: `crates/node-agent` (stage 2). The control-plane side arrives in stage 3.

## Transport

- The agent dials the panel (outbound only) and opens `NodeControlService.ControlStream`
  (bidirectional). The node opens no management port.
- Endpoints: technical domain first, fallback IPs after. On failure the agent rotates through them
  (starting with the last one that worked) with exponential backoff 1 s .. 60 s plus jitter; the
  backoff resets only after a session lasted >= 30 s.
- HTTP/2 keep-alive (20 s) and TCP keep-alive are enabled so half-dead connections are noticed.
- mTLS: the panel's own Root CA signs the server cert (domain + IP in SAN) and node certs
  (`CN = node_id`). A gRPC interceptor (stage 3) checks `node_id` and `is_cert_revoked`.

## Zero-touch enrollment

1. Creating a node in the panel mints a one-time `enrollment_token` with a TTL.
2. On the node (the panel's one-liner does this; manual form shown):

   ```bash
   xray-node-agent enroll \
     --token <TOKEN> \
     --endpoint panel-grpc.example.com:443,203.0.113.10:443 \
     --ca-cert-file /etc/xray-node-agent/panel-ca.crt
   ```

   The CA certificate is public; the install script embeds it. Without it the agent cannot
   authenticate the panel on this first call.
3. The agent generates an ECDSA P-256 key **locally**, sends a CSR in
   `NodeEnrollmentService.EnrollNode` and stores, under `$NODE_DATA_DIR/pki/` (mode 0600):
   `node.key`, `node.crt`, `ca.crt`, `identity.json` (`node_id`, endpoints, serial).
   The key is written only after the panel accepted the CSR.
4. The token is single-use. `--force` re-enrolls an already enrolled node.

## Files on a node

```text
$NODE_DATA_DIR/                 (default /var/lib/xray-node-agent)
  pki/node.key node.crt ca.crt identity.json
  agent.sqlite (+ -wal, -shm)   desired users, applied config revision/hash, unsent traffic
  xray/config.json              applied base config (+ .new / .prev during a swap)
  bin/xray-<version>            binaries (+ geoip.dat, geosite.dat)
  bin/current -> xray-<version> symlink used to start Xray
```

## Runtime behaviour

| Topic | Behaviour |
|---|---|
| Hello | Sent first on every session: agent/xray version, applied config revision + sha, last sequence id |
| Heartbeat | Every 15 s (panel may change it in `HelloAck`): health `Online` only if Xray runs and there is no unrecovered error, else `Degraded` |
| State check | Every `SYNC_INTERVAL_SECS` the agent sends a cheap `ResyncRequest{reason: periodic}` with its revision/sequence. The panel answers only if its view differs. |
| Xray not installed | The agent stays up, reports `Degraded`, and waits for `UpdateXrayCore` + `ApplyBaseConfig` |
| Xray crash | Watchdog restarts with backoff 1 s .. 30 s; once the API port answers, all users are re-pushed from SQLite |

### ApplyBaseConfig

1. SHA-256 of `config_json` must equal `sha256`, else `VALIDATION_FAILED`.
2. `revision` older than applied -> `STALE_IGNORED`; same hash -> `UNCHANGED` (revision adopted,
   Xray **not** restarted; only started if it was down).
3. Otherwise: write `config.json.new`, `xray run -test -c`, swap files (old one kept as
   `config.json.prev`), restart, wait until the API port answers (20 s).
4. If the new config does not come up, the previous one is restored and Xray restarted
   (`RESTART_FAILED`); the applied revision stays unchanged.

### User deltas

- Per-node `sequence_id` must be exactly `last + 1`; `<= last` -> `STALE_IGNORED`; a gap ->
  `GAP_RESYNC_NEEDED` and a `ResyncRequest`; the panel then sends `FullUserSync`.
- SQLite is written first (user row + sequence id in one transaction), then Xray is called through
  `AlterInbound` (`AddUserOperation` / `RemoveUserOperation`). "already exists" and "not found" are
  treated as success, so replays are harmless.
- If Xray is down, or the delta's `config_version` is newer than the applied config (the inbound
  may not exist yet), the Xray call is skipped; the user is pushed when Xray (re)starts.
- `FullUserSync` replaces the stored set; removed users are removed from Xray, changed ones
  replaced, the rest re-added idempotently (which heals users that never reached Xray).

### Traffic

Every 10 s: `QueryStats(">>>traffic>>>", reset=true)` -> per-user deltas -> SQLite
(`traffic_batches`). Batches are sent oldest first with their `batch_id` and deleted only after
`AckTrafficBatch`. After a reconnect unacknowledged batches are retransmitted; the panel
de-duplicates by `(node_id, batch_id)`. If SQLite cannot be written after a reset, that interval is
lost and a warning is logged.

### UpdateXrayCore

`sha256_sum` is the SHA-256 of the downloaded file (release zip or raw binary); `download_url`
must be `https`; `version` is restricted to `[A-Za-z0-9._-]`.
Download -> verify hash -> unpack (zip: `xray`, `geoip.dat`, `geosite.dat`) -> `xray run -test`
with the **new** binary on the live config -> install `bin/xray-<version>` -> atomically repoint
`bin/current` -> restart. If the new core does not come up, `current` is pointed back and Xray is
restarted (`rolled_back = true`).

### RestartXray

`POST /api/v1/nodes/{id}/xray/restart` (the **Перезапустить Xray** button) asks the agent to
restart the Xray process with the current `bin/current` binary and the applied config. It answers
`XrayRestartResult` (also audited as `node.xray.restart` / `node.xray.restart_failed`). Users are
replayed into the fresh process by the restorer, as after a crash. Refused when no binary or no
config exists yet.

### Graceful shutdown (SIGTERM / SIGINT)

1. The control stream is closed.
2. The traffic collector does one last poll (Xray is still running) and stores it in SQLite;
   unsent batches stay there and are sent after the next start.
3. Xray is stopped (SIGKILL; Xray keeps no state), the SQLite pool is closed.

`TimeoutStopSec=30s` in the unit covers this (internal limit: 20 s).

## What the Xray config must contain (compiler in stage 3)

The agent relies on the local API: an `api` section with `HandlerService` and `StatsService`, a
dokodemo-door inbound on `XRAY_API_ADDR` routed to the `api` outbound tag, `stats: {}`, and policy
with `statsUserUplink`, `statsUserDownlink` (and `statsUserOnline` for `max_devices`).
Inbounds must use `"clients": []`.

The agent's `XRAY_API_ADDR` is authoritative: before testing a received config it rewrites the
`api-in` inbound's `listen` / `port` to that address (logged at info level; the config hash reported
to the panel is still that of the config as received). The panel's per-node "API port" is only the
default compiled into the config, so it does not have to match the agent. Two agents on one machine
just need different `XRAY_API_ADDR` values (and different `NODE_DATA_DIR`).

## Xray API version caveat

`GetStatsOnlineIpList`, `GetAllOnlineUsers`, `GetInboundUsers*` exist only in newer Xray releases.
If unavailable the agent just does not send online reports (`debug` log).

## Troubleshooting

| Symptom | Check |
|---|---|
| `cannot read .../identity.json` | run `enroll` first |
| `cannot reach panel` repeating | firewall/DNS to the technical domain; certificate SAN must contain the domain or IP used in `--endpoint` |
| Health `Degraded`, "xray not installed" | panel has not sent `UpdateXrayCore` yet, or `bin/current` is missing |
| `config rN: xray config test failed` | the message contains the tail of `xray -test` output |

# Panel side (`crates/control-plane`)

### PKI

- Root CA (ECDSA P-256, 10 years) is created on first start; the key is sealed with `APP_MASTER_KEY`
  (AES-256-GCM, purpose-bound AAD) in `pki_root_ca`.
- gRPC server certificate: SAN = `PUBLIC_GRPC_HOST` + `PUBLIC_GRPC_FALLBACK_IPS`, 365 days. On start
  it is re-issued if the SAN set changed or fewer than 30 days remain (`pki_server_certs`, one
  active row).
- Node certificate: `CN = node_id`, client-auth only, 365 days, 16-byte random serial stored in
  `nodes.cert_serial`. The CSR's own subject/extensions are ignored.
- **Rotation note:** agents trust the Root CA, not the leaf, so a new server certificate needs no
  agent change. tonic loads the certificate at listener start, so a rotation takes effect on the
  next (graceful) restart and agents reconnect with backoff; fully hot reload would need a custom
  TLS acceptor and is not implemented.

### Authentication of a stream

1. TLS verifies the client certificate chain against the Root CA (client auth is optional at the
   TLS layer so enrollment works without a certificate).
2. `ControlStream` rejects peers without a certificate, with a non-UUID CN, an unknown node, a
   revoked node (`is_cert_revoked`), or a certificate whose serial differs from
   `nodes.cert_serial` (superseded by re-enrollment).
3. tonic interceptors are synchronous, so steps 2 run at the start of the stream handler where the
   database is available.

Revocation (`node_lifecycle::revoke_node_cert`) sets `is_cert_revoked`, status `revoked`, and cancels
the live stream. Re-enrolling (new token + `enroll --force`) clears the flag and issues a new serial.

### Enrollment tokens

`enr_` + 48 hex chars; only SHA-256 is stored; TTL `ENROLLMENT_TTL_MINUTES`; single use; creating a
new token invalidates older unused ones for the node. An invalid CSR does not consume the token.
There is no per-IP rate limit yet (192-bit tokens make guessing infeasible); add one at the reverse
proxy if the port is public.

### Connection lifecycle (`NodeHub`)

- One live connection per node; a newer connection cancels the older one.
- `Hello` -> `HelloAck` -> config push if revision/hash differ -> `FullUserSync` if the agent's
  `last_sequence_id` differs from `nodes.user_sequence`.
- Heartbeat updates status (`online`/`degraded`) in the DB only on change, `last_seen_at` at most
  every 30 s. Disconnect marks the node `offline` unless a newer connection exists.
- `ResyncRequest` (periodic or after a gap/failure) is answered only if the views differ.

### User deltas

Every change takes `node_lock(node)`, increments `nodes.user_sequence` and sends `UserDelta` with
`config_version = nodes.config_version`. Offline nodes still get the sequence increment, so they are
caught up by `FullUserSync` on reconnect.

### Traffic

`TrafficBatch` is de-duplicated by `(node_id, batch_id, window_start, window_end)`; usage is
`(up + down) * traffic_multiplier`, rounded, added to `users.used_bytes` and to
`node_user_traffic_daily` (UTC day of `window_end`). A user crossing `traffic_limit_bytes` becomes
`traffic_exceeded` and `UserDelta::REMOVE` is sent to all nodes. The ack is sent only after commit.

### Device limit

In-memory 5-minute window of distinct IPs per user across nodes. Policy `warn`: log + audit
(`user.device_limit_exceeded`), at most once per 10 minutes per user. Temporary blocking is added
with the settings UI.

### Known limits

- gRPC message size: tonic's default decode limit is 4 MB. A `FullUserSync` above roughly 25k user
  entries needs `max_decoding_message_size` raised on the agent client (raise `max_decoding_message_size` on the agent's `NodeControlServiceClient`, e.g. to 64 MB).
