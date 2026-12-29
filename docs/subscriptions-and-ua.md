[🇬🇧 English](subscriptions-and-ua.md) | [🇷🇺 Русский](subscriptions-and-ua.ru.md)

# Subscriptions `/<path>/{sub_token}`

One public URL per user: `https://<SUB_BASE_URL>/<path>/<token>`. The token is 16-64 characters of
`[A-Za-z0-9_-]` (generated: 32 characters, 192 bits). `rotate-sub-token` invalidates the old link.

## The public path

`<path>` defaults to `s` and is a panel setting (admin UI: **Настройки**, or
`PATCH /api/v1/settings`), stored in the database table `panel_settings`:

* 1-5 segments of `[A-Za-z0-9_-]` (max 32 characters each), e.g. `s` or `vpn/sub`; the first segment
  must not be one the panel keeps for itself (`api`, `assets`, `install`, `healthz`, `readyz`,
  `login`, `nodes`, `groups`, `users`, `subscription`, `settings`, `audit`).
* The change applies immediately, no restart. All links shown in the admin UI and inside the
  subscription page use the new path.
* **The previous path keeps working** (it is moved to the "previous paths" list) so links already
  handed out do not break. Remove it from the list when users have moved on; requests for a removed
  path get `404`.
* Requests are matched in the router fallback, so any path of the shape `/<path>/<token>` (current or
  previous) is a subscription; everything else is the admin SPA or a 404.
* The host part (`SUB_BASE_URL`) stays an environment setting.
* Behind nginx nothing has to change as long as the whole site is proxied (`location /`). If you
  proxy only selected paths, add the new one.

## How a request is handled

1. **Rate limits** per client IP (`TRUST_PROXY_HEADERS` decides whether `X-Forwarded-For` is
   honoured): 120 requests/minute; after 20 *unknown-token* requests in 10 minutes the IP is blocked
   for the rest of the window (429 + `Retry-After`). A shared NAT address can trip this: raise the
   limits in `AppState::new` if needed.
2. Token syntax check, then lookup. Unknown, malformed or rotated token: `404` (no body details).
3. **Format selection**
   1. enabled User-Agent rules in priority order (`exact`, `contains`, `regex`, all case-insensitive);
      the first match fixes the format, may override the template and adds headers;
   2. otherwise built-in detection:

   | Client (UA contains) | Format |
   |---|---|
   | `mihomo`, `clash`, `flclash`, `stash` | Mihomo YAML |
   | `sing-box`, `singbox`, `hiddify`, or starts with `sfa/` `sfi/` `sfm/` `sft/` | sing-box JSON |
   | `happ`, `v2rayng`, `v2rayn`, `streisand`, `shadowrocket`, `nekobox`, `nekoray`, `v2box`, `foxray` | Base64 list of URIs |
   | anything else with `Accept: text/html` | HTML page |
   | anything else | Base64 list of URIs |
4. Servers = enabled inbounds of the user's access groups on non-revoked nodes, **with a
   `public_host`** (inbounds without one are skipped). Name: `<node> - <remark or tag>`; duplicates
   get ` #2`, ` #3`.
5. Response + access log row (`subscription_access_logs`: token *prefix* only, IP, UA, format,
   status; kept 30 days).

All responses carry `Cache-Control: no-store`, `Referrer-Policy: no-referrer`,
`X-Content-Type-Options: nosniff`; the HTML page also a strict CSP.

## Headers for VPN clients (every non-HTML response)

| Header | Value |
|---|---|
| `Subscription-Userinfo` | `upload=0; download=<used billed bytes>; total=<limit or 0>[; expire=<unix>]` |
| `Profile-Title` | `base64:` + brand name |
| `Profile-Update-Interval` | hours (`profile_update_interval_h`) |
| `Announce` | `base64:` + text, only when there is something to say |
| custom headers | global (`custom_headers`) then rule headers; reserved names are ignored |

`Announce` texts (Russian): expired / disabled / traffic exceeded (+ support link), "expires in N
days" (< 3 days left), "less than 10% of traffic left".

## Inactive users

`disabled`, `expired` and `traffic_exceeded` users still get **200** with fresh
`Subscription-Userinfo` and an `Announce`, but an *empty profile* (no servers):

| Format | Body |
|---|---|
| Base64 list | empty |
| Mihomo | `mixed-port: 7890`, `mode: direct`, no proxies, `MATCH,DIRECT` |
| sing-box | only `direct`, `route.final = direct` |
| HTML | status, quota and expiry; no QR code, no install buttons |

so the client refreshes its status instead of treating the link as broken. A *deleted* user or a
rotated token is a 404 (the panel does not remember old tokens, so 410 is not used).

## Share links

`vless://`, `trojan://` (all transports; TLS / Reality), `vmess://` (v2rayN JSON; TLS only, no
Reality), `ss://` (SIP002; plain TCP only). Query parameters: `type`, `security`, `sni`, `fp`, `alpn`,
`pbk`, `sid`, `spx`, `flow`, `path`, `host`, `serviceName`, `mode`. `flow` is sent only on TCP
transports. Combinations a format cannot express are skipped for that client (e.g. Reality over VMess).

## Templates

Mihomo (YAML) and sing-box (JSON) bodies are rendered from a template. Built-in defaults are in
`GET /subscription/settings` -> `defaults`.

* **Mihomo:** a line that consists only of `{{PROXIES}}` is replaced by the proxy entries and
  `{{PROXY_NAMES}}` by `- "name"` items; both keep the line's indentation.
* **sing-box:** the template is a JSON object; inside `outbounds` the string `"{{PROXIES}}"` is
  replaced by the proxy outbounds, and `"{{PROXY_TAGS}}"` inside the `outbounds` array of a
  selector/urltest by their tags. XHTTP servers are omitted (sing-box has no XHTTP).
* Precedence: matching rule's `template` > global template > built-in.
* Templates are checked when saved: rendered with sample servers and parsed (YAML / JSON); errors
  come back as `422`. If a stored sing-box template is somehow invalid at request time the built-in
  one is used and a warning is logged.

## HTML page

Russian-language, responsive, light/dark. Shows brand, username, status badge, quota bar, expiry,
announcement, a QR code of the link, one-click buttons (`happ://add/<url>`,
`hiddify://import/<url>#<name>`, `v2rayng://install-sub/?url=<enc>&name=<enc>`), optional
"download" links from `app_links` (http/https only), a copy button and the support link. All dynamic
text is HTML-escaped; no external resources.

## Try it

```bash
URL=https://sub.example.com/s/<token>
curl -sS -A 'Happ/1.5.0' $URL | base64 -d                       # share links
curl -sS -A 'clash.meta' -D - $URL | head -40                    # Mihomo YAML + headers
curl -sS -A 'sing-box 1.10' $URL | jq .outbounds[0]
curl -sS -H 'Accept: text/html' -A 'Mozilla/5.0' $URL | head
```
