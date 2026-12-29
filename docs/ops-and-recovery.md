# Operations and recovery

## Environment variables

### Control plane

`xray-control-plane check-config` validates everything below and reports **all** problems at once.

| Variable | Default | Purpose / validation |
|---|---|---|
| `DATABASE_URL` | - | PostgreSQL 16+ DSN (`postgres://` / `postgresql://`) |
| `HTTP_BIND_ADDR` | `127.0.0.1:8080` | admin API and SPA, subscriptions (`/<path>/<token>`, see panel settings), `/install/*`, `/healthz`, `/readyz` |
| `GRPC_BIND_ADDR` | `0.0.0.0:8443` | gRPC for nodes (mTLS) |
| `PUBLIC_GRPC_HOST` / `PUBLIC_GRPC_PORT` | - / `443` | domain/port nodes dial; goes into the server certificate SAN |
| `PUBLIC_GRPC_FALLBACK_IPS` | empty | comma-separated IPs: certificate SAN + fallback endpoints |
| `ENROLLMENT_TTL_MINUTES` | `60` | 1-10080 |
| `JWT_SECRET` | - | >= 32 bytes; signs the admin session cookie |
| `APP_MASTER_KEY` | - | exactly 32 bytes (64 hex chars or base64); encrypts secrets in the DB |
| `ADMIN_USER`, `ADMIN_PASSWORD_HASH` | - | hash is Argon2id, **keep it in single quotes** (contains `$`) |
| `SUB_BASE_URL` | - | public base of subscription links |
| `PUBLIC_PANEL_URL` | `SUB_BASE_URL` | public panel URL (install command, `Secure` cookie when https) |
| `ADMIN_PATH` | empty | secret first path segment of the admin UI and API, 8-64 characters `[A-Za-z0-9_-]`; see "Hidden admin UI" below. Empty: UI at the site root (development) |
| `TRUST_PROXY_HEADERS` | `false` | honour `X-Forwarded-For` / `X-Real-IP` (only behind your proxy) |
| `AGENT_DOWNLOAD_URL` | empty | https URL of the agent binary for the installer; `{arch}` = `uname -m` |
| `AGENT_SHA256` | empty | optional checksum (use when the URL has no `{arch}`) |
| `GITHUB_TOKEN` | empty | optional token for the GitHub API (Xray version list); raises the anonymous 60 requests/hour limit |
| `XRAY_RELEASES_URL` | `https://api.github.com/repos/XTLS/Xray-core/releases` | release list endpoint (https); change only to use a mirror |
| `LOG_FORMAT`, `RUST_LOG` | `text`, `info` | `tracing` setup |

Placeholders (`CHANGE_ME`) are rejected.

### Node agent

Priority: CLI flag > process env > env file (`--env-file` / `ENV_FILE`, else `./.env`).

| Variable / flag | Default | Notes |
|---|---|---|
| `NODE_DATA_DIR` / `--data-dir` | `/var/lib/xray-node-agent` | PKI, SQLite, xray config |
| `XRAY_API_ADDR` / `--xray-api-addr` | `127.0.0.1:10085` | must be a socket address |
| `XRAY_BIN_DIR` / `--xray-bin-dir` | `<data_dir>/bin` | `xray-<ver>`, `current` symlink, geo files |
| `SYNC_INTERVAL_SECS` / `--sync-interval-secs` | `300` | minimum 30 |
| `LOG_FORMAT`, `RUST_LOG` | `text`, `info` | |

`enroll`: `ENROLL_TOKEN` / `--token`, `PANEL_ENDPOINTS` / `--endpoint`, `--ca-cert-file`, `--hostname`, `--force`.

### Frontend (stage 5)

`VITE_API_BASE_URL` - dev server only (put it into `frontend/.env.local`); the production build is
same-origin and embedded in the control-plane binary. See [frontend.md](frontend.md).

## Control-plane commands

| Command | Purpose |
|---|---|
| `serve` | migrate, load/create PKI, serve gRPC + HTTP; SIGTERM closes agent streams first |
| `migrate` | apply migrations and exit |
| `check-config` | validate the environment |
| `generate-secret` | 32 random bytes (hex) |
| `hash-password` | Argon2id hash of a password read from stdin |
| `create-node --name N [--ca-out FILE]` | bootstrap helper (the REST API does the same) |

## systemd

