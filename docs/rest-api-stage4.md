# REST API (stage 4, part 1) - append to docs/nodes-and-routing.md / users-and-access.md or keep as is

Base path `/api/v1`. All examples assume:

```bash
PANEL=https://panel.example.com
# Cookie jar + the CSRF header (required on every non-GET request):
H=(-H 'Content-Type: application/json' -H 'X-Requested-With: curl')
```

Errors always look like `{"error":{"code":"...","message":"..."}}`:
`400 invalid_request`, `401 unauthorized`, `403 forbidden` (missing CSRF header), `404 not_found`,
`409 conflict` (duplicates, cascade cycles, objects still referenced), `422 invalid_config`
(the change would produce an invalid Xray config), `429 rate_limited` (+ `Retry-After`).

> With `ADMIN_PATH` set (production installs), put `/<ADMIN_PATH>` in front of every URL below, e.g.
> `$PANEL/<ADMIN_PATH>/api/v1/auth/login`. See "Hidden admin UI" in `ops-and-recovery.md`.

## Authentication

```bash
# Login: sets the HttpOnly session cookie (12 h). 10 attempts / 5 min per IP.
curl -sS -c jar "${H[@]}" -X POST $PANEL/api/v1/auth/login \
  -d '{"username":"admin","password":"your password"}'

curl -sS -b jar $PANEL/api/v1/auth/me
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/auth/logout
```

Create the password hash with `printf '%s\n' 'your password' | xray-control-plane hash-password` and
put it into `ADMIN_PASSWORD_HASH` **in single quotes**.

## Nodes

```bash
# Create a node. The response contains the one-time enrollment token and install command.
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

# Update Xray core on one node, or on all online nodes (omit node_ids)
# Panel settings: public path of subscription links (applies immediately; the old path keeps working)
curl -sS -b jar $PANEL/api/v1/settings
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/settings -d '{"sub_path":"vpn/sub"}'
# remove a previous path (its links start returning 404)
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/settings -d '{"sub_legacy_paths":[]}'
# Restart Xray on a node (asynchronous; the outcome is audited)
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/xray/restart
# Versions available on GitHub (cached 30 min; ?refresh=true asks GitHub again, at most every 30 s)
curl -sS -b jar $PANEL/api/v1/xray/releases | jq '.releases[:5]'
# Simplest update: only the version. The panel picks the official asset for each node's
# architecture and takes its URL and SHA-256 from the GitHub release.
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/xray/update -d '{"version":"25.1.1"}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/xray/update -d '{"version":"25.1.1"}'   # all online nodes
# Manual mode (own mirror / pinned hash): give download_url and sha256 together
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/xray/update \
  -d '{"version":"25.1.1","download_url":"https://github.com/XTLS/Xray-core/releases/download/v25.1.1/Xray-linux-64.zip","sha256":"<sha256 of the zip>"}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/xray/update \
  -d '{"version":"25.1.1","download_url":"https://...zip","sha256":"..."}'
```

The install script is public but token-gated: `GET /install/{token}` (404 for unknown/used/expired
tokens, 20-30 requests/min/IP) and needs `AGENT_DOWNLOAD_URL` on the panel.

## Inbounds

```bash
# VLESS + Reality (leave private_key and short_ids empty to have them generated)
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/nodes/$NODE/inbounds -d '{
  "tag":"vless-reality","protocol":"vless","listen_port":443,
  "transport":{"kind":"tcp"},
  "security":{"kind":"reality","dest":"www.example.com:443","server_names":["www.example.com"],"private_key":"","short_ids":[]},
  "public_host":"de-1.example.com","public_port":443}'

# VLESS over WebSocket + TLS, Trojan over gRPC, VMess over HTTPUpgrade, VLESS over XHTTP ...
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

A change that would produce an invalid config (duplicate tag/port, Reality on WebSocket, routing rule
pointing at the removed inbound, ...) is rejected with `422` *before* anything is stored.

## Outbounds and cascades

```bash
# Relay through an inbound of another node. Credentials belong to a user that has access to the target inbound.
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

A cascade that closes a loop (`A -> B -> A` or longer) is rejected with
`409 cascade cycle between nodes: A -> B -> A`.

## Access groups

```bash
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/groups -d '{"name":"premium","inbound_ids":["'$INBOUND_1'","'$INBOUND_2'"]}'
curl -sS -b jar $PANEL/api/v1/groups
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/groups/$GROUP -d '{"inbound_ids":["'$INBOUND_1'"]}'   # replaces the set
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/groups/$GROUP
```

Membership changes resync the affected nodes (members gain/lose access immediately).

## Users

