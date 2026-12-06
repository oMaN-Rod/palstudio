---
name: palstudio-networking
description: Work on how PalStudio exposes itself on a network — the ps-network policy crate, listen modes, connect/write allowlists and AllowMode, PIN sessions, per-request enforcement (network_gate) and per-message write checks, HTTPS/TLS and asset transport, Tailscale/Funnel and UPnP reconcile, network tiers per edition, PS_* environment overrides, and runtime-mode (service) switching.
---

# Networking (PalStudio's own network policy)

This covers PalStudio's own exposure, not the Palworld game servers it
manages. Architecture doc: `docs/Arch/networking.md` (ten-line model + module
map); the user-facing version is `docs/install.md` → "Network policy". The
audit trail is `docs/Arch/networking-audit-*.md`.

## Module map

| Area | File |
|---|---|
| Persisted `NetworkConfig` (mode, port, allowlists, `AllowMode`, PIN/PBKDF2, funnel/HTTPS/asset-transport flags), validation, `normalize_legacy` | `modules/ps-network/src/config.rs` (stored as JSON in the DB `meta` table) |
| Pure decision `(config, peer IP) → PeerAcl` | `modules/ps-network/src/policy.rs` |
| Self-signed cert with Tailscale IP SANs | `modules/ps-network/src/https.rs` |
| Tailscale CLI (probe, status, funnel) | `modules/ps-network/src/tailscale.rs` |
| PIN sessions + rate limiting | `modules/ps-network/src/auth.rs` |
| Live runtime (RwLock + generation counter), persistence, reconcile, sessions API | `modules/ps-server/src/network.rs` (+ `network/`) |
| Per-request gate | `modules/ps-server/src/router.rs` → `network_gate` |
| HTTPS listener (rustls) | `modules/ps-server/src/https_listener.rs` |
| WS connection ACL | `modules/ps-server/src/ws.rs` |
| Per-message write check | `modules/ps-app/src/dispatcher.rs` → `is_read_only()` |
| UI | `frontend/src/routes/network/`, `states/networkState.svelte.ts` |

## The model in brief

- **Listen modes:** `localhost` (default), `lan`, `tailscale`
  (100.64.0.0/10), `wan`. The mode sets the *default audience*. The listener
  binds broadly, and enforcement is **per request**, so switching modes never
  restarts the listener.
- **Allowlists:** `connect` (who may talk at all) and `write` (who may edit;
  everyone else gets a read-only UI). Entries are IPs or CIDRs. A listed
  address is admitted even outside the mode's audience, except in
  `localhost` mode. An **empty** list falls back to the audience chosen by
  `AllowMode` (Open/Balanced/Strict).
- **Loopback** is always trusted and can always write.
- **PIN:** `networkonly` or `always`. PBKDF2-slowed attempts, in-memory
  cookie sessions, and a `/network-unlock` page when locked out. Auth
  required with no PIN set **fails closed** for network peers.
- **Peer identity** is the socket IP. Exception: with `funnel_enabled` and a
  loopback socket, the leftmost `X-Forwarded-For` is trusted (the Tailscale
  Funnel shape). An unparsable forwarded header fails closed.
- **WS:** the upgrade stamps the connection's ACL, every message is
  re-evaluated, and a policy change revokes live sockets within 1 s
  (`policy_generation`).
- **HTTPS:** native rustls with a self-signed cert generated next to the DB
  (`https-cert.pem`/`https-key.pem`; never commit them). `asset_transport`
  (`https` / `https-http` / `loopback`) separately gates cleartext for
  non-loopback peers.
- **Reconcile:** at boot and every 6 h, best-effort re-apply of Funnel
  (`tailscale funnel --bg <port>`) and UPnP (feature-gated, discouraged).
  Failures log loudly but are never fatal. Config changes commit to the DB
  first, then reconcile, with rollback.

## Tiers (`NetworkTier`): what each edition may change

| Context | Network page |
|---|---|
| Desktop (Tauri) | none: localhost by construction |
| `palstudio webapp` / `dev.sh --webapp` | port only; enforced server-side (mode clamped to localhost; PIN/allowlists/UPnP/funnel off) |
| `palstudio serve` / `host`, service, Docker (`--hosted`), `dev.sh --webhost` | full |
| `palstudio websuite` / `ps-server --websuite` | WAN, settings **frozen** (read-only) unless `--allow-network` |

Tiers clamp the *effective* config only. The stored policy is never mutated,
so moving to a hosted context restores it.

## Environment overrides

`PS_LISTEN`, `PS_PORT`, `PS_PIN`, `PS_HTTPS` seed the config once
(`PS_NETWORK_ENV=firstboot`, native installs) or on every boot
(`PS_NETWORK_ENV=always`, Docker). Legacy rows are normalised toward *less*
exposure. Related: `PS_ASSET_TRANSPORT`, `PS_ADMIN_TOKEN`, the `PS_SIGNAL_*`
vars (see `palstudio-remote-signal`), and `PS_BRIDGE_*` (Amity). The server
installer maps `LISTEN`/`PIN` onto these, and compose maps
`PALSTUDIO_LISTEN`/`PALSTUDIO_PIN`. Check `docker/compose.yml` for the
current Docker default (it's `localhost`) rather than prose docs.

## Runtime mode (service ↔ standalone)

The Network page's **Runtime mode** card registers or removes the same
systemd unit, launchd agent or Scheduled Task the installer creates
(`modules/ps-server/src/service_control.rs`). Server/webapp editions only.

## Working rules

- New endpoints and messages are **write-gated by default**. Add a type to
  `is_read_only()` only if it truly doesn't mutate anything.
- Keep policy logic pure in `ps-network` and test it there. Runtime and side
  effects belong in `ps-server/src/network.rs`.
- Anything that widens exposure (new default, new trust of a header) needs a
  dated note in `docs/Arch/` and an update to `networking.md`.
- Test from LAN or Tailscale with `./dev.sh --web-spa` (single port, built
  SPA, Funnel posture probe) or `--webhost` for the full page.
