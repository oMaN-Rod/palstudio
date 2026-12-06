# scripts/

Build, install and data tooling. Day-to-day development goes through
`dev.sh` / `dev.ps1` at the repo root, which call into some of these; run the
rest from the repo root unless a row says otherwise.

Several paths here are public contracts: `install-server.sh/.ps1` are fetched
by URL (old README copies, release notes) and are now stubs forwarding to
`install/server.sh/.ps1`, and the workflows call the AppImage scripts by path. Moving a script means updating every caller
listed below.

The UI's own build helpers (`.env` writers, sitemap, desktop-build pruning,
build-output checks, icon subsets) live in `frontend/scripts/` and run from
`frontend/package.json`'s scripts.

## Build

| Script | What it does | Called by |
|---|---|---|
| `build-desktop.sh` / `.ps1` | Portable desktop build (launcher CLI, desktop app, `ui_build/`, `data/`) into `dist/`. `--skip-ui` / `-SkipUi` reuses a current `ui_build/`. | `dev.sh --build-desktop`, `dev.ps1 -BuildDesktop` |
| `build-ui-desktop.sh` / `.ps1` | `bun install` + `bun run build:desktop` in `frontend/`. The env and build steps live in that package script, so local, CI and Tauri's `beforeBuildCommand` agree. | `build-desktop.sh` (the `.ps1` builds the UI itself); by hand |
| `build-appimage.sh` | The release workflow's AppImage steps, runnable locally (Linux only). | `dev.sh --build-appimage` |
| `appimage-strip-graphics.sh` | Removes the Ubuntu graphics libs Tauri's AppImage bundler copies in, which break Mesa/EGL on other distros. | `release.yml`, `desktop-rust.yml`, `build-appimage.sh` |
| `build-docker.sh` / `.ps1` | Builds and starts the Docker image locally (`docker/compose.yml` + `docker/compose.build.yml`). | by hand (`dev.sh --docker` does the same steps inline) |
| `build-ooz-wasm.sh` | Rebuilds the vendored Oodle codec for the browser (`frontend/vendor/ooz`) with emscripten in Docker. Rarely needed. | by hand |
| `ooz-wasm-shim.h` | libc++ compatibility header force-included by `build-ooz-wasm.sh`. | `build-ooz-wasm.sh` |
| `bump.ps1` | Sets the single project version in the root `Cargo.toml` (`[workspace.package]`). | by hand, before a release |

## Install and release

| Script | What it does | Called by |
|---|---|---|
| `install-server.sh` / `.ps1` | Forwarding stubs for the old one-line URLs: fetch and run `install/server.sh` / `.ps1` (the fail-closed server installers). Safe to delete once old links have aged out. | users, via old URLs |
| `test-install-flow.sh` | End-to-end test of the install one-liners against the local mock below, including tampered checksums and updates. | by hand, after installer changes |
| `install-mock-server.py` | Local stand-in for palstudio.app/install and the GitHub releases API. | `test-install-flow.sh` |
| `turn/provision.sh` + `turnserver.conf.tmpl` | Provisions the coturn relay used by remote access (AlmaLinux/EL9). Run on the relay host, from the folder holding both files. | by hand, on the TURN server |

## Game data generators

`data/json/` is generated: change it by rerunning a generator, never by hand.
The extraction inputs come from FModel exports of the game
(`<Exports>/Pal/Content`), which live outside the repo.

| Script | Input | Output |
|---|---|---|
| `gen-json-manifest.mjs` | `data/json/` | `frontend/static/data/json/` + manifest for the web build. Run automatically by `dev.sh` / `dev.ps1`. |
| `gen-breeding-data.mjs` | the current `data/json/breeding.json`; optional `PALCALC_DIR` (a PalCalc checkout) for a parity check | `data/json/breeding.json`, `breeding_distance.json` |
| `gen-relic-data.mjs` | `DT_PlayerStatusRankMasterDataTable.json` export | `data/json/relic_data.json` |
| `gen-relic-l10n.mjs` | `<Exports>/Pal/Content` | `data/json/l10n/<lang>/relics.json` |
| `gen-relic-icons.mjs` | `<Exports>/Pal/Content` | `frontend/src/lib/assets/img/relic_*.webp` |
| `gen-map-tiles.mjs` | `<Exports>/Pal/Content` | MapLibre tile pyramid in `frontend/static/maps/` |

Run them with `bun scripts/<name>.mjs <args>`. The four that read an export
print their usage when run without arguments; the other two need none.
