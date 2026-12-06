# Rust workspace developer guide

The backend is a Cargo workspace (edition 2021): the root `Cargo.toml`
defines it, and its ten crates live in `modules/` beside the C++ mod `modules/ps-amity/`, which the workspace excludes (the UI is in `frontend/`):

| Crate | Role |
|---|---|
| `ps-core` | Domain logic: save sessions over uesave-rs typed structs, DTOs, game-data loading, presets/transfer/steam-id logic, breeding, the pure half of mods. No web deps; builds for wasm32. |
| `ps-db` | SQLite (`ps-rs.db`) behind the `DbDriver` trait (sqlx natively, OPFS on wasm), embedded migrations, one-time legacy `psp.db` importer. |
| `ps-app` | Transport-agnostic app layer: `AppState`, the dispatcher that routes every WS message type, feature handlers, bundled Lua plugins. |
| `ps-server` | Axum host: SPA static serving, `GET /ws/{client_id}` WebSocket, `POST /api/convert/*`, mod/docker/nexus/steam services, `signal/` remote control. Lib + bin. |
| `ps-network` | Pure network-policy crate: listen modes, allowlists, PIN, HTTPS/TLS material. |
| `ps-desktop` | Tauri v2 shell (binary `palstudio`): spawns the embedded server on `127.0.0.1:5174`, native dialogs. |
| `palstudio` | The `palstudio` launcher CLI (serve, service install, first-run provisioning). |
| `ps-web` | wasm-bindgen engine for the browser build (runs in a worker). |
| `ps-plugin` | Lua plugin host: sandbox, capabilities, typed field access. |
| `ps-lua-sys` | Vendored Lua 5.4 FFI (unsafe-only), with wasm stubs. |

`ps_core::mods` is the pure half of mod management: archive analysis and routing (`build_manifest`), target layouts (`resolve_layout`), the `mods.txt` and `PalModSettings.ini` codecs, and the deployment diff (`build_plan`). It never touches the filesystem; routing rules are pinned by JSON fixtures in `modules/ps-core/tests/fixtures/mods/` (see the README there to add one).

Save parsing is provided by [uesave-rs](https://github.com/oMaN-Rod/uesave-rs),
consumed as a **git dependency** (branch `palworld-v1`) pinned to an exact
commit via `Cargo.lock`. To pull newer uesave-rs commits:
`cargo update --package uesave`. To develop against a local checkout, add a
never-committed patch to `Cargo.toml`:

```toml
[patch."https://github.com/oMaN-Rod/uesave-rs.git"]
uesave = { path = "../uesave-rs/uesave" }
```

## Everyday commands

All from the repo root:

```bash
cargo run -p ps-server -- --dev        # backend on 127.0.0.1:5174
(cd modules/ps-desktop && cargo tauri dev)     # desktop app, hot-reload
cargo fmt --all                         # see note below
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                  # unit + integration + wire-contract
cargo test -p ps-server --test integration mods_library_ws::   # one test file
cargo build --profile debugger -p ps-server   # full debug info for gdb/lldb
```

The tree is not rustfmt-clean yet (about 1,900 diffs, tracked in
[docs/Arch/tech-debt.md](../Arch/tech-debt.md)); until it gets one dedicated
formatting commit, format only the files you change (`rustfmt <file>`), so
diffs stay reviewable.

### How tests are laid out

Each crate's integration tests build as **one** test binary:
`<crate>/tests/integration/main.rs` pulls every `tests/*.rs` file in with
`#[path]`, and shared helpers (`tests/common/`, `tests/support/`) are
compiled once there (files reach them with `use crate::common;`). One binary
per file used to link the whole dependency graph 156 times (70 GB of
`target/`). Adding a test file means adding its `#[path]` line to
`main.rs`; a guard test fails if a file is forgotten.

A few ps-server files stay separate `[[test]]` targets in
`modules/ps-server/Cargo.toml`, because they change process-wide environment
variables (or share the locks that serialize those changes) and need a process
of their own; `wire_contract` stays separate so it can be run by name.

The dev profile builds with `debug = "line-tables-only"` (panics and
backtraces keep file:line). Use `--profile debugger` when you need locals in
a debugger.

Frontend type check: `bun run check` (from `frontend/`).

## Server CLI

`ps-server --host 0.0.0.0 --port 5174 --ui-dir ./ui --data-dir ./data --db ./ps-rs.db [--dev]`

On first start, a legacy Python `psp.db` found next to the `--db` file is
backed up and imported (settings, presets, UPS, servers) — once. This is a
one-time compatibility path for upgrades from the retired Python build; it runs
a single time, records a guard, and is inert thereafter.

## Wire-contract harness

`modules/ps-server/tests/wire_contract.rs` guards the WebSocket wire protocol the
Svelte frontend depends on. It starts an in-process Rust server, replays each
committed fixture under `tests/fixtures/contract/<corpus>/<nnn>_<message_type>.json`
in filename order, and asserts response-sequence equality
(`IGNORED_PATHS`, plus dedicated comparators, mask only irreducibly
nondeterministic values). It is a regression net against accidental protocol
drift — **not** a comparison against any prior implementation.

Run it alone:

```bash
cargo test -p ps-server --test wire_contract -- --nocapture
```

The fixtures are committed golden inputs, so the suite always runs and **fails
loudly if the corpus is missing** rather than skipping. See
`tests/fixtures/contract/README.md` for the fixture format and how to update one when a
response legitimately changes.

End-to-end request timing (e.g. `select_save`) shows up in the `--dev`
server logs — no separate perf script is needed.

## Docker

A prebuilt multi-arch image is published to GHCR by
`.github/workflows/docker-publish.yml`; `docker compose up -d` pulls it.
`docker/Dockerfile` is 3-stage: bun UI build → cargo-chef cached Rust build
(`ps-server` only) → debian-slim runtime. The SPA dials its WebSocket
same-origin, so `PUBLIC_WS_URL` defaults to empty and nothing is baked in.
To build locally instead, from the repo root: `docker compose -f
docker/compose.yml -f docker/compose.build.yml up -d --build`. The DB persists
in the `palstudio-db` named volume.

## CI

| Workflow | Runs |
|---|---|
| `ci.yml` | On push/PR (not for docs-only or mod-source-only changes). Two parallel jobs. `test`: dependency guard for `ps-app`, wasm32 checks, unit + integration + doc tests. `frontend`: selected UI tests, broker tests, desktop web build, UI type-check (`bun run check`). |
| `release.yml` | Manual: installers, standalone zips, server bundles, checksums and signatures for a release draft. |
| `desktop-rust.yml` | Manual: Tauri desktop bundles for Windows, Linux and macOS. |
| `docker-publish.yml` | On release (and Docker-file changes on `main`): builds and pushes the multi-arch GHCR image. |
| `amity.yml` | On `modules/ps-amity/**` changes or manually: builds the PS Amity UE4SS mod. |
| `deploy-web.yml` | On release (not prereleases) or manually: deploys palstudio.app, including the install scripts. |
| `nexus-upload.yml`, `discord.yml` | On release: upload the assets to Nexus Mods, announce on Discord. |
