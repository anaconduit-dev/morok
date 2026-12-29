[🇬🇧 English](nodes-and-routing.md) | [🇷🇺 Русский](nodes-and-routing.ru.md)

# Nodes, inbounds, outbounds, cascades

REST examples (create / list / update / delete for nodes, inbounds, outbounds, cascades):
[rest-api-stage4.md](rest-api-stage4.md). This page describes the model and the rules behind them.

## Lifecycle of a node

1. `POST /nodes` -> node (`pending`) + one-time enrollment token + install command.
2. On the server: `curl -fsSL https://<panel>/install/<token> | sudo bash` (or `xray-node-agent enroll`).
   The agent gets a certificate, connects, and shows up `degraded` until Xray is installed.
3. `POST /nodes/{id}/xray/update` installs the Xray core (`{"version": "..."}` is enough: the panel
   resolves the release file for the node's architecture and its SHA-256 from GitHub); add inbounds; the panel compiles and pushes
   `base_config.json`; the node turns `online`.
4. Certificates last 365 days. Renew by creating a new enrollment token and running
   `enroll --force` before expiry (automatic renewal is not implemented yet).
5. `POST /nodes/{id}/revoke` blocks a node immediately; `DELETE /nodes/{id}` removes it (refused
   while another node cascades into it).

## Schema (migrations `0001`-`0005`)

| Migration | Tables |
|---|---|
| `0001_pki_and_nodes` | `pki_root_ca`, `pki_server_certs`, `nodes`, `node_enrollment_tokens` |
| `0002_inbounds_outbounds` | `node_inbounds`, `node_outbounds`, `node_config_revisions` |
| `0003_access_groups_and_users` | `access_groups`, `access_group_inbounds`, `users`, `user_access_groups` |
| `0004_traffic_and_subscriptions` | `node_user_traffic_daily`, `node_traffic_batches_seen`, `subscription_settings`, `subscription_ua_rules`, `subscription_access_logs` |
| `0005_audit_logs` | `audit_logs` |

Deleting an inbound that is the target of a cascade outbound is blocked by the database
(`ON DELETE RESTRICT`); the REST layer (stage 4) reports which outbounds reference it. Access-group
memberships cascade, so the REST layer must push `REMOVE` for affected users before deleting.

## Compiler (`compiler/`)

Pure functions, deterministic output (sorted tags, stable key order), SHA-256 of the pretty JSON.

Always generated: `log`, `api` (HandlerService, StatsService), `stats`, `policy` (user
uplink/downlink/online counters), dokodemo `api-in` on `127.0.0.1:<nodes.api_port>` routed to `api`,
outbounds `direct` (first, default) and `block`. Reserved tags: `api`, `api-in`, `direct`, `block`.

Validation errors (`CompileError`): duplicate tag (inbound and outbound share one namespace per
node), reserved tag, duplicate port (including the API port), routing rule to an unknown
inbound/outbound, Reality on a transport other than tcp/grpc/xhttp, Reality without dest /
serverNames / shortIds, cascade target without `public_host`, missing cascade credentials.

Inbound protocol settings: vless `{"decryption":"none"}`, vmess, trojan, shadowsocks
`{"network":"tcp,udp"}`; admin extras from `protocol_settings` are merged, `clients` is always `[]`.

Cascade outbound (`kind = 'cascade'`): points at `target_inbound_id`; address/port come from the
target's `public_host`/`public_port` (default `listen_port`); stream settings are the *client side*
of the target (Reality: public key, first serverName and shortId, fingerprint). Credentials live in
`settings`: `{"id": "<uuid>", "flow": "xtls-rprx-vision"}` (vless/vmess) or `{"password": "...",
"method": "..."}`; `id` and `password` are sealed in the database.
The credential must belong to a user that has access to the target inbound.

Routing (`nodes.routing_config`): ordered list
`[{"inbound_tag": [...], "domain": [...], "ip": [...], "outbound_tag": "to-b"}]` placed after the API
rule; unmatched traffic goes to `direct`.

## Cycle protection

Vertices are nodes; an enabled cascade outbound on node A targeting an inbound of node B is an edge
A -> B. Any cycle (`A -> B -> A`, longer, or A -> A) makes `ConfigPublisher::check_no_cycles` fail
with `cascade cycle between nodes: A -> B -> A`; publishing is refused until the graph is acyclic.

## Publishing

`ConfigPublisher::publish_node`: check cycles -> load + decrypt -> compile -> store a new
`node_config_revisions` row only if the hash differs from the latest -> push `ApplyBaseConfig` if the
node is online. Last 20 revisions are kept. A change to a target inbound's `public_host` also
changes other nodes' compiled outbounds: call `publish_all` (or publish the owners of cascades that
reference it).

## Bootstrap without the REST API (until stage 4)

```bash
xray-control-plane create-node --name de-1 --ca-out /tmp/panel-ca.crt
# prints node_id, a one-time token and the `xray-node-agent enroll ...` command
```

Then add an inbound with SQL (Reality key sealed by the panel is required, so for a first test use
a `none`/tls inbound or wait for the stage 4 API):

```sql
INSERT INTO node_inbounds (node_id, tag, protocol, listen_port, transport, security, public_host, public_port)
VALUES ('<node_id>', 'vless-tcp', 'vless', 8443, '{"kind":"tcp"}', '{"kind":"none"}', 'node.example.com', 8443);
```

## Change safety (REST)

Every inbound / outbound / routing / API-port change is **dry-run compiled** against the node's full
configuration before anything is stored; invalid results are rejected with `422`. Deleting an
inbound that a cascade targets, or a node that owns such an inbound, is refused with `409` and the
list of dependents. After structural changes the affected nodes receive a `FullUserSync`; single user
edits travel as `UserDelta`.
