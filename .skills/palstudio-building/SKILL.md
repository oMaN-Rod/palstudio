---
name: palstudio-building
description: Build PalStudio artifacts — the SPA (ui_build/), the wasm webapp, the Tauri desktop app, portable desktop bundles, the Linux AppImage — plus Cargo profiles, frontend build scripts, and what each CI workflow does and when it runs.
---

# Building PalStudio

All outputs are generated. Never edit `ui_build/`, `dist/`,
`frontend/src/lib/wasm/ps/` or `frontend/static/data/json/` by hand.

## Artifact map

| Artifact | Command (repo root) | Output |
|---|---|---|
| Server-served SPA | `./dev.sh --build` or `(cd frontend && bun run build)` | `ui_build/` (svelte.config.js `pages: '../ui_build'`, fallback `404.html`) |
| Desktop-flavoured SPA | `(cd frontend && bun run build:desktop)` (`scripts/build-ui-desktop.sh` wraps it) | `ui_build/`, pruned for desktop |
| Webapp (landing + wasm engine) | `./dev.sh --build-web` or `bun run build:web` | `ui_build/` with `VITE_TRANSPORT=worker` |
| wasm engine only | `(cd frontend && bun run build:wasm)` | `frontend/src/lib/wasm/ps/` (wasm-pack of `modules/ps-web`) |
| Portable desktop | `./dev.sh --build-desktop` → `scripts/build-desktop.sh [--skip-ui]` | `dist/` (launcher CLI, desktop app, `ui_build/`, `data/`) |
| Linux AppImage | `./dev.sh --build-appimage` → `scripts/build-appimage.sh` | `dist/`, stripped by `appimage-strip-graphics.sh` like CI |
| Tauri bundles | `(cd modules/ps-desktop && cargo tauri build)` | Tauri bundle dir under `target/` |
| Server binary | `cargo build --release -p ps-server` | `target/release/ps-server` |
| Docker image | see `palstudio-docker` | |

The wasm builds need the wasm32 target and wasm-pack (`./dev.sh
--install-wasm`).

## Tauri specifics (`modules/ps-desktop/tauri.conf.json`)

- `beforeBuildCommand`: `bun run build:desktop` in `frontend/`, so local, CI
  and Tauri builds of the UI agree.
- `devUrl` `http://localhost:5173` (Vite) in dev; `frontendDist`
  `http://127.0.0.1:5174`: the app loads the UI from the embedded ps-server it
  spawns on that port.
- Binary name `palstudio`, identifier `com.palstudio.desktop`.

## Cargo profiles (root `Cargo.toml`)

- `dev`: `opt-level = 1`, dependencies at `opt-level = 3`,
  `debug = "line-tables-only"` (file:line in panics, small `target/`).
- `debugger`: inherits dev with `debug = "full"`. Use
  `cargo build --profile debugger -p ps-server` for gdb/lldb locals.
- `release`: thin LTO, `codegen-units = 1`.

The version is single-sourced in `[workspace.package]`; bump it with
`scripts/bump.sh <version>` (or `bump.ps1`), never per crate. Build numbers are
not bumped: `modules/ps-app/build.rs` stamps the commit count + hash, and the
local build scripts write `dist/PalStudio-<version>-b<build>-…` so builds of one
version don't overwrite each other.

## Frontend build scripts (`frontend/package.json`)

`build` (sitemap + vite build), `build:desktop`, `build:web`, `build:wasm`,
`verify:build` (`frontend/scripts/check-build-output.mjs`), `generate:sitemap`. The
helpers behind them live in `frontend/scripts/` (env writers
`ensure-desktop-env.mjs` / `ensure-web-env.mjs`, `prune-desktop-build.mjs`,
`generate-sitemap.mjs`). The repo-level `scripts/` folder holds cross-cutting
tooling (catalogue: `scripts/README.md`).

## CI workflows (`.github/workflows/`)

| Workflow | Trigger | Does |
|---|---|---|
| `ci.yml` | push/PR, except docs-only (`README.md`, `LICENSE`, `docs/**`) or mod-source-only changes | `test` job: ps-app dependency guard, wasm32 checks, unit/integration/doc tests. `frontend` job: selected vitest files, broker tests, desktop web build, `bun run check`. No fmt/clippy step, so run them locally |
| `release.yml` | manual (`version` input) | All installers, standalone zips, server bundles, signed checksums → draft release |
| `desktop-rust.yml` | manual | Tauri bundles for all three OSes |
| `docker-publish.yml` | release published; push to `main` touching Docker files; manual | Multi-arch GHCR image |
| `deploy-web.yml` | release (not prerelease); manual | palstudio.app site + `/install.sh`/`.ps1` |
| `amity.yml` | `modules/ps-amity/**` changes; manual | Builds the UE4SS mod |
| `nexus-upload.yml`, `discord.yml` | release published | Nexus upload, Discord announcement |

Workflows reference files by path (`docker/Dockerfile`,
`install/desktop.sh`, `scripts/appimage-strip-graphics.sh`, `frontend/static/ps.png`).
When you move a file, `git grep` the workflows for it.

## Before you call a build done

- Rust: `cargo fmt` on the files you changed (the tree isn't fmt-clean yet,
  so format only your files), `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace`.
- UI: `(cd frontend && bun run check)` must stay at 0 errors.
- If you couldn't run a platform build (macOS, Windows, Docker, pwsh), say so
  explicitly instead of implying it works.
