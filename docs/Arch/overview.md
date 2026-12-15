# PalStudio architecture overview

Describes `v1.6.x` (formerly `v1.5.x-opt`, which carries both the former `v1.5.x` and
`v1.5.x-install-networking` lines).
Workspace version single-source: `[workspace.package]` in the root
`Cargo.toml` (1.6.0; bump via `scripts/bump.sh` / `bump.ps1`). Build numbers
are stamped from git by `modules/ps-app/build.rs` (see AGENTS.md).

## 1. Crates

| Crate | Role | Notes |
|---|---|---|
| `ps-core` | Domain logic, no web deps | uesave-rs (git dep, branch `palworld-v1`, rev-pinned in Cargo.lock) typed save sessions; `savio.rs` PlM/Oodle byte I/O; `convert.rs` in-memory sav↔json; `gamedata.rs` loads `data/json/` once, Arc-shared; `domain/` typed models (pal, player, guild, containers, blueprint, overview…); `mods/` pure mod logic (no fs; JSON fixtures in `tests/fixtures/mods/`); `oodle.rs` thread-local codec bridge for wasm. Feature `oodle` = native ooz (off for wasm32). |
| `ps-app` | Transport-agnostic app layer | `AppState` (game data, DB driver, session store, plugin registry, live bus); `dispatcher.rs` routes `Envelope` by `MessageType`; `messages.rs` = macro-generated enum, **267 wire strings** (older docs say "123-message API" — stale); `handlers/` one file per feature; `SessionStore` (max 8, survives WS reconnect). |
| `ps-db` | SQLite persistence | Trait `DbDriver` so wasm substitutes an OPFS/sqlite-wasm driver (`sqlx_driver` behind feature `sqlx-driver`); migrations `0001…0011` in `migrations/`; WAL + NORMAL sync, pool max 4; `import_legacy.rs` = one-time Python `psp.db` importer. |
| `ps-server` | Axum host (lib + bin) | `/ws/{client_id}` (per-client loop), `POST /api/convert/*`, SPA static; services: docker (bollard), mods, nexus (OS keyring), palworld_api, steam_news, language_server (lua-language-server LSP), native_process; `signal/` = WebRTC remote control of the same dispatcher (REMOTE_DENYLIST); `network.rs` + the `ps-network` crate hold the network policy stack. |
| `ps-desktop` | Tauri v2 shell | Binary `palstudio`; spawns embedded ps-server on 127.0.0.1:5174 (desktop_mode → no compression layer, native dialogs); `.nxm` link handling. |
| `ps-web` | Browser engine | wasm-bindgen `WebState` in a Web Worker; OPFS DB driver via JS bridge; one session per worker. |
| `ps-lua-sys` | Lua 5.4.8 FFI | Vendored sources, `cc` build; deliberately unsafe-only; wasm via wasi-sdk libsetjmp. |
| `ps-plugin` | Lua plugin host | Sandbox: 256 MiB allocator cap, 120 s wall clock (debug-hook cancellation), capabilities model; typed access via host field specs; **nothing may panic** (links into wasm where panic = abort). |
| `ps-amity` | UE4SS C++ mod | In `modules/` but not a workspace member (excluded in `Cargo.toml`). In-game WebSocket bridge (token-authenticated) for live pal/guild/inventory editing; C++ tests under `core/tests/`; CI gated on the UE4SS fork secret. |

## 2. Request flow (native)

```
UI (SvelteKit) ──WS /ws/{client_id}──▶ ps-server router
                                        │ network gate (per-request ACL/PIN/write check)
                                        ▼
                              ps-app dispatcher (MessageType)
                                        ▼
                       ps-app handlers ──▶ ps-core (SaveSession / GameData / domain)
                              │                      │
                       ps-db (ps-rs.db)        uesave-rs (GVAS)
```

- WS frames are JSON `{type, data}`; 1 connection per client tab; per-message
  ACL re-evaluation; frames are queued, never dropped
  (slow client disconnected at the 64 MiB outgoing budget; `MAX_WS_MESSAGE_BYTES`
  = 64 MiB per frame — a save import must fit).
- `spawn_blocking` wraps parse/save work (`modules/ps-app/src/blocking.rs`).

## 3. UI transports (frontend)

