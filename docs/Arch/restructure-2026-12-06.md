# Repository restructure (2026-12-05 → 2026-12-06)

What changed in the folder layout of `v1.5.x-opt`, why, what every folder is
now, which paths moved where, what had to change for the move to keep working,
what was considered and rejected, and how to work across the old and new
layouts. Written for contributors and agents arriving after the move; if a
path in an older doc, commit, issue or upstream branch does not exist, the
[path map](#2-path-map-old--new) below says where it went.

Contents:

1. [Why](#1-why)
2. [Path map (old → new)](#2-path-map-old--new)
3. [The layout now](#3-the-layout-now)
4. [Rules the layout follows](#4-rules-the-layout-follows)
5. [What had to change for the move](#5-what-had-to-change-for-the-move)
6. [Files that are not part of the repo](#6-files-that-are-not-part-of-the-repo)
7. [Build-speed work that came with it](#7-build-speed-work-that-came-with-it)
8. [Code and docs reorganized on the same branch](#8-code-and-docs-reorganized-on-the-same-branch)
9. [Decisions considered and rejected](#9-decisions-considered-and-rejected)
10. [Working with upstream (old layout)](#10-working-with-upstream-old-layout)
11. [Verification status](#11-verification-status)
12. [Commit list](#12-commit-list)

---

## 1. Why

Before the move, the repo root held thirteen code folders side by side with
build scripts, compose files and the Worker config:
`ps-app ps-core ps-db ps-desktop ps-lua-sys ps-network ps-plugin ps-server
ps-ui ps-web palstudio ps-amity signal-broker`, plus gitignored leftovers
from the project's earlier name. Nothing at the top level said which
folders were Rust, which was the UI, which was a game mod and which was a
cloud service.

Goals, as the branch owner put them: a clean folder setup where all the
`ps-*` modules sit in one subfolder and the UI in its own, docs and scripts
that are organized and indexed, faster builds — without dropping anything
any commit had already added.

The result: the root now has one folder per kind of thing (`modules/`,
`frontend/`, `cloudflare/`, plus data, docs and scripts), and every name
says what is inside.

---

## 2. Path map (old → new)

| Old path (upstream `v1.5.x`, and this branch before 2026-12-05) | New path | Notes |
|---|---|---|
| `ps-core/` | `modules/ps-core/` | Rust crate. Was `crates/ps-core/` on 2026-12-05 only. |
| `ps-app/` | `modules/ps-app/` | Rust crate. |
| `ps-db/` | `modules/ps-db/` | Rust crate. |
| `ps-server/` | `modules/ps-server/` | Rust crate. |
| `ps-network/` | `modules/ps-network/` | Rust crate (from the networking line). |
| `ps-desktop/` | `modules/ps-desktop/` | Rust crate (Tauri shell). |
| `ps-web/` | `modules/ps-web/` | Rust crate (wasm engine). |
| `ps-plugin/` | `modules/ps-plugin/` | Rust crate. |
| `ps-lua-sys/` | `modules/ps-lua-sys/` | Rust crate. |
| `palstudio/` | `modules/palstudio/` | Rust crate (launcher CLI). |
| `ps-amity/` | `modules/ps-amity/` | C++ UE4SS mod; **not** a Cargo crate (see [§4](#4-rules-the-layout-follows)). |
| `ps-ui/` | `frontend/` | SvelteKit UI. |
| `signal-broker/` | `cloudflare/` | The palstudio.app Cloudflare Worker. |
| `wrangler.jsonc` (root) | `cloudflare/wrangler.jsonc` | Lives beside the Worker it configures. |
| `crates/` (2026-12-05 → 2026-12-06) | `modules/` | Interim name; see [§9](#9-decisions-considered-and-rejected). |

Unchanged: `contract/`, `data/`, `docs/`, `scripts/`, `tests/`, `.github/`,
`dev.sh`, `dev.ps1`, `install.sh`, `install.ps1`, `Dockerfile`,
`docker-compose*.yml`, `Cargo.toml`, `Cargo.lock` (no dependency changed).
Crate names, binary names, the deployed Worker name and the release-artifact
layouts are all unchanged: only folders moved.

---

## 3. The layout now

```
PalStudio/
├── modules/              every ps-* module
│   ├── ps-core/          domain logic: save sessions, DTOs, game data, breeding, mods (pure)
│   ├── ps-app/           transport-agnostic app layer: AppState, dispatcher, handlers
│   ├── ps-db/            SQLite (ps-rs.db), DbDriver trait, migrations/
│   ├── ps-server/        Axum host: WebSocket, convert API, services, signal client
│   ├── ps-network/       network-policy crate: listen modes, allowlists, PIN, TLS
│   ├── ps-desktop/       Tauri v2 desktop shell (binary `palstudio`)
│   ├── palstudio/        launcher CLI (serve, service install, first-run)
│   ├── ps-web/           wasm-bindgen engine for the browser build
│   ├── ps-plugin/        Lua plugin host (sandbox, capabilities)
│   ├── ps-lua-sys/       raw Lua 5.4.8 FFI (vendored)
│   └── ps-amity/         C++ UE4SS mod (live in-game bridge), own CMake build
├── frontend/             SvelteKit SPA (bun); builds to ../ui_build
├── cloudflare/           palstudio.app Worker + wrangler.jsonc
├── contract/             golden WebSocket fixtures for the wire-contract test
├── data/json/            generated game data (never hand-edited)
├── tests/fixtures/       save fixtures shared by every crate's tests
├── scripts/              build / install / data-generator scripts (catalogued in README)
├── docs/                 documentation (index: docs/README.md)
├── .github/              CI and release workflows
├── AGENTS.md             agent/contributor entry point: rules, layout, branch model
├── Cargo.toml            Rust workspace root (members = modules/*)
├── dev.sh, dev.ps1       one-shot dev launchers
├── install.sh, install.ps1  public one-line installers (fetched by URL: do not move)
├── Dockerfile, docker-compose.yml, docker-compose.build.yml
└── README.md, LICENSE, THIRD_PARTY_NOTICES.md
```

What each top-level folder is for:

| Folder | Kind | Built by | Consumed by |
|---|---|---|---|
| `modules/` (Rust) | Cargo workspace members | `cargo` from the repo root | each other, the desktop app, the server, the wasm build |
| `modules/ps-amity/` | C++ (CMake) | `modules/ps-amity/scripts/build.ps1` on Windows, `amity.yml` in CI | packaged as a UE4SS zip; bundled into the desktop installer |
| `frontend/` | SvelteKit (bun) | `bun run build:desktop` / `build:web` | ps-server serves it; Tauri, Docker, the release zips and the Worker ship it |
| `cloudflare/` | Cloudflare Worker (TypeScript) | `wrangler` | runs as palstudio.app: signaling broker, TURN credentials, `/install` router, website |
| `contract/` | test data | — | `modules/ps-server/tests/wire_contract.rs` |
| `data/json/` | generated data | `../palworld_data_parser` + `scripts/gen-*.mjs` | every runtime (server, desktop, wasm, UI) |
| `tests/fixtures/` | test data | — | every crate's tests |
| `scripts/` | tooling | — | developers, CI, dev.sh/dev.ps1 ([scripts/README.md](../../scripts/README.md)) |
| `docs/` | documentation | — | humans and agents ([docs/README.md](../README.md)) |

---

## 4. Rules the layout follows

1. **`modules/` holds every `ps-*` module**, whatever its language. The ten
   Rust crates are Cargo workspace members through the glob
   `members = ["modules/*"]`; `ps-amity` is listed in the workspace's
   `exclude`, because Cargo would otherwise try to read a `Cargo.toml` that
   C++ code does not have. A new Rust crate needs only a folder under
   `modules/`; a new non-Rust module also needs an `exclude` entry.
2. **Every module is exactly two levels below the repo root.** Any path from
   inside a module to the root is `../../` from the module folder (one more
   `../` per folder deeper). This is what `include_str!`, `CARGO_MANIFEST_DIR`
   joins, `tauri.conf.json` and the amity scripts rely on. Moving a module to
   a different depth means recomputing those paths (see [§5](#5-what-had-to-change-for-the-move)).
3. **`frontend/` is its own bun project** with its own `package.json` and
   lockfile; nothing in `modules/` depends on its `node_modules`. It builds
   to the root's `ui_build/` (`svelte.config.js`: `pages: '../ui_build'`).
4. **`cloudflare/` is self-contained**: code, tests, `package.json` and
   `wrangler.jsonc` together. Wrangler resolves every path in the config
   against the config file (`main: src/index.ts`, assets `../ui_build`) and
   reads `.dev.vars` (local `TURN_SECRET`) from the same folder.
5. **Release artifacts keep their own layout**, independent of the repo's:
   the Windows standalone zip is `bin/ + ui_build/ + data/ + ps-amity/dist/`,
   installers bundle `ui/`, `data/` and `amity/` as resources, the Docker
   image has `/app/ui`. The repo move did not change any of them, so
   existing installs and update paths keep working.
6. **The deployed Worker is still named `ps`** in `wrangler.jsonc`. The folder
   name is a repo detail; renaming the Worker would create a second service
   on Cloudflare.
7. **Generated output and personal data stay out of git** ([§6](#6-files-that-are-not-part-of-the-repo)).

---

## 5. What had to change for the move

Everything below was rewritten in the move commits and checked afterwards
(see [§11](#11-verification-status)).

### Cargo and Rust code

- `Cargo.toml`: `members = ["modules/*"]`, `exclude = ["modules/ps-amity"]`,
  and every `[workspace.dependencies]` path (`path = "modules/ps-core"`, …).
  `Cargo.lock` did not change.
- Paths that leave a crate gained one `../` in the first move (root →
  `crates/`), because each crate went one level deeper:
  - `include_str!`/`include_bytes!` targets such as
    `../../data/json/...` and the wire-contract fixtures;
  - eleven `CARGO_MANIFEST_DIR` joins (`.join("..")` → `.join("../..")`);
    four deliberate path-traversal tests were left alone;
  - twelve `.parent()` chains gained `.and_then(std::path::Path::parent)`,
    e.g. `repo_root()` in `modules/ps-desktop/src/main.rs`.
- The `crates/` → `modules/` rename kept the depth, so only the folder name
  in paths changed.
- Paths written relative to the **repo root** inside Rust code (not starting
  with `../`) need the `modules/` prefix too. The first move missed one: the
  ps-plugin doc test opened `ps-app/src/bundled/pst.cleanup/main.lua`; it now
  opens `modules/ps-app/...`. A search found no others, but only the full
  test suite proves it (see [§11](#11-verification-status)).
- `ps-amity` went from the root to `modules/`, two levels deeper. The
  ps-server bridge tests read its protocol fixtures as
  `include_str!("../../ps-amity/fixtures/...")` (from `modules/ps-server/tests/`).
- `modules/ps-desktop/src/main.rs`: an unpackaged desktop app sets
  `PS_AMITY_BUNDLE_DIR` to `modules/ps-amity/dist` when it exists (a checkout)
  and otherwise to `ps-amity/dist` (the standalone zip's layout).

### ps-amity's own scripts

- `scripts/build.ps1` and `scripts/setup-workspace.ps1` find the repo root at
  `$PSScriptRoot\..\..\..` (was `..\..`). Their default build workspace is
  still `amity-build/` beside the repo.
- `scripts/package-mod.ps1 -Bundle` copies the mod zip to the sibling
  `ps-desktop\resources\amity` (both now live in `modules/`).

### Tauri

- `modules/ps-desktop/tauri.conf.json`: `beforeDevCommand`/`beforeBuildCommand`
  run in `../../frontend`; resources are `../../ui_build` → `ui` and
  `../../data` → `data`.

### Frontend

- `frontend/package.json`: `build:wasm` and `build:web` run wasm-pack in
  `../modules/ps-web` with `--out-dir ../../frontend/src/lib/wasm/ps`.
- A test and several code comments that cite Rust files use `modules/...`.

### Docker

- `Dockerfile`: `COPY modules modules`. The old Dockerfile copied a fixed
  list of crate folders that missed `ps-network` and `palstudio`; copying the
  one folder fixes that, and new crates are picked up automatically.
- `.dockerignore`: `modules/ps-amity` stays out of the build context, so mod
  edits never invalidate the cached cargo layers.

### CI workflows (`.github/workflows/`)

| Workflow | Change |
|---|---|
| `ci.yml` | Paths updated. Also split into two parallel jobs, `test` (Rust) and `frontend` (UI tests, Worker tests, desktop web build, `svelte-check`), and switched from `paths-ignore` to `paths` with negations: docs and `modules/ps-amity/**` skip CI, except `modules/ps-amity/fixtures/**`, which the Rust bridge tests read. |
| `amity.yml` | Triggers on `modules/ps-amity/**`; runs `palstudio/modules/ps-amity/scripts/*.ps1`. |
| `desktop-rust.yml`, `release.yml` | `palstudio/frontend`, `palstudio/modules/ps-desktop`, `palstudio/modules/ps-amity`. `release.yml` still stages the mod as `ps-amity/dist` inside the standalone zip (rule 5). |
| `deploy-web.yml` | `working-directory: frontend`; deploys with `wrangler deploy --config cloudflare/wrangler.jsonc` from the repo root, so the action still installs only wrangler. |
| `docker-publish.yml` | No change needed (builds the root `Dockerfile`). |
| `discord.yml` | Its links point at upstream's GitHub URLs, which keep upstream's layout. |

Every workflow parses, and every `working-directory` it names exists.

### Dev launchers and scripts

- `dev.sh`: `PS_DESKTOP_DIR`, `PS_WEB_DIR`, the server/UI presence check and
  the wasm staleness scan use `modules/...`.
- `dev.ps1`: the same, plus `$AmityDir` (`modules\ps-amity`), `$BrokerDir`
  (`cloudflare`), the `wrangler.jsonc` check and `.dev.vars` (now in
  `cloudflare/`).
- `scripts/build-desktop.sh|.ps1`, `build-appimage.sh`, `bump.ps1`,
  `gen-relic-*.mjs`: `modules/ps-desktop`, `modules/ps-core`.
- `scripts/install-mock-server.py`: comments point at
  `cloudflare/src/install.ts`, which it mirrors.

### Cloudflare Worker

- `cloudflare/wrangler.jsonc`: `main: "src/index.ts"`, assets
  `"../ui_build"`; Worker `name` stays `"ps"`.
- `cloudflare/package.json`: `wrangler dev` / `wrangler deploy` need no
  `--config`; package renamed `palstudio-cloudflare` (private; lockfile
  updated to match).
- `cloudflare/vitest.config.ts`: `configPath: './wrangler.jsonc'`.

### Git ignore files and docs

- `.gitignore`: the entries for the old-name leftover folders are gone; the UI entries are
  `/frontend/...`. Module-local ignores (`modules/ps-desktop/.gitignore`,
  `modules/ps-amity/.gitignore`, `frontend/.gitignore`) moved with their
  folders unchanged.
- `README.md`, `THIRD_PARTY_NOTICES.md`, `AGENTS.md`, `docs/**`: every path
  and link. All relative markdown links resolve.

---

## 6. Files that are not part of the repo

Gitignored. The first table can be deleted at any time and comes back on its
own; the second holds your data and is **never** deleted by a cleanup.

### Regenerable (safe to delete)

| Path | What it is | Comes back from |
|---|---|---|
| `target/` | all Rust build output (can pass 100 GB) | any `cargo` build/check/test |
| `ui_build/` | the frontend's static build | `bun run build:desktop` / `build:web`, `scripts/build-ui-desktop.*` |
| `frontend/node_modules/`, `cloudflare/node_modules/` | installed packages | `bun install` in that folder |
| `frontend/.svelte-kit/` | SvelteKit's generated types and output | any vite/svelte-kit command |
| `frontend/src/paraglide/` | compiled translations | the vite plugin (`bun run dev:*`, `build:*`) |
| `frontend/project.inlang/cache/` | inlang plugin cache | the same |
| `frontend/static/vs/` | copy of the Monaco editor | `vite.config.ts` on dev/build |
| `frontend/static/data/json/` | copy of `data/json` for the web build | `bun run build:web` |
| `frontend/src/lib/wasm/ps/ps_bg.wasm` | wasm engine build | `bun run build:wasm` / `build:web` |
| `frontend/test-results/` | Playwright output | Playwright runs |
| `modules/ps-desktop/gen/` | Tauri's generated permission schemas | any ps-desktop build |
| `modules/ps-amity/build/`, `modules/ps-amity/dist/*.zip` | mod build output | `modules/ps-amity/scripts/build.ps1` / `package-mod.ps1` |
| `.wrangler/` (any folder) | wrangler's local state | `wrangler dev` / tests |

All of these were deleted on 2026-12-06 (about 138 GB, 136 GB of it
`target/`), so **the next Rust build starts from scratch** and takes a while
once.

### Personal data (keep)

| Path | What it is |
|---|---|
| `modules/ps-server/backups/` | real save backups from dev runs (67 world snapshots as of 2026-12-06) |
| `ps-rs.db`, `ps-rs.db-shm`, `ps-rs.db-wal` | the dev database the unpackaged desktop app uses |
| `https-cert.pem`, `https-key.pem` | the dev server's TLS certificate and **private key**; deleting makes a new one that devices must trust again; never commit |
| `frontend/.env` | written by `frontend/scripts/ensure-desktop-env.mjs`; small, recreated by `build:desktop` |
| `cloudflare/.dev.vars` (if you create one) | local `TURN_SECRET` for `dev.ps1 -Signal -LiveTurn` |
| `.zcode/`, `.mimocode/` | other tools' state (plans, locks) |

`git clean -ndX` lists everything ignored; delete from the first table by
name rather than running `git clean -X`, which would take the second table
with it.

---

## 7. Build-speed work that came with it

Measured cold on the development machine (12 cores), before vs after the
branch's build changes:

| | Before | After |
|---|---|---|
| `cargo test --workspace --no-run` after a full build | 6 m 52 s, +71 GB | 3 m 46 s, +8.5 GB |
| Rebuild all tests after a `ps-core` edit | 101 s | 14 s |
| Relink `ps-server` tests after a `ps-server` edit | 63 s | 8 s |
| Cold `cargo build --workspace` | 8 m 10 s, 9.7 GB | 7 m 17 s, 5.5 GB |
| Workspace build → desktop app (`cargo check -p ps-desktop`) | 6 crates rechecked, 23 s | nothing to do, 0.4 s |

What did it:

- **One integration-test binary per crate** (`tests/integration/main.rs`,
  `autotests = false`) instead of one per test file: 156 binaries of
  400–700 MB each had to be linked. Tests that change process-wide state keep
  their own `[[test]]` target.
- **`[profile.dev] debug = "line-tables-only"`**: panics and backtraces keep
  file:line, without full variable debug info. `cargo build --profile
  debugger` gives full debug info for a debugger session.
- **Shared feature sets**: ps-server and ps-plugin ask for ps-core/ps-db
  `default` features explicitly, so the workspace build and `-p ps-desktop`
  (`cargo tauri dev`) reuse one compiled copy.
- **Test modules out of large source files** (inline `mod tests { … }` over
  40 lines moved to sibling files), so editing a test no longer means
  scrolling or re-reading a 2,000-line file; compile time is unchanged.
- **CI**: the frontend job runs beside the Rust job instead of after it, and
  mod-only or docs-only changes skip CI.
- Linking already uses rust-lld (the toolchain default on Linux x86_64).

Still open (tracked in [tech-debt.md](tech-debt.md)): `cargo build -p
ps-server` resolves different features than a workspace build, so switching
between `./dev.sh --desktop` and the web modes rebuilds much of the tree once;
the stable fix is a workspace-hack crate.

---

## 8. Code and docs reorganized on the same branch

Not folder moves, but part of the same cleanup:

- **Oversized Rust modules split into folders by concern**
  (`b7d45f2a`); the remaining files over ~900 lines are listed in
  [tech-debt.md](tech-debt.md).
- **Breeding, guild and UPS pages split** into helpers and components
  (`3e948ebd`); `$lib/data` imports go to the module directly, and the barrel
  file is gone (`56efbc0a`).
- **Docs as an indexed tree** (`e8cb5512`): [docs/README.md](../README.md) →
  `Arch/` (architecture, dated decisions like this one), `guides/`,
  `plugins/`; `AGENTS.md` at the root as the entry point. Old doc paths
  (`docs/plugins.md`, `docs/plugin-api.md`, `docs/rust-dev-guide.md`) are
  stubs that link to the new place.
- **Scripts catalogued** in [scripts/README.md](../../scripts/README.md): what
  each script does and who calls it (`0cc64cff`).
- **Warnings and clippy**: 0 compiler warnings across all targets; clippy's
  mechanical fixes applied (`ad9294d6`); ~80 lints remain (mostly missing
  `# Safety` docs).
- **CI type-checks the UI** (`svelte-check`, `8b9ec665`): 0 errors.

---

## 9. Decisions considered and rejected

| Option | Decision | Why |
|---|---|---|
| Keep every crate at the root | Rejected | The original problem: thirteen code folders with no grouping. |
| `crates/` for the Rust code | Used 2026-12-05, then renamed | The standard Rust name, but Rust-only; once `ps-amity` (C++) joined, the folder needed a language-neutral name. |
| `src/` for the code folder | Rejected | Every crate already has its own `src/`, giving `src/ps-core/src/lib.rs`; a root `src/` also suggests a single root program to Rust tooling and readers. |
| `packages/`, `components/` | Not chosen | `packages/` was the alternative; `components/` clashes with UI components (`frontend/src/lib/components/`). `modules/` matches how the project talks about its `ps-*` parts. |
| `ps-amity` at the root | Used until 2026-12-06 | Fine while it was the odd one out, but every `ps-*` module now lives together. |
| `mods/ps-amity/` | Rejected | Amity is the only mod and grows in place; a folder for one item adds depth, and "mods" collides with PalStudio's mod-manager feature. |
| `frontend/` → `ui/`, `web/`, `app/` | Rejected | `ui/` is the folder name inside release bundles; `web/` collides with `ps-web` and `build:web` (the browser build specifically); `app/` is ambiguous between desktop app, server and UI. |
| `signal-broker/` inside `frontend/` | Rejected | It is a separate deployable service with its own dependencies and runtime, and the Rust server talks to it as much as the UI does. |
| `signal-broker/` name kept | Rejected | It also serves `/install`, TURN credentials and the whole website; `cloudflare/` names where it runs, not one of its four jobs. |
| Renaming the deployed Worker | Rejected | Would create a new Cloudflare service; the folder name is enough. |

---

## 10. Working with upstream (old layout)

`origin/v1.5.x` still has every module at the root (`ps-core/`, `ps-ui/`,
`signal-broker/`, `wrangler.jsonc`, …). Bring its work in by **cherry-picking**
new commits onto `v1.5.x-opt`, not by merging (see `AGENTS.md`, branch
model).

- Git's rename detection carries edits to moved files across: an upstream
  change to `ps-core/src/foo.rs` lands on `modules/ps-core/src/foo.rs`.
- **New files** upstream adds under an old folder need directory-rename
  detection to land in the new one. It is enabled in this clone:
  `git config merge.directoryRenames true`. Set it in any fresh clone that
  will take upstream cherry-picks.
- Expect conflicts in files that hold paths: `Cargo.toml` (keep
  `modules/*` and the `exclude`), workflows, `dev.sh`/`dev.ps1`, `Dockerfile`.
  Keep this branch's paths and re-apply the upstream intent.
- A new upstream `include_str!` or `CARGO_MANIFEST_DIR` path written for the
  root layout is one `../` short here ([§4](#4-rules-the-layout-follows), rule 2); `cargo check
  --workspace --all-targets` catches it.
- Upstream links in `discord.yml` and docs that point at GitHub URLs keep
  upstream's paths on purpose.

---

## 11. Verification status

Done after the moves:

- `cargo metadata`: exactly the ten Rust crates are workspace members;
  `ps-amity` is excluded.
- `cargo check --workspace --all-targets` (all tests, benches, examples): 0
  errors, 0 warnings. CI's wasm32 checks, the `ps-web` wasm build and
  `ps-db --no-default-features` pass (verified on the `crates/` layout; the
  `modules/` rename changes only the folder name).
- Every `include_str!`/`include_bytes!` target exists; every
  `tauri.conf.json` relative path resolves; every relative markdown link
  resolves; every workflow parses and its working directories exist;
  `bash -n` passes for `dev.sh` and `scripts/*.sh`.
- `svelte-check`: 0 errors (28 older warnings), run on the `crates/` layout;
  the later renames touched only paths in `package.json` scripts and comments.
- Cloudflare Worker: 30/30 tests pass from `cloudflare/`; `wrangler deploy
  --dry-run` builds identical Worker code before and after the move, from the
  folder and from the root with `--config`.
- No ignored file was lost: save backups moved with their folder (67 sets,
  268 files).

Not yet done:

- The full test suite (`cargo test --workspace`, vitest, Playwright) on the
  final layout.
- A real deploy (`deploy-web.yml`), a release build (`release.yml`) and the
  Amity build (`amity.yml`, Windows-only); they run on GitHub after a push.
- `dev.ps1` and the amity `.ps1` scripts on Windows (PowerShell was not
  available where the move was made).
- A Docker image build.

---

## 12. Commit list

On `v1.5.x-opt`, oldest first (after the merge of the two v1.5.x lines):

| Commit | What |
|---|---|
| `86e40284` | Repair compile breaks left by the v1.5.x rebase |
| `6a51cda5` | Register the 0011_mods migration again |
| `1c2b94ea` | Clear the remaining compiler warnings |
| `1f2b3c7e` | Build each crate's integration tests as one binary |
| `2f9905c8` | Build dev and test profiles with line-table debug info |
| `ad9294d6` | Apply clippy's mechanical fixes |
| `b7d45f2a` | Split the oversized Rust modules into folders by concern |
| `3e948ebd` | Split the breeding, guild and UPS pages into helpers and components |
| `56efbc0a` | Import `$lib/data` modules directly instead of through the barrel |
| `61391c90` | Regenerate the breeding tables with a checked-in generator |
| `e3096bb8` | Explain why IoStore downloads are flushed before they are read back |
| `e8cb5512` | Reorganize the docs into an indexed tree and add AGENTS.md |
| `e0b81793` | Clear the warnings the module splits left behind |
| `35a5e569` | Move large inline test modules into their own files |
| `bf2c3870` | Ask for ps-core/ps-db default features so builds share one copy |
| `8b9ec665` | Type-check the UI in CI |
| `0cc64cff` | Catalogue scripts/ and bring the docs up to date with the branch |
| `36ab5cd9` | Move the Rust crates into `crates/` and the UI into `frontend/` |
| `bdf140c2` | Note how upstream cherry-picks cross the new layout |
| `60c64409` | Retire the old-name leftover folders; document `ui_build` and `ps-amity`'s place |
| `e965316d` | CI: run the frontend checks in their own job |
| `52ce5964` | Rename `signal-broker/` to `cloudflare/` and move `wrangler.jsonc` into it |
| (this change) | Rename `crates/` to `modules/`, move `ps-amity` into it, add this document |

An earlier same-day move of `ps-amity` into `crates/` was undone before it
was pushed, and is not in the history.

## Follow-up: root folder tidy (2026-12-06)

| Before | After | Notes |
|---|---|---|
| `Dockerfile`, `.dockerignore` | `docker/Dockerfile`, `docker/Dockerfile.dockerignore` | Build context stays the repo root; BuildKit reads the ignore file beside the Dockerfile. `docker-publish.yml` passes `file: docker/Dockerfile`. |
| `docker-compose.yml`, `docker-compose.build.yml` | `docker/compose.yml`, `docker/compose.build.yml` | The build override pins `name: palstudio`, so in-repo builds keep their project name and database volume. Downloaded copies save as `compose.yml`, which `docker compose up` finds on its own. |
| `install.sh`, `install.ps1` | `install/desktop.sh`, `install/desktop.ps1` | Still served as palstudio.app/install.sh/.ps1: `deploy-web.yml` copies them under those names. |
| `scripts/install-server.sh`, `.ps1` | `install/server.sh`, `install/server.ps1` | The old paths are forwarding stubs, so one-line commands in old READMEs and release notes keep working. |
| `contract/` | `tests/fixtures/contract/` | All test data under `tests/`. |
| `ps-rs.db*`, `https-*.pem`, `downloads/` (local, ignored) | `.dev/` (local, ignored) | `dev.sh` / `dev.ps1` pass `--db .dev/ps-rs.db`; the server writes its cert and downloads beside the DB. |
| `THIRD_PARTY_NOTICES.md` | `docs/THIRD_PARTY_NOTICES.md` | Linked from the README's License section. The ps-amity mod zip ships its own `modules/ps-amity/THIRD_PARTY_NOTICES.md`, which stays put. |
| `docs/plugins.md`, `docs/plugin-api.md`, `docs/rust-dev-guide.md` | removed | "Moved" stubs with no remaining links. |

Links and installer defaults now name the repo by its current name,
`oMaN-Rod/palstudio` (GitHub still redirects the old one). The GHCR image keeps
its name, `ghcr.io/oman-rod/palworld-save-pal`, since image names do not
redirect.
