# Networking branch audit — 2026-11-05

Audit of `v1.5.x-install-networking` (worktree tip `fa46e901`). Findings were
verified in source before fixing. Statuses reflect work done the same day in
the worktree; see git log on the branch for the fix commits.

**Verification at audit time:** `cargo check --workspace` clean (ps-desktop
excluded — needs system WebKitGTK); allowlist/CIDR math, precedence rules,
fail-closed auth, forwarded-header distrust, WS queueing, and service-control
gating all verified correct. **No secrets committed** on the branch (the
Ed25519 key in installers is the public verify key; private key only in CI
secret).

## Fixed (P1)

| # | Finding | Where | Fix |
|---|---|---|---|
| 1 | **Cross-site WebSocket hijacking**: no server-side Origin check on `/ws` upgrades. A web page could dial `ws://127.0.0.1:<port>/ws` and inherit the trusted loopback seat (WS upgrades are not CORS-governed). | `modules/ps-server/src/ws.rs` | `ws_origin_allowed()` refuses upgrades whose Origin is neither the Host authority nor a loopback origin; port compared only when both authorities state one (Funnel hostname case); missing Origin (curl/tests) unaffected; `null` origin refused. |
| 2 | **PIN login broken over plain HTTP**: `Secure` was set for every remote peer, so in the documented cleartext LAN mode the browser refuses the cookie and the unlock page loops. `delete_session` also omitted `inbound.forwarded()`, clearing cookies with mismatched attributes. | `modules/ps-server/src/network.rs` (`create_session`/`delete_session`) | Secure now only when the response actually travels TLS (https_enabled / funnel forward / forwarded / `x-forwarded-proto: https`); delete path mirrors create exactly. |
| 3 | **Installers destroyed per-install state on upgrade**: only `ps-rs.db` was carried into the new tree, so `https-*.pem` (cert regeneration + browser trust churn) and `plugin-workspaces/` (user Lua workspaces deleted, LSP re-download) were lost; DB copied without WAL/SHM (committed-but-uncheckpointed transactions dropped). | `scripts/install-server.sh`, `scripts/install-server.ps1` | Both installers now copy WAL/SHM, the TLS pair, and `plugin-workspaces/` during the DB migration. |

## Fixed (P2)