One `Transport` interface (`src/lib/states/websocketState.svelte.ts`), three impls:

1. **WebSocket** — default for desktop/docker. URL from `PUBLIC_WS_URL`, with a
   same-origin fallback when unset (same-origin is the primary path).
2. **Worker** — webapp build (`VITE_TRANSPORT=worker`): same MessageType frames
   into the wasm engine, plus raw `convert_sav_to_json` frames and the sqlite
   OPFS bridge (`$lib/worker/sqlite.ts`).
3. **Signal** — WebRTC via the signaling broker in `cloudflare/` (remote access; the Worker
   also mints TURN creds and serves the `/install` router).

`src/lib/data/` holds ~22 reactive data singletons (game-data caches).
Components import the module they need directly (`$lib/data/items.svelte`,
...); the old `index.ts` barrel and its one-shot codemod are gone.

## 4. Plugins (Lua)

Format: `manifest.json` + Lua (bare `main.lua` or zip). Capabilities
(`save.read/write`, `players`, `gamedata`, `storage`, `ui.dialog`, `log`,
`save.raw` bundled-only) granted per plugin by the user, stored in
`plugins.granted_capabilities`. Runs **in-process inside the backend** —
ps-server natively, or inside the wasm worker in the browser. Bundled plugins
`pst.{cleanup,repair,reset,tools}` compile in via `include_str!`. Editor:
`/plugins/editor` with Monaco + lua-language-server LSP (native only).
No hot reload — plugins are re-read per run; runs are cancellable.
Docs: `docs/plugins/README.md` (authoring guide) and `docs/plugins/api/` (full
schema/API, one file per topic; pinned by `modules/ps-plugin/tests/docs_plugin_api_md.rs`).

## 5. Data pipeline (game data)

`../palworld_data_parser` (C#, CUE4Parse) reads the game `.pak` → JSON/`.glb`
artifacts → `data/json/` (35 files) + `frontend/static/` copies built by
`scripts/gen-json-manifest.mjs`. Mesh JSONs feed the 3D map scene. Breeding
JSONs regenerate via `scripts/gen-breeding-data.mjs` (reference impl: the C#
BreedingCalculator). **Never hand-edit `data/json/`** — generated.

## 6. Build / dev / CI

- `dev.sh` (macOS/Linux, ~1,200 l) / `dev.ps1` (Windows, ~1,600 l): one-shot
  launchers. Modes: `--web` (Vite + ps-server), `--desktop`, `--webapp`
  (worker transport), `--landing`, `--docker`, `--serve`, `--build-desktop`,
  `--build-appimage`, `--build-web`; `--check/--doctor` preflight; writes
  `frontend/.env` (PUBLIC_WS_URL, PUBLIC_DESKTOP_MODE).
- `scripts/`: build, install and data-generator scripts; every one, with its
  callers, is listed in [scripts/README.md](../../scripts/README.md).
- `docker/Dockerfile`: 3 stages — bun UI → cargo-chef (only `-p ps-server`) →
  debian-slim runtime. Healthcheck probes http then `-k https` (TLS-aware).
- `.github/workflows/`: `ci.yml` (two parallel jobs: `test` = ps-app
  dependency guard, wasm32 checks, unit/integration/doc tests; `frontend` =
  signal + broker tests, desktop web build, UI type-check; no fmt or clippy
  step yet),
  `desktop-rust.yml` (Tauri bundles), `release.yml` (signed manifests —
  Ed25519; private key only in CI secret), `deploy-web.yml` (Cloudflare),
  `amity.yml`, `nexus-upload.yml`, `discord.yml`.

## 7. Testing map

| Suite | Where |
|---|---|
| Rust unit/integration | `cargo test --workspace` |
| Wire-contract (protocol guard) | `modules/ps-server/tests/wire_contract.rs` + `tests/fixtures/contract/` |
| Mod-routing fixtures | `modules/ps-core/tests/fixtures/mods/` |
| UI vitest unit/integration | `frontend` (`*.test.ts` colocated) |
| Playwright e2e | `frontend/tests/{e2e,mods,responsive}` (3 configs) |
| cloudflare (Worker) | vitest (`cloudflare/test/`) |
| Amity C++ | `modules/ps-amity/core/tests/` |
