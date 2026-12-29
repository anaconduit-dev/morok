[🇬🇧 English](usage-stage2-patch.md) | [🇷🇺 Русский](usage-stage2-patch.ru.md)

Apply to docs/usage.md:

1. In the workspace table change the node-agent row to:
   | `crates/node-agent` | agent on proxy nodes | **stage 2 done** |
2. Add after "Stage 1 contents":

## Stage 2 contents (`crates/node-agent`)

`cli`/`config`/`logging` (env file + CLI), `enroll` + `pki` (local key, CSR, mTLS identity),
`storage/` (SQLite WAL: users, state, traffic buffer, embedded migrations), `xray/` (paths,
binary helpers, local gRPC client, watchdog supervisor), `apply/` (ApplyBaseConfig, user deltas /
full sync / restore, UpdateXrayCore with rollback), `traffic/` (collector, online report),
`control/` (reconnecting ControlStream client, session loop, message handlers), `run` (wiring and
graceful shutdown). Details: [agent-and-pki.md](agent-and-pki.md).
