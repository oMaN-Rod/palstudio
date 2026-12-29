# AGENTS.md — PalStudio knowledge base

Single entry point for AI agents **and** human contributors working in this
repository. Read this first. Deeper topic docs live in
[docs/Arch/](docs/Arch/README.md); user/plugin guides live in
[docs/](docs/README.md) (indexed there: `guides/`, `plugins/` + `plugins/api/`, `Arch/`).

**Agent skills live in [`.skills/`](.skills/README.md)**, one folder per
topic, each with a `SKILL.md`: orientation, dev scripts, building, release &
install, Docker, Rust backend, testing, frontend, save files, map, breeding,
game data, networking, remote access (Signal), plugins, mods & Amity, and the
git workflow. After this file, open the skill that matches your task (start
with `palstudio-orientation` if you're new). They're written for any agent;
don't copy them into a tool-specific folder such as `.claude/`.

## What this repo is

PalStudio — a Palworld save-file editor/manager (fork of `palworld-save-pal`).
Rust workspace backend + SvelteKit UI. Ships as a Tauri desktop app
(Windows/Linux/macOS), a browser webapp (wasm worker), and Docker. GPLv3.
**Not affiliated with Pocketpair** — game data stays under its own license
(see `docs/THIRD_PARTY_NOTICES.md`).

⚠️ **This tool rewrites real game saves.** Any code path that writes a save
must back up first (`backup_save_directory`), and tests must only ever touch
fixtures (`tests/fixtures/`, including the wire-contract corpus in `tests/fixtures/contract/`) — never a real save.

## Non-negotiable rules

1. **File size budget: every source/script file stays under ~700–900 lines.**
   Small files = readable by humans and by AI agents without blowing context
   windows. When a file approaches ~700 lines, split it. Existing offenders
   are tracked in [docs/Arch/tech-debt.md](docs/Arch/tech-debt.md) — do not
   grow them; carve out when you touch them.
2. **Before any Rust commit:** `cargo fmt --all`,
   `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`. Each crate's integration tests build as ONE
   binary (`tests/integration/main.rs` wires every `tests/*.rs` in with
   `#[path]`); a new test file must be added there or the guard test fails.
   Run one file with `cargo test -p <crate> --test integration <file>::`.
   The wire-contract suite
   (`cargo test -p ps-server --test wire_contract`) guards the WS protocol —
   a failure means protocol drift, fix the code or consciously update the
   fixture (see `tests/fixtures/contract/README.md`).
3. **Never commit secrets or key material.** `https-*.pem`, `.env`,
   dev DBs (`*.db`, `*.db-wal`, `*.db-shm`) are local artifacts. TLS keys
   belong to the runtime dir (`ps-network` generates them), release signing
   keys live in CI secrets only.
4. **Log architectural work here:** decisions, audits, postmortems, and
   branch-specific deep dives get a dated file under `docs/Arch/` and an
   index line in `docs/Arch/README.md`. If an agent changes architecture,
   it updates the relevant Arch doc in the same change.
5. **Game data JSON (`data/json/`) is generated** by the C# tool
   `../palworld_data_parser` (game `.pak` → JSON). Never hand-edit it;
   use the `scripts/gen-*.mjs` generators (breeding has one:
   `scripts/gen-breeding-data.mjs`).
6. **`modules/ps-server/backups/` holds real save backups** (gitignored).
   Never delete it blindly.

## Repo layout

The layout changed on 2026-12-05/06; old paths (upstream, older commits and
docs) map to new ones in
[docs/Arch/restructure-2026-12-06.md](docs/Arch/restructure-2026-12-06.md).

```
PalStudio/                 ← repo root (this file's directory)
├── modules/               Every ps-* module: the Rust crates (root Cargo.toml: modules/*) + ps-amity.
│   ├── ps-core/           Domain logic: uesave-rs save sessions, DTOs, game data,
│   │                      presets/transfer/steam-id, breeding solver, mods (pure half).
│   │                      No web deps. Key: src/session.rs (SaveSession + world caches),
│   │                      src/savio.rs (PlM/Oodle byte I/O), src/domain/ (typed models).
│   ├── ps-app/            Transport-agnostic app layer: AppState, dispatcher.rs routes
│   │                      Envelope by MessageType (267 wire strings), handlers/ for every
│   │                      feature, plugin registry (bundled pst.* Lua plugins).
│   ├── ps-db/             SQLite (ps-rs.db), DbDriver trait (wasm swaps in OPFS driver),
│   │                      migrations/ (0001–0011), one-time legacy psp.db importer.
│   ├── ps-server/         Axum host: /ws/{client_id}, POST /api/convert/*, SPA static,
│   │                      mod/docker/nexus/steam services, signal/ (WebRTC remote),
│   │                      network.rs (network policy stack, with ps-network).
│   ├── ps-network/        Pure network-policy crate: listen modes, allowlists, PIN, TLS.
│   ├── ps-desktop/        Tauri v2 shell (binary `palstudio`), spawns ps-server on 127.0.0.1:5174.
│   ├── palstudio/         Launcher CLI (serve, service install, first-run provisioning).
│   ├── ps-web/            wasm-bindgen engine for the browser (worker), OPFS DB driver.
│   ├── ps-plugin/         Lua plugin host: sandbox (256 MiB / 120 s / cancellable),
│   │                      capabilities model, typed field access, never panics.
│   ├── ps-lua-sys/        Raw Lua 5.4.8 FFI (vendored), unsafe-only, wasm stubs.
│   └── ps-amity/          UE4SS C++ mod (live game bridge): own CMake build, NOT a Cargo
│                          crate (Cargo.toml excludes it; .dockerignore drops it).
├── frontend/              SvelteKit SPA (bun). lib/data/ = reactive singletons,
│                          lib/worker/ (wasm + ooz), 3 transports (see below).
├── ui_build/              (generated, gitignored) the frontend's static build output
│                          (svelte.config.js `pages: '../ui_build'`); served by ps-server,
│                          bundled by Tauri/Docker/release zips. Rebuild, never edit.
├── cloudflare/            The palstudio.app Cloudflare Worker + its wrangler.jsonc: WebRTC
│                          signaling broker, TURN minting, /install UA router
│                          (src/install.ts), and the website (serves ui_build/).
├── data/json/             Generated game data (35 files: pals, items, breeding, meshes, l10n…).
├── tests/fixtures/        Save fixtures shared by every crate's tests (never real saves), and
│                          contract/: golden WS fixtures replayed by the wire-contract test. Load-bearing.
├── scripts/               Build/install/data tooling; catalogue in scripts/README.md.
├── docs/                  README.md (index), guides/ (rust-dev-guide, install),
│                          plugins/ (authoring guide + api/ reference),
│                          Arch/ (architecture KB + dated audits).
├── .github/               CI (ci.yml), desktop/release/amity/web/docker workflows.
├── docker/                Dockerfile (+ Dockerfile.dockerignore), compose.yml, compose.build.yml.
├── install/               desktop.sh/.ps1 (served as palstudio.app/install.sh/.ps1),
│                          server.sh/.ps1 (fetched from GitHub by URL; old
│                          scripts/install-server.* paths are forwarding stubs).
└── dev.sh, dev.ps1        One-shot dev launchers (all modes; --check for preflight).
```

Outside the repo (parent dir `/mnt/dev/Dev/Coding_Projects/PalStudio/`):
`PalStudio_Install/` (self-hosted `/install` endpoint stand-in — has its own
AGENTS.md), `.SaveData/` (real save archives used as test material),
`palworld_data_parser/` (C# game-data generator), `.OtherTools/` (reference
tools), `Palworld Font/` (font build), `.PST_archived/` (predecessors).

## Save-file pipeline (short form)

`select_save` → `Level.sav` (+ meta/worldoption/players) → `savio::read_sav_bytes`
(PlM container, Oodle decompress) → uesave GVAS parse **with the Palworld type
registry installed** → `SaveSession` builds HashMap indexes + summaries, players
lazy-loaded → edits mutate typed structs → write = backup first, re-serialize,
re-compress, write Level.sav + Players/ + GPS. Full detail:
[docs/Arch/save-files.md](docs/Arch/save-files.md).

**The one trap:** any edit that inserts/removes character/container map entries
MUST call `SaveSession::invalidate_performance_caches()` — it is currently
unenforced, and a stale index silently resolves the wrong pal.

## Persistence (where things live)

| What | Where |
|---|---|
| Settings, presets, UPS, servers, blueprints, plugins, mods | `ps-rs.db` (SQLite, WAL; dev: `.dev/`; Docker: the `palstudio-db` volume; desktop: per-user dir) |
| Save backups | `<app_root>/backups/steam/<world>_<timestamp>/` (`PS_APP_ROOT` env or cwd); GPS gets a sibling `.backup` |
| Docker server mounts | `<app_root>/servers/<name>/{saves,mods,logicmods,nativemods}` |
| TLS cert/key | app dir = DB parent dir (`https-cert.pem`, `https-key.pem`) |
| Lua LSP + plugin workspaces | `/lua-language-server/`, `/plugin-workspaces/` (gitignored) |
| Plugin capabilities/storage | `ps-rs.db` (`plugins`, `plugin_storage`) |

## Frontend ⇄ backend

Three transports behind one `Transport` interface
(`frontend/src/lib/states/websocketState.svelte.ts`):
1. **WebSocket** `GET /ws/{client_id}` — JSON frames `{type, data}`, request/
   response via per-type promise queues (this is the "message API": 267 wire
   strings in `modules/ps-app/src/messages.rs`; older docs saying "123" are stale).
2. **Worker transport** — ps-web wasm engine in a Web Worker (webapp build).
3. **Signal** — WebRTC remote access via the signaling broker in `cloudflare/`.

REST is used only for `POST /api/convert/sav-to-json|json-to-sav` (raw editor,
non-worker targets). `docs/guides/rust-dev-guide.md` describes the wire-contract
harness in full.

## Dev commands

See [docs/guides/rust-dev-guide.md](docs/guides/rust-dev-guide.md) (canonical). Quick form:

```bash
cargo run -p ps-server -- --dev        # backend 127.0.0.1:5174
(cd frontend && bun install && bun run dev:web)   # or from repo root: dev.sh --web
(cd modules/ps-desktop && cargo tauri dev)     # desktop hot-reload
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                 # incl. wire contract
./dev.sh --check                       # environment preflight report
```

Version is single-sourced in `[workspace.package]` (bump with `scripts/bump.sh`
or `scripts/bump.ps1`). **Build numbers** tell apart builds of one version:
`modules/ps-app/build.rs` stamps the commit count (`git rev-list --count HEAD`)
and short hash into every binary (`ps_app::build_info`). `get_version` sends
`1.6.0+412.a1b2c3d` (semver build metadata, ignored by the update check); the UI,
window title and `palstudio --version` show `v1.6.0 (build 412 · a1b2c3d)`. Local
build scripts name artifacts `PalStudio-1.6.0-b412-…`; release tags and CI asset
names stay `vX.Y.Z[-pre]` (install scripts and the launcher match them), with the
build in the release notes. CI checks out full history for the count; a shallow
clone or no `.git` (Docker) gives no number unless `PS_BUILD_NUMBER` /
`PS_BUILD_COMMIT` are set. Pre-releases: `v1.6.0-beta.1` → `-rc.1` → `v1.6.0`.

## Branch model (read before committing)

Remotes: `origin` = oMaN-Rod/palworld-save-pal, `apple` = appleforever11's
fork. Active lines:

- `v1.6.x` — the working line (renamed from `v1.5.x-opt` on 2026-12-08 for the
  1.6 version bump; before that `v1.5.x-install-networking`):
  everything on local `v1.5.x` (UI/phone layout, blueprint import, breeding
  data) **plus** the networking work (HTTPS hosting, network policy/allowlist
  stack, Tailscale/Funnel, hardened WS, install tooling
  `scripts/install-server.*`) and upstream `origin/v1.5.x` (= `origin/main`)
  through 2026-12-19 (`5640d560`, the Palworld v1.1 update), brought in by
  cherry-pick and then recorded with `git merge -s ours origin/main` on
  2026-12-28, so newer `origin/main` work can be merged normally. The CentrixNodes partnership is hidden by `CENTRIX_ENABLED` in
  `frontend/src/lib/partners/centrixnodes.ts`. Network architecture:
  [docs/Arch/networking.md](docs/Arch/networking.md); its audit trail:
  `docs/Arch/networking-audit-*.md`.
- `v1.5.x` — older line; local `v1.5.x` was rebased and has diverged from
  `origin/v1.5.x`, so bring upstream work in by cherry-picking new commits,
  not by merging `origin/v1.5.x` (that drags back pre-rebase duplicates).
- `backup/*` — safety snapshots (pre-rebase tip, uncommitted work); never
  delete without checking they are contained elsewhere.

`v1.6.x` keeps the crates in `modules/` (since 2026-12-06; `crates/` from
2026-12-05), `ps-amity` in `modules/ps-amity/`, and the UI in `frontend/`, while
upstream still has them at the root. Cherry-picks follow
the move: edits land on the moved files, and with
`git config merge.directoryRenames true` (set in this clone) files upstream
adds under `ps-core/` etc. are placed in `modules/ps-core/` without a conflict.

Check `git log --oneline <branch>..<other>` and `git status` before assuming
what is where; never assume the working tree matches the branch you're
discussing.

## Optimization interests (active focus)

Save-parse/convert speed and networking quality. Parse is single-threaded
(`spawn_blocking` only) — parallel player parsing is the main untapped win.
Full roadmap: [docs/Arch/tech-debt.md](docs/Arch/tech-debt.md).
