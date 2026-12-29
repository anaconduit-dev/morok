[🇬🇧 English](usage.md) | [🇷🇺 Русский](usage.ru.md)

# Xray multi-node control plane - overview

| Topic | File |
|---|---|
| Admin SPA: screens, dev workflow, embedding | [frontend.md](frontend.md) |
| REST API with `curl` examples | [rest-api-stage4.md](rest-api-stage4.md) |
| Nodes, inbounds, outbounds, cascades | [nodes-and-routing.md](nodes-and-routing.md) |
| Users, access groups, traffic, device limits | [users-and-access.md](users-and-access.md) |
| Subscriptions `/<path>/{sub_token}` (path is a panel setting), User-Agent rules, headers | [subscriptions-and-ua.md](subscriptions-and-ua.md) |
| Agent, enrollment, PKI, panel<->node protocol | [agent-and-pki.md](agent-and-pki.md) |
| Operations: env, systemd, proxying, backup / restore, upgrades | [ops-and-recovery.md](ops-and-recovery.md) |

## Architecture

```
 admin SPA / curl --HTTP--> control-plane (axum :HTTP_BIND_ADDR) --PostgreSQL
 VPN clients -/<path>/<token>-^        |
                                      | tonic gRPC :GRPC_BIND_ADDR  (mTLS, agent dials out)
                                      v
                    node-agent (per node) --127.0.0.1:10085--> xray-core (child process)
                         \--> SQLite WAL (desired users, applied config, unsent traffic)
```

| Path | Role | Status |
|---|---|---|
| `crates/common` | `.proto` contracts + shared types | done |
| `crates/node-agent` | agent on proxy nodes | done |
| `crates/control-plane` | PKI, compiler, gRPC, REST, subscriptions | done |
| `migrations/` | PostgreSQL schema (5 migrations) | done |
| `frontend/` | React SPA embedded via `rust-embed` | done |
| `deploy/` | systemd units, env templates | done |

## Quick start (single panel, one node)

```bash
# 1. PostgreSQL 16+ and a database
createdb xray_panel

# 2. Configuration (.env is git-ignored)
cp .env.example .env
xray-control-plane generate-secret          # -> APP_MASTER_KEY
xray-control-plane generate-secret          # -> JWT_SECRET
printf '%s\n' 'a long admin password' | xray-control-plane hash-password   # -> ADMIN_PASSWORD_HASH (keep the quotes)
$EDITOR .env
xray-control-plane check-config

# 3. Build the admin UI into the binary (optional for API-only use), then run
(cd frontend && npm ci && npm run build) && cargo build --release
# Run (applies migrations, creates the Root CA on first start)
xray-control-plane serve

# 4. Log in, add a node (the response contains the install command)
# (or open http://127.0.0.1:8080 in a browser and sign in)
curl -sS -c jar -H 'Content-Type: application/json' -H 'X-Requested-With: curl' \
  -d '{"username":"admin","password":"a long admin password"}' http://127.0.0.1:8080/api/v1/auth/login
curl -sS -b jar -H 'Content-Type: application/json' -H 'X-Requested-With: curl' \
  -d '{"name":"de-1"}' http://127.0.0.1:8080/api/v1/nodes
# 5. run the printed `curl ... | sudo bash` on the server, then install Xray, add an inbound,
#    a group, a user -> see rest-api-stage4.md; the user's `sub_url` is the subscription link.
```

## Environment

Only `.env.example` and `deploy/node-agent.env.example` are committed. Priority: CLI flags >
process env > env file (`dotenvy`; explicit path with `--env-file` / `ENV_FILE`). Full reference and
validation rules: [ops-and-recovery.md](ops-and-recovery.md).

## Local checks

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
TEST_DATABASE_URL=postgres://postgres:postgres@127.0.0.1:5432/xray_test cargo test --workspace
```
