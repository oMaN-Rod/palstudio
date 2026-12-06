---
name: palstudio-dev-scripts
description: Run PalStudio from source with the root launchers dev.sh (macOS/Linux) and dev.ps1 (Windows) — every run/build mode, flags, ports, preflight checks, the .dev/ data folder, frontend/.env handling, and how to run the pieces by hand.
---

# Dev launchers: `dev.sh` / `dev.ps1`

Two one-shot launchers at the repo root. `dev.sh` is bash for macOS/Linux;
`dev.ps1` is the Windows equivalent with the same modes as PascalCase switches
(`--webapp` ↔ `-Webapp`, `--build-desktop` ↔ `-BuildDesktop`). They run from
source and **never install tools on their own** (only `--install-wasm` does);
a missing tool fails with instructions. `./dev.sh --help` / `.\dev.ps1 -Help`
print the authoritative list. Keep both scripts in step when you change one.

## Run modes (pick one; default `--webapp`)

| `dev.sh` | What runs | Use it for |
|---|---|---|
| `--webapp` (alias `--web`) | Vite (5173) + `cargo run -p ps-server -- --dev` (5174) | Everyday UI + backend work. Local tool tier: the Network page offers the port only |
| `--webhost` | Vite + ps-server `--hosted` | The server edition: full Network page (listen modes, allowlists, PIN) |
| `--web-spa` | ps-server alone serving the built `ui_build/` on one port | Closest to the installed product; test from LAN/Tailscale Funnel. Builds `ui_build/` if missing (`--rebuild-spa` forces) |
| `--websuite` | Landing page + tool on the wasm worker (`VITE_TRANSPORT=worker`) | The palstudio.app webapp; needs wasm-pack |
| `--landing` | Landing page only (`VITE_LANDING_ONLY`), no wasm, no server | Marketing/landing work |
| `--desktop` | Tauri window + embedded server | Desktop shell work |
| `--docker` | Builds and runs the self-build image via compose | See `palstudio-docker` |
| `--serve` | Only ps-server, hosted like the real server edition | Backend-only, Docker CMD / `palstudio serve` shape |

`dev.ps1` only: `-Signal` (broker via wrangler + desktop, for remote access
work; `-BrokerPort`, `-WebPort`, `-LocalOnly`, `-LiveTurn`) and `-Amity`
(build + install the UE4SS mod, Windows only; `-GameDir`, `-AmityWorkspace`,
`-Ue4ssZip`, `-SkipUe4ss`, `-RemoveWin64Ue4ss`). `dev.ps1` runs components in
psmux panes unless `-NoMux`.

## Build modes (artifacts; see `palstudio-building`)

`--build-desktop` (→ `dist/`), `--build-appimage` (Linux, → `dist/`),
`--build-web` (landing + wasm webapp → `ui_build/`), `--build` (plain SPA →
`ui_build/`).

## Flags

| Flag | Meaning |
|---|---|
| `--check` / `--doctor` | Preflight report only for the chosen mode, then exit (`--check --desktop`) |
| `--json` | Machine-readable preflight (implies `--check`) |
| `--install-wasm` | Install the wasm32 target + wasm-pack (the one opt-in installer) |
| `--host <ip>` | Bind address / WS host |
| `--lan` | (`--webapp`) listen on every interface and advertise the LAN IP so a phone can connect |
| `--vite-port <p>` / `--server-port <p>` | Defaults 5173 / 5174 |
| `--no-server` | Vite only |
| `--skip-check` | Skip preflight |
| `--no-install` | Skip `bun install` when `node_modules` exists |
| `--rebuild-wasm` / `--rebuild-spa` | Force those rebuilds |

## What the scripts do for you

- **`.dev/` data folder.** The dev DB is `.dev/ps-rs.db` (`--db "$DEV_DB"`),
  so the server's TLS cert/key and `downloads/` land in `.dev/` too. It's
  git-ignored. Delete it to start from a clean DB (stop the servers first).
- **`frontend/.env`.** Writes `PUBLIC_WS_URL` / `PUBLIC_DESKTOP_MODE` for the
  mode and **restores the original on exit** (Ctrl-C). If a run is killed hard,
  check `frontend/.env` before committing; it's ignored, but stale values
  confuse the next run.
- **Game data for the web build.** Runs `scripts/gen-json-manifest.mjs`
  (copies `data/json/` into `frontend/static/data/json/` with a manifest).
- **Server args.** `--webapp` passes `--ui-dir frontend --data-dir data --db
  .dev/ps-rs.db --dev`; `--webhost` / `--serve` add `--hosted`.

## Running the pieces by hand

```bash
cargo run -p ps-server -- --dev --db .dev/ps-rs.db   # backend on 127.0.0.1:5174
(cd frontend && bun install && bun run dev:vite)     # UI on 5173
(cd modules/ps-desktop && cargo tauri dev)           # desktop (devUrl 5173)
(cd frontend && bun run dev:wasm)                    # wasm worker webapp
```

`frontend/package.json` scripts: `dev:web` (vite + server via concurrently),
`dev:vite`, `dev:http2` (`VITE_HTTPS=1`), `dev:wasm`, `dev:desktop`.

## Gotchas

- Run from the repo root (`./dev.sh`), not from `frontend/`.
- The Rust `target/` grows huge. If you set `CARGO_TARGET_DIR`, point it at a
  disk with room, not a small tmpfs.
- Before moving the dev DB or wiping `.dev/`, stop the running servers. A live
  SQLite WAL is three files (`ps-rs.db`, `-wal`, `-shm`) and must move together.
- Don't use `pkill -f` patterns that also match your own shell's command line.
- `dev.ps1` can't be checked on Linux without `pwsh`; say so if you changed it
  and couldn't run it.
- The PS Amity mod builds only on Windows (`dev.ps1 -Amity`).