Units: `deploy/systemd/xray-control-plane.service`, `deploy/systemd/xray-node-agent.service`
(`EnvironmentFile=`, `Restart=always`, `RestartSec=5s`, `TimeoutStopSec=30s`, `NoNewPrivileges=true`,
`ProtectSystem=strict`, narrow `ReadWritePaths=`).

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

Xray on a node is owned by the agent: never run a separate `xray.service` next to
`xray-node-agent.service`. For a fixed system user instead of `DynamicUser`, create it, `chown` the
state directory and replace `DynamicUser=yes` with `User=` / `Group=`.

## Reverse proxy

* **HTTP** (`HTTP_BIND_ADDR`, loopback by default) goes behind a TLS-terminating proxy. Set
  `TRUST_PROXY_HEADERS=true` *only* then, and make the proxy overwrite `X-Forwarded-For`:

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
* Proxy the whole site (`location /`): the subscription path is configurable at run time, so a
  proxy rule for a single fixed path such as `/s/` would break after a change.
* **gRPC** (`GRPC_BIND_ADDR`) must reach the panel as raw TCP: node client certificates are verified
  by the panel itself. Do not terminate TLS in front of it. With nginx use `stream { ... }`
  (`ssl_preread` + `proxy_pass`) or simply expose the port.
* The admin API has no CORS and requires the `X-Requested-With` header on writes (CSRF defence);
  serve the SPA from the same origin (stage 5 embeds it).

## Observability

* `GET /healthz` - liveness; `GET /readyz` - PostgreSQL reachable and PKI loaded (503 otherwise).
* Logs: `tracing`, `LOG_FORMAT=json` for log shippers. Interesting targets: node connects /
  disconnects, config accept/reject, user deltas, traffic limit hits, subscription 5xx.
* Audit trail: `GET /api/v1/audit` (admin actions, node events, expirations, device-limit warnings).
* Node health: `GET /api/v1/nodes` (`online`, `status`, `last_config_error`, `runtime`).
* Housekeeping (hourly): old traffic-batch markers (> 30 d) and subscription access logs (> 30 d) are pruned.

## Backup

What matters and why:

| Item | Where | Notes |
|---|---|---|
| PostgreSQL database | panel | everything: users, nodes, inbounds, traffic, **encrypted** CA / server / Reality keys |
| `APP_MASTER_KEY` | `.env` | **without it the encrypted data is unrecoverable** (see below) |
| `JWT_SECRET`, `ADMIN_PASSWORD_HASH` | `.env` | losing them only logs admins out / needs a new hash |
| Node `NODE_DATA_DIR` | each node | optional: unsent traffic batches; certificates (re-issuable) |

**Store `APP_MASTER_KEY` separately from database dumps** (password manager / secret store). A dump
plus the key restores the whole system; a dump alone restores nothing secret.

```bash
# nightly logical backup (consistent snapshot, compressed custom format)
pg_dump --format=custom --no-owner --file=/backup/xray_panel-$(date -u +%F).dump "$DATABASE_URL"
# keep e.g. 14 dailies; copy off-host and encrypt (age / gpg) before it leaves the machine
find /backup -name 'xray_panel-*.dump' -mtime +14 -delete
```

For point-in-time recovery use PostgreSQL's own WAL archiving / `pg_basebackup`; the panel adds no
state outside the database. Verify backups: restore the latest dump into a scratch database
monthly and run `xray-control-plane check-config` + `migrate` against it.

## Restore

### Panel host lost (database dump + key available)

```bash
createdb xray_panel
pg_restore --no-owner --dbname=xray_panel /backup/xray_panel-YYYY-MM-DD.dump
# install the binary, restore .env with the SAME APP_MASTER_KEY, then:
xray-control-plane check-config
systemctl start xray-control-plane      # migrations run automatically; PKI is loaded from the DB
```

* Agents reconnect on their own: they trust the **Root CA**, which came back with the database, so
  no node needs re-enrollment. Point DNS (`PUBLIC_GRPC_HOST`) at the new host.
* If the new host has a different public name/IP, set `PUBLIC_GRPC_HOST` / `PUBLIC_GRPC_FALLBACK_IPS`
  to the new values *before* starting: the server certificate is re-issued automatically when the
  SAN set changes. (Nodes keep their stored endpoint list, so keep the old name resolvable, or
  re-enroll nodes with `enroll --force`.)
* A backup older than the nodes' state is fine: agents report their sequence/revision and the panel
  resyncs them (`FullUserSync`, config push). Traffic counted after the backup is lost.

