[🇬🇧 English](release.md) | [🇷🇺 Русский](release.ru.md)

# Releases

Releases are built by `.github/workflows/release.yml` and published to GitHub Releases of this
repository. The installers in `morok-deploy` download them from there.

## Cutting a release

1. Set the version in `Cargo.toml` (`[workspace.package] version`), e.g. `0.1.0-rc.1` or `0.1.0`.
2. `cargo check` (updates `Cargo.lock`; the release builds use `--locked`), then commit both files
   and push to `main`; wait until CI is green.
3. Tag that commit and push the tag:
   ```bash
   git tag -a v0.1.0-rc.1 -m "v0.1.0-rc.1"
   git push origin v0.1.0-rc.1
   ```
   `vX.Y.Z` is a stable release (becomes "latest"), `vX.Y.Z-rc.N` is a pre-release.

The workflow refuses a tag that is not on `main`, whose name is not `vX.Y.Z[-rc.N]`, or that does not
match the Cargo version. A tag must never be moved or reused: if a release is bad, delete the release
and the tag and publish the next version.

**Dry run:** Actions -> Release -> *Run workflow* builds everything and keeps the archives as run
artifacts (7 days) without publishing.

## What is published

| File | Contents |
|---|---|
| `morok-panel_<tag>_linux_<amd64\|arm64>.tar.gz` | `morok-panel` (control plane with the admin UI embedded), `LICENSE`, `VERSION` |
| `morok-node_<tag>_linux_<amd64\|arm64>.tar.gz` | `morok-node` (node agent), `LICENSE`, `VERSION` |
| `SHA256SUMS` | SHA-256 of every archive |

Each archive unpacks into a directory with the same name. No configuration or secrets are shipped.
Binaries are built natively on Ubuntu 22.04 (glibc 2.35) and run on Debian 12/13 and Ubuntu
22.04/24.04.

## Verifying a download

```bash
sha256sum -c --ignore-missing SHA256SUMS
gh attestation verify morok-panel_v0.1.0_linux_amd64.tar.gz --repo anaconduit-dev/morok
```

The second command checks the signed build provenance (built by this workflow from this repository).

## Pipeline security notes

* Only GitHub-owned actions are used; the Rust toolchain comes from the runner's `rustup`.
* Workflows run with read-only `contents`; only the `publish` job can write (release, attestations).
* No secrets are used; nothing is built from `pull_request_target`.
* Protect `v*` tags with a ruleset so only maintainers can create them.
