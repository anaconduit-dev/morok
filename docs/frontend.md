# Admin SPA (`frontend/`)

React 19 + TypeScript + Vite + Tailwind CSS v4 + shadcn/ui-style components (Radix dialog / tabs /
alert-dialog, `class-variance-authority`) + TanStack Query + React Router. The UI is in Russian.
The built SPA is embedded into the `xray-control-plane` binary (`rust-embed`) and served by the panel
itself, so production needs no separate web server.

## Screens

| Route | Screen | What it does |
|---|---|---|
| `/login` | Login | Admin sign-in (HttpOnly session cookie, rate-limited server side) |
| `/` | Dashboard | Nodes online / total, users by status, users online now, traffic today / yesterday / month, 30-day bar chart, node table with last config error |
| `/nodes` | Nodes | List, **Add node** (one-time token + `curl \| bash` command), bulk **Update Xray** (pick a version from the GitHub release list; manual URL + SHA-256 as a fallback) |
| `/nodes/:id` | Node | Tabs: inbounds (VLESS/VMess/Trojan/Shadowsocks over TCP/WS/gRPC/HTTPUpgrade/XHTTP with TLS/Reality, key / shortId generators), outbounds and cascades (UUID / password generators), routing rules (ordered, per inbound), read-only compiled `base_config.json`, settings (multiplier, API port, certificate info, revoke, delete); header actions: publish config, **restart Xray**, update Xray, new enrollment token |
| `/groups` | Access groups | Matrix *group x inbound* with staged edits and per-row save; create / rename / delete |
| `/users` | Users | Search + status / group filters, pagination, create / edit / delete, copy subscription link, reset traffic, enable / disable, bulk actions, extend, rotate token / credentials |
| `/subscription` | Subscriptions | Branding and app links, Mihomo / sing-box templates with server-side syntax check, User-Agent rules, global custom headers, live preview |
| `/audit` | Audit log | Filterable admin / system action log |
| `/settings` | Settings | Panel settings stored in the database: public path of subscription links (live preview, previous paths kept until removed) |

Destructive actions always ask for confirmation; every list has a skeleton, an empty state and an
error state with retry; API errors are translated to readable Russian messages.

## Layout

```
frontend/src/
  api/          fetch client (CSRF header, 401 handling) + one module per API area, query keys
  types/        TypeScript mirror of the REST API
  hooks/        TanStack Query hooks, toast / confirm providers, theme, clipboard, debounce
  lib/          format.ts, validators.ts, labels.ts, errors.ts (+ unit tests)
  components/   ui/ (primitives), common/ (Field, States, CopyButton, KeyValueEditor, BarChart ...), layout/
  pages/        one folder per screen; *Form.ts files hold form state <-> payload logic (+ tests)
```

Form logic lives in plain `.ts` modules (`inboundForm.ts`, `outboundForm.ts`, `userForm.ts`,
`ruleForm.ts`) so it is unit-tested without a DOM.

## Development

```bash
cd frontend
npm install                 # first time; commit package-lock.json
npm run dev                 # http://localhost:5173, /api is proxied to the panel
```

The dev server proxies `/api` to `VITE_API_BASE_URL` (default `http://127.0.0.1:8080`, put it into
`frontend/.env.local`). Staying same-origin is what keeps the `SameSite=Strict` session cookie
working. In another terminal run the panel (`xray-control-plane serve`); with a plain-http panel
set `PUBLIC_PANEL_URL=http://...` so the cookie is not marked `Secure`.

Checks (the same as CI):

```bash
npx tsc --noEmit && npm run lint && npm test && npm run build
```

## Building into the binary

```bash
cd frontend && npm ci && npm run build      # -> frontend/dist
cd .. && cargo build --release              # rust-embed bakes frontend/dist into the binary
```

* `crates/control-plane/build.rs` writes a placeholder `frontend/dist/index.html` when the folder is
  missing, so `cargo check` / `cargo test` work on a fresh clone. A release binary built without the
  SPA serves that placeholder; CI verifies the real SPA was embedded.
* Debug builds read `frontend/dist` from disk at run time (no rebuild of Rust needed after
  `npm run build`); release builds embed it.
* `rust-embed` does not notice changes to `dist` by itself; `build.rs` declares
  `rerun-if-changed=../../frontend/dist`, so `cargo build` picks up a fresh SPA build.

## How the panel serves it

* Any `GET` that is not an API / subscription / install route is looked up in the embedded files; a
  path without a file extension is a client-side route and receives `index.html`.
* `/assets/*` (content-hashed by Vite) is cached for a year; `index.html` is `no-cache` with an ETag
  (conditional requests answer 304).
* `index.html` carries `Content-Security-Policy` (`default-src 'self'`, inline styles allowed for
  React `style=` attributes, no inline scripts), `X-Frame-Options: DENY`, `Referrer-Policy:
  same-origin`.
* Unknown `/api/**` paths stay JSON 404s.

## Base path

The UI may live at the site root or under the secret `ADMIN_PATH`. The build therefore uses relative
asset URLs (`base: './'`), `index.html` carries `<base href="/">`, and the panel rewrites that tag to
`/<ADMIN_PATH>/` when it serves the page. `src/lib/basePath.ts` derives the prefix from
`document.baseURI`; the API client, the router (`basename`) and the redirect to the login page use it.
Never hard-code absolute `/...` URLs in the frontend.

## Notes

* The session is an HttpOnly cookie; the SPA never sees the JWT. Mutating requests send
  `X-Requested-With: xray-panel` (required by the API).
* A `401` anywhere sends the browser to `/login`.
* Secrets are never shown again after creation: the enrollment token appears once, Reality private
  keys and cascade credentials come back as `***` (leaving `***` keeps the stored value).
* Language: all strings are inline Russian. To add i18n later, wrap them with a `t()` helper;
  labels shared across screens already live in `lib/labels.ts`.