| # | Finding | Where | Fix |
|---|---|---|---|
| 4 | **Bad port change → crash loop**: rebind failure propagated out of `main`'s loop; under systemd this becomes a restart loop on the stored bad config. | `modules/ps-server/src/main.rs` | On rebind failure the previous runtime's policy is restored to the meta table and the listener retries once before giving up. |
| 5 | **`funnel reset` wiped other services' mappings**: the guard accepted "any loopback HTTP targets" as ownership, but `funnel reset` clears the node's whole funnel config. | `modules/ps-network/src/tailscale.rs` (`set_funnel`), `modules/ps-server/src/network.rs` (cleanup path) | Ownership now requires every target to be loopback HTTP on OUR port; anything else refuses with a manual-`funnel reset` instruction. The loose helpers were removed. |
| 6 | **New tailnet peers denied until restart**: the 6 h reconciler never refreshed `tailnet_peer_ips`. | `modules/ps-server/src/lib.rs` (`run_network_reconciler`) | Peers refresh each reconcile pass when listen mode is tailscale. |
| 7 | **Self-heal incomplete**: load-time `validate()` failures (port 0, bad CIDR, bad TTL) still refused startup; env overrides that produced invalid policies killed the container. | `modules/ps-server/src/network.rs` (`NetworkRuntime::load`) | Unusable stored rows degrade to defaults with the raw row preserved; failing/invalid env overrides degrade to the stored policy; first-boot env failure degrades to defaults. |
| 8 | **dev launchers baked WS hosts**: `--webapp`/`--webhost` (dev.sh/dev.ps1) wrote `host:port/ws` into `PUBLIC_WS_URL`, dead-ending any non-local browser; `run_docker`/`Run-Docker` exported `PUBLIC_WS_URL` against the same-origin Docker story. | `dev.sh`, `dev.ps1`, `docker-compose.yml` | webapp/webhost write an empty `PUBLIC_WS_URL` (same-origin); docker paths no longer bake an address; compose comment updated to the same-origin model. |
| 9 | **Installer health check was neither TLS-aware nor discriminating**: an HTTPS-enabled carried-over policy made every probe fail → 30 s → rollback of a healthy install. | `install-server.sh`, `install-server.ps1` | Both probe HTTP then self-signed HTTPS (mirroring the Dockerfile healthcheck; the ps1 wraps the cert callback for the probe only). |
| 10 | **Tailscale trust rejected Homebrew installs**: `trusted_executable` required root ownership of the binary and every ancestor. | `modules/ps-network/src/tailscale.rs`, `install-server.sh` | Root **or** current-euid ownership accepted (group/other-writable still refused); installer gained a non-fatal `owner_trusted_path` (the old `secure_path` `die`d on a user-owned CLI, aborting the install). |
| 11 | **TLS key world-readable window**: key was written then chmod'd. | `modules/ps-network/src/https.rs` | Key file created 0600 from the first byte (`OpenOptions.mode`), chmod retained to repair pre-existing loose files. |
| 12 | **Dead code / clutter**: `$lib/data` barrel had zero importers after the debarrel codemod; codemod could never run again; dead `printf` in installer; stale compose comment. | `frontend/src/lib/data/index.ts`, `scripts/debarrel-data.mjs`, `install-server.sh` | Barrel + codemod deleted (verified zero consumers first); dead statement removed; compose comment rewritten (see #8). |
| 13 | **Untracked TLS keys at repo root risk** (`https-cert.pem`/`https-key.pem` in v1.5.x dev trees). | `.gitignore` | Both filenames ignored. |

## Open (accepted, documented — fix later)

| # | Severity | Finding | Notes |
|---|---|---|---|
| A | P2 | `test-install-flow.sh` exercises the *desktop* installers via the mock; `install-server.sh/.ps1` have no automated flow test and no CI wiring. | Needs a mock release layout (`palstudio-<tag>-server-<platform>.tar.gz` + signed checksums) and a CI step. |
| B | P2 | Windows task is `AtLogOn` + `InteractiveToken` only → headless rebooted host stays down until logon; `RestartCount 3 / 1min` permanently stops the task after 3 quick failures. | Design decision needed (run as service account vs keep InteractiveToken). |
| C | P2 | sh/ps1 parity gaps: ps1 PREFIX validation accepts `C:\Windows`; macOS LibreSSL can't do `openssl pkeyutl -rawin` Ed25519 verification (late confusing failure); ps1 has no tailscale health-check handling. | |
| D | P3 | Session/rate-limiter eviction is HashMap-order, not oldest-first (could reset an attacker's lockout). | One-line fix candidate in `modules/ps-network/src/auth.rs`. |
| E | P3 | SPA fallback `ui_dir.join(decoded_path)` accepts absolute decoded paths → arbitrary-path existence oracle (info leak only; serving stays rooted). | Reject `RootDir`/`Prefix` components in `static_files.rs`. |
| F | P3 | `ps-server listening on http://…` log line is wrong when TLS is on. | Cosmetic. |
| G | P3 | `get_status` exposes funnel URLs to any admitted read peer. | Consider gating behind the local seat. |
| H | P3 | `IpNet::parse` accepts `+8`-style prefix quirks. | Tighten with a digits-only check. |
| I | P3 | `signal-broker/install.ts` UA table is hand-duplicated in `install-mock-server.py` (third copy in `PalStudio_Install/server.py`). | Cross-check in tests or share the table. |
| J | P2 | Locked websuite default posture: `asset_transport=https` + `https_enabled=false` → every remote request 426s; only a boot warning explains it. | Product decision: default websuite transport to `https-http` or require explicit HTTPS. |
| K | — | `install-server.ps1` edits could not be parser-checked here (no PowerShell on the audit machine). | Re-run `pwsh` parse or the installer once in CI/Windows. |
| L | **P1 (pre-existing, not from this audit's fixes)** | `modules/ps-server/tests/session_persistence_ws.rs::eject_of_non_attached_id_leaves_other_connection_intact` fails on the **pristine branch** (verified by stashing the audit fixes and re-running): `save_modded_save` returns `Core(Io(Os code 2 NotFound))`. Backup root-copy and GPS write paths are defensively guarded; the failing write needs its own trace (candidates: `session.gps.file_path` pointing into a dropped/nonexistent parent, or a player/dps write whose source was discovered as bytes). All other 856 tests in `-p ps-server -p ps-app` pass. | Investigate with `RUST_BACKTRACE=1` and an eprintln probe on each write in `write_steam_modded_save` / `write_gps_if_loaded`. |

## Verification record (2026-11-05)

- `cargo check --workspace --exclude ps-desktop` → exit 0.
- `cargo clippy -p ps-server -p ps-network --all-targets` → no warnings in
  modified files (two pre-existing lints noted: `connection_loop` arity,
  `trim().split_whitespace()` in tailscale text parsing).
- `cargo test -p ps-network` → 42 passed / 0 failed.
- `cargo test -p ps-server -p ps-app` → **856 passed / 1 failed**, the one
  failure being the pre-existing session-persistence case above (item L),
  reproduced identically on the pristine branch.
- `bash -n dev.sh scripts/install-server.sh` → clean.
- `cargo fmt --all` is repo policy, but the branch is NOT formatted with this
  toolchain's rustfmt (running it repo-wide rewrites ~150 unrelated files —
  that reformat was reverted; only modified files are fmt-clean). Decide on a
  rustfmt version/edition pin before the next full-format pass.