### `APP_MASTER_KEY` lost

Encrypted columns cannot be read: Root CA key, server key, Reality private keys, user passwords,
cascade credentials. Recovery path:

1. New key, empty `pki_root_ca` / `pki_server_certs` (delete the rows) -> new Root CA on start.
2. Every node must **re-enroll** (new token, `enroll --force`): the old CA is gone.
3. Re-create Reality keys (`PATCH` inbounds with `{"regenerate_keys": true}`) and re-issue user
   credentials (`rotate-credentials`) and cascade credentials; client configs change.

So treat the key like the CA key it protects.

### Database lost, no backup

Nothing is recoverable on the panel. Nodes keep running their last config and users until the panel
returns; with a fresh database, re-create nodes (`create-node`), re-enroll them, and re-create
inbounds/groups/users. Make backups.

### Node lost / disk replaced

* Cheapest: provision the host, create a new enrollment token for the *same* node
  (`POST /nodes/{id}/enrollment-token`), run the install script. The panel pushes Xray version
  settings, config and users; unsent traffic from the dead disk is lost.
* If only the agent's database was lost (`agent.sqlite`), the agent comes back with revision 0 and
  sequence 0 and is fully resynced; the certificates in `pki/` are enough to reconnect.
* Compromised node: `POST /nodes/{id}/revoke`, then rotate whatever it knew (user credentials of its
  inbounds, Reality keys of its inbounds, cascade credentials).

### Certificate expiry

Node certificates are valid 365 days and the server certificate is renewed automatically 30 days
before expiry (applied at the next restart). Renew node certificates by re-enrollment
(`POST /nodes/{id}/enrollment-token`, `enroll --force`) before they lapse; a lapsed node cannot
connect until re-enrolled.

## Upgrades

1. Back up (database + confirm the key backup).
2. Build the frontend first (`cd frontend && npm ci && npm run build`) so the new binary embeds the
   matching UI, then replace the binary and `systemctl restart xray-control-plane` (migrations apply on start and are
   forward-only: to roll back the binary after a migration, restore the pre-upgrade dump).
3. Agents are compatible across patch releases (`PROTOCOL_VERSION` in `xray_common::consts`); upgrade
   nodes by re-running the installer or replacing `/usr/local/bin/xray-node-agent` and restarting.
4. Xray cores: `POST /api/v1/nodes/xray/update` (automatic rollback on failure).

## CI

`.github/workflows/ci.yml`: fmt, check, clippy (`-D warnings`), tests; migrations against Postgres 16
(once `migrations/*.sql` exist); frontend `tsc` / lint / build (once `frontend/package.json` exists);
release build. Add `TEST_DATABASE_URL` to the Rust job to run the database tests in CI:

```yaml
    services:
      postgres:
        image: postgres:16
        env: { POSTGRES_PASSWORD: postgres, POSTGRES_DB: xray_test }
        ports: ["5432:5432"]
    env:
      TEST_DATABASE_URL: postgres://postgres:postgres@127.0.0.1:5432/xray_test
```

## Hidden admin UI (`ADMIN_PATH`)

With `ADMIN_PATH=k3j9x0q7w2m5t8r1ab` the admin UI, the REST API, the node installer (`/install/<token>`) and
the probes (`/healthz`, `/readyz`) exist only under `https://<host>/k3j9x0q7w2m5t8r1ab/...`. Every other URL
- the site root, guessed paths, `/api`, `/login` - is not served by the panel: it answers the made-up
status `599` with an empty body. Subscription links (`/<subscription path>/<token>`, see the panel
settings) stay public because VPN clients need them.

* The installer behind nginx turns `599` into the decoy site (`proxy_intercept_errors on; error_page 599
  = @decoy;`, templates in `morok-deploy`), so a visitor who does not know the path sees an ordinary page.
  Without nginx the 599 is visible, so do not expose the panel port directly in this mode.
* Health checks from the server: `curl http://127.0.0.1:8080/<ADMIN_PATH>/healthz`.
* The path is a shared secret with no rate limit of its own: treat it like a password (it is also in
  `panel.env`, browser history and nginx logs). Login, CSRF and rate limits still protect the API.
* To change it: edit `ADMIN_PATH` in `panel.env` and restart the panel. The subscription path must not
  start with the admin path (the panel refuses such a setting).
* Development (`npm run dev`) works without `ADMIN_PATH`; do not set it there.
