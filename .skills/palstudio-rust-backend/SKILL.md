---
name: palstudio-rust-backend
description: Work in PalStudio's Rust Cargo workspace — what each crate owns and may depend on, how a WebSocket message is routed (MessageType, dispatcher, ExtRouter, read-only allowlist), the step-by-step for adding a new message type end to end, ps-db migrations, uesave-rs, and the pre-commit checks.
---

# Rust backend

Workspace root `Cargo.toml` (`members = modules/*`, excludes
`modules/ps-amity`). Canonical guide: `docs/guides/rust-dev-guide.md`.

## Crates and their boundaries

| Crate | Owns | Must not |
|---|---|---|
| `ps-core` | Domain: `session.rs` (`SaveSession`), `savio.rs` (PlM/Oodle I/O), `domain/` (typed pal/player/guild/containers/…), `dto/`, `gamedata.rs`, `breeding/`, `mods/` (pure), `nexus/`, `transfer.rs`, `steam_id.rs`, `convert.rs` | Use web or filesystem-service deps; it builds for wasm32 |
| `ps-app` | `AppState`, `dispatcher.rs`, `messages.rs` (wire strings), `handlers/`, `live/`, bundled Lua plugins (`bundled/pst.*`), `plugin_registry.rs` | Depend on a transport. CI's "ps-app stays transport-free" guard fails on native web deps |
| `ps-db` | `DbDriver` trait (sqlx natively, OPFS on wasm), `migrations/`, per-table modules, `import_legacy.rs` (one-time `psp.db` import) | |
| `ps-server` | Axum host: `router.rs` (+ `network_gate`), `ws.rs`, `api_convert.rs`, `static_files.rs`, `server_ext.rs` (`ServerExtRouter`), mods/servers/nexus/signal/bridge handlers, `network.rs`, `https_listener.rs`, `service_control.rs` | |
| `ps-network` | Pure policy: `config.rs`, `policy.rs`, `https.rs`, `tailscale.rs`, `auth.rs` | |
| `ps-desktop` | Tauri v2 shell; spawns ps-server on 127.0.0.1:5174 | |
| `palstudio` | Launcher CLI: `serve`, `desktop`, `webapp`, service install, first-run bundle provisioning (`bootstrap.rs`) | |
| `ps-web` | wasm-bindgen engine for the browser worker | |
| `ps-plugin`, `ps-lua-sys` | Lua host / vendored Lua 5.4 FFI | |

CI checks these build for wasm:
`cargo check --target wasm32-unknown-unknown --no-default-features -p ps-core -p ps-db -p ps-app -p ps-lua-sys -p ps-plugin`.
A native-only dependency in one of them breaks the webapp.

## How a message is routed

1. `ps-server/src/ws.rs` receives `{type, data}` on `/ws/{client_id}`.
2. `ps_app::dispatcher::dispatch` → `MessageType::from_wire` (unknown types
   are logged and dropped).
3. **Write check:** if the connection is view-only (not in the write
   allowlist), only types in `is_read_only()` run. The list is fail-closed:
   anything not listed, including new types, needs write permission.
4. `route()` matches the `MessageType` → `handlers::<area>::handle_*`
   (`serde_json::from_value(data)?` for the payload). Types ps-app doesn't own
   fall through to the `ExtRouter` (`ServerExtRouter` in
   `ps-server/src/server_ext.rs`: mods, servers, nexus, signal, live bridge).
5. Handlers reply through `ctx.emitter`. Errors become an error frame, and
   panics are caught (`catch_handler_panic`).
6. CPU-heavy work (parse, save) goes through `spawn_blocking`
   (`ps-app/src/blocking.rs`).

## Adding a message type (end to end)

1. **Wire string:** add `MyThing => "my_thing"` in
   `modules/ps-app/src/messages.rs`. The string must be the exact snake_case
   of the variant.
2. **Handler:** `handle_my_thing(req, ctx)` in the right
   `modules/ps-app/src/handlers/<area>.rs` (or a ps-server `*_handlers.rs` +
   `ServerExtRouter` if it needs native services). Put domain logic in
   `ps-core`, not in the handler.
3. **Route:** add the arm in `dispatcher.rs` `route()`.
4. **Read-only?** If it only reads or computes, add it to `is_read_only()`;
   otherwise leave it out.
5. **Frontend:** add `MY_THING = 'my_thing'` to the `MessageType` enum in
   `frontend/src/lib/types/ws.ts`. Call it with
   `sendAndWait<Resp>(MessageType.MY_THING, payload)`
   (`$lib/utils/websocketUtils`), or add a handler under `frontend/src/lib/ws/handlers/`
   for pushed frames.
6. **Worker transport:** `ps-web` calls the same `ps_app::dispatcher::dispatch`
   with a `NullExtRouter`. A type handled in ps-app works in the browser build
   automatically; a type routed through `ServerExtRouter` does **not** exist
   there, so the UI must hide or guard it in the webapp.
7. **Tests:** a Rust integration test (wire it into
   `tests/integration/main.rs`), and a wire-contract fixture if it is part of
   a core flow (`palstudio-testing`).

## Database (`ps-db`)

- Migrations are `modules/ps-db/migrations/NNNN_name.sql` (0001–0011 today),
  embedded via `include_str!` in `src/migrate.rs` (`MIGRATIONS`). To add one,
  create the next number **and** register it in `MIGRATIONS`. Never edit a
  shipped migration; users' DBs have already run it.
- SQL must work on both drivers (sqlx SQLite natively, OPFS SQLite in wasm).
  Go through `DbDriver`/`SqlBuilder`, not sqlx directly.
- The `meta` table holds JSON blobs such as the network config.

## Save parser (uesave-rs)

A git dependency (branch `palworld-v1`), pinned by `Cargo.lock`. To bump it:
`cargo update --package uesave`. For local development, add a
**never-committed** `[patch."https://github.com/oMaN-Rod/uesave-rs.git"]` with
`uesave = { path = "../uesave-rs/uesave" }`. Details: `palstudio-save-files`.

## Server CLI

`ps-server --host 0.0.0.0 --port 5174 --ui-dir <ui> --data-dir <data> --db <ps-rs.db> [--dev] [--hosted]`.
`--hosted` gives the server edition (full network policy); `--dev` adds
dev logging and request timing. The TLS cert/key and `downloads/` go next to
`--db`.

## Before committing Rust

```bash
rustfmt <files you changed>        # the tree isn't fmt-clean; don't run fmt on everything
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p ps-server --test wire_contract
```

Keep files under the ~700–900 line budget. Big handler areas are already
module folders (`servers_handlers/`, `mods_handlers/`, `signal/manager/`…);
add a sibling file rather than growing one. Large inline `#[cfg(test)]`
modules go in a sibling `tests.rs`.
