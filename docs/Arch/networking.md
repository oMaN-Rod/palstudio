# Network policy stack

**Describes `v1.6.x`** (formerly `v1.5.x-opt`) (the networking work began on
`v1.5.x-install-networking`). The `ps-network` crate does not exist on the
older `v1.5.x` line, which still has the plain `ws.rs` + static SPA server.

## Ten-line model

1. **Pure policy crate `ps-network`** — `config.rs` holds the persisted
   `NetworkConfig` (listen mode `localhost|lan|tailscale|wan`, port, CIDR
   allowlists for connect/write + `AllowMode`, PIN/PBKDF2, funnel/HTTPS/
   asset-transport flags) as JSON in the `meta` table; `policy.rs` is the pure
   decision engine `(config, peer IP) → PeerAcl`.
2. **Runtime** — `modules/ps-server/src/network.rs` (`NetworkRuntime`) owns live
   config (RwLock + generation counter), persists it, is the single writer of
   funnel/UPnP state.
3. **Enforcement is per-request, not per-socket** — the listener binds broadly
   (`listener_bind_ip`), and the outermost axum middleware `network_gate`
   (router.rs) computes verdict + asset-transport + PIN-session + write
   authorization for every request.
4. **Peer identity** — socket IP; except when `funnel_enabled` and the socket
   is loopback, where the leftmost `X-Forwarded-For` is trusted (Tailscale
   Funnel shape). Unparsable forwarded headers fail closed; forwarded peers
   are judged by `evaluate_forwarded` (allowlists yes, mode audience no).
5. **Empty allowlist semantics** — `AllowMode` (Open/Balanced/Strict) selects
   the fallback audience; a non-empty list overrides the mode audience (except
   Localhost). Loopback is always the trusted seat. Auth-on-without-PIN fails
   closed for network peers.
6. **WS** — upgrade stamps the connection with its ACL; per-message
   re-evaluation; policy changes revoke live sockets within 1 s
   (`policy_generation`); write allowlist enforced per message in the
   dispatcher (`is_read_only`).
7. **HTTPS** — native rustls (`https_listener.rs`); self-signed cert from
   `modules/ps-network/src/https.rs` with tailscale IPs as IP-SANs; `asset_transport`
   (`https` / `https-http` / `loopback`) separately gates cleartext for
   non-loopback peers; Docker healthcheck probes http then `-k https`.
8. **Reconcile** — boot + every 6 h (`run_network_reconciler`) best-effort
   re-applies Funnel (`tailscale funnel --bg <port>`) and UPnP; failures log
   loudly, never fatal; config changes commit DB first, then reconcile with
   rollback.
9. **Tiers** — `NetworkTier` (Desktop/LocalWebapp/Hosted/WebSuite) clamps the
   *effective* config read-only; locked websuite serves WAN but refuses edits
   unless `--allow-network`.
10. **Env overrides** — `PS_LISTEN/PS_PORT/PS_PIN/PS_HTTPS` seed once
   (`PS_NETWORK_ENV=firstboot`) or re-apply every boot (`=always`, Docker);
   legacy rows are normalized toward less exposure (`normalize_legacy`).

## Module map

| Area | Files |
|---|---|
| Config + validation + normalization | `modules/ps-network/src/config.rs` |
| Decision engine | `modules/ps-network/src/policy.rs` |
| HTTPS cert (self-signed, tailscale SANs) | `modules/ps-network/src/https.rs` |
| Tailscale CLI integration (probe/funnel/status) | `modules/ps-network/src/tailscale.rs` |
| PIN sessions, rate limiting | `modules/ps-network/src/auth.rs` |
| Listener/bind/HTTPS host | `modules/ps-server/src/lib.rs`, `https_listener.rs` |
| Runtime, sessions API, reconcile | `modules/ps-server/src/network.rs` |
| Per-request gate | `modules/ps-server/src/router.rs` (`network_gate`) |
| WS + per-connection ACL | `modules/ps-server/src/ws.rs` |
| Service control API | `modules/ps-server/src/service_control.rs` |

## Install tooling (same branch)

- `install/server.sh` (~577 l) / `install/server.ps1` (~328 l):
  server installs — download release bundle, verify **Ed25519-signed
  checksum manifest**, stage, migrate `ps-rs.db`, swap prefix, install
  systemd/launchd/Windows-scheduled-task service, health check with rollback.
- `scripts/test-install-flow.sh` + `install-mock-server.py`: flow tests
  against a mock release host (desktop installer paths).
- `cloudflare/src/install.ts`: the `palstudio.app/install` UA router
  (curl→sh, PowerShell→ps1, browser→releases) + vitest matrix;
  `PalStudio_Install/server.py` is a 1:1 self-hosted mirror of that table.

## Audit trail

Findings and fix statuses live in
[networking-audit-2026-11-05.md](networking-audit-2026-11-05.md) — read it
before changing this stack; several behaviors that look odd (fail-closed auth,
forwarded-header distrust, Secure-cookie rules) are deliberate invariants.