```bash
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users -d '{
  "username":"alice","traffic_limit_bytes":107374182400,"max_devices":3,"expire_in_days":30,
  "group_ids":["'$GROUP'"],"telegram_id":123456789}'
# -> {... "sub_url":"https://sub.example.com/s/<token>", "group_ids":[...], "status":"active"}

curl -sS -b jar "$PANEL/api/v1/users?search=ali&status=active&group_id=$GROUP&limit=50&offset=0"
curl -sS -b jar $PANEL/api/v1/users/$USER
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/users/$USER -d '{"traffic_limit_bytes":0,"expire_at":null,"max_devices":5}'
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/users/$USER                  # removed from nodes immediately

curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/reset-traffic
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/extend -d '{"days":30}'
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/disable
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/enable
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/rotate-credentials  # new UUID/password
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/$USER/rotate-sub-token    # old link stops working

# Bulk (max 1000): reset_traffic | enable | disable | extend (days) | delete | rotate_sub_token
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/users/bulk \
  -d '{"user_ids":["'$U1'","'$U2'"],"action":"extend","days":30}'
# -> {"processed":2,"failed":[]}
```

Status rules: only `active`/`disabled` can be set by hand. `expired` / `traffic_exceeded` are managed by
the system and clear themselves when an edit fixes the reason (new `expire_at`, higher limit, reset).
Expiry is checked every minute.

## Tools and audit

```bash
curl -sS -b jar $PANEL/api/v1/tools/reality-keys     # {"private_key","public_key","short_id"}
curl -sS -b jar $PANEL/api/v1/tools/uuid
curl -sS -b jar "$PANEL/api/v1/tools/short-id?bytes=8"
curl -sS -b jar "$PANEL/api/v1/tools/password?bytes=18"
curl -sS -b jar "$PANEL/api/v1/audit?entity_type=user&limit=100"
```

## Probes

`GET /healthz` (liveness) and `GET /readyz` (database + PKI; `503` otherwise).

## Subscription settings and User-Agent rules

```bash
curl -sS -b jar $PANEL/api/v1/subscription/settings          # incl. "defaults": the built-in templates
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/subscription/settings -d '{
  "brand_name":"My VPN","support_url":"https://t.me/my_support","profile_update_interval_h":6,
  "app_links":{"happ":"https://www.happ.su/","hiddify":"https://hiddify.com/","v2rayng":"https://github.com/2dust/v2rayNG/releases"},
  "custom_headers":{"Support-Url":"https://t.me/my_support","Profile-Web-Page-Url":"https://my.example.com"}}'

# Templates: null or "" resets to the built-in one. Syntax is validated before saving (422 with the parser error).
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/subscription/validate-template \
  -d '{"format":"mihomo","template":"proxies:\n  {{PROXIES}}\n"}'
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/subscription/settings \
  -d '{"singbox_template": null, "mihomo_template": "mixed-port: 7890\nproxies:\n  {{PROXIES}}\nproxy-groups:\n  - name: PROXY\n    type: select\n    proxies:\n      {{PROXY_NAMES}}\nrules:\n  - MATCH,PROXY\n"}'

# User-Agent rules (lower priority number first; first match wins)
curl -sS -b jar "${H[@]}" -X POST $PANEL/api/v1/subscription/ua-rules -d '{
  "priority":10,"match_kind":"regex","pattern":"^MyApp/\\d+","format":"singbox",
  "headers":{"Routing-Url":"https://example.com/routing.json"}}'
curl -sS -b jar $PANEL/api/v1/subscription/ua-rules
curl -sS -b jar "${H[@]}" -X PATCH $PANEL/api/v1/subscription/ua-rules/$RULE -d '{"enabled":false}'
curl -sS -b jar "${H[@]}" -X DELETE $PANEL/api/v1/subscription/ua-rules/$RULE

# Preview what a user (or a given User-Agent) would receive; nothing is logged
curl -sS -b jar "$PANEL/api/v1/subscription/preview?user_id=$USER&format=mihomo"
curl -sS -b jar -G "$PANEL/api/v1/subscription/preview" --data-urlencode "user_id=$USER" --data-urlencode "user_agent=Happ/1.5.0"
```

Custom headers must be valid HTTP headers; `Content-Type`, `Content-Length`, `Content-Encoding`,
`Transfer-Encoding`, `Connection`, `Host`, `Set-Cookie` and `Subscription-Userinfo` are reserved
(rejected with 400). A rule's headers override the global ones with the same name.

## Dashboard statistics

```bash
curl -sS -b jar $PANEL/api/v1/stats/overview
# {"nodes":{"total":3,"online":2,"degraded":0,"offline":1,"pending":0,"revoked":0,"connected":2},
#  "users":{"total":120,"active":110,"disabled":2,"expired":6,"traffic_exceeded":2,"online_now":17},
#  "traffic":{"today_bytes":...,"yesterday_bytes":...,"month_bytes":...}}
curl -sS -b jar "$PANEL/api/v1/stats/traffic-daily?days=30"   # per UTC day: uplink/downlink/billed bytes
```

Traffic numbers are *billed* bytes (raw bytes times each node's multiplier) bucketed by UTC day, so
"today" and "yesterday" are UTC calendar days, not a rolling 24 hours.

## Public endpoints (no cookie)

| Path | Purpose |
|---|---|
| `GET /<path>/{sub_token}` | subscription; `<path>` is a panel setting, default `s` (see `subscriptions-and-ua.md`) |
| `GET /settings`, `PATCH /settings` | panel settings (subscription link path) |
| `GET /install/{token}` | node installer script |
| `GET /healthz`, `GET /readyz` | probes |
