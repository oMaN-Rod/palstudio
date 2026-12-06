---
name: palstudio-orientation
description: Start here. What PalStudio is, the repo layout, where every kind of thing lives, the safety rules that apply to every change, and which other skill to read next.
---

# PalStudio orientation

PalStudio is a Palworld save-file editor and manager (a fork of
`palworld-save-pal`): a Rust Cargo workspace backend plus a SvelteKit UI. It
ships as a Tauri desktop app (Windows/Linux/macOS), a browser webapp (the Rust
engine compiled to wasm, running in a Web Worker), a self-hosted server, and a
Docker image. License: GPLv3. Not affiliated with Pocketpair; game data keeps
its own license (`docs/THIRD_PARTY_NOTICES.md`).

## Safety rules (every change)

1. **It rewrites real game saves.** Any code path that writes a save backs up
   first (`backup_save_directory`). Tests touch only fixtures in
   `tests/fixtures/`, never a real save.
2. **Never commit secrets or local artifacts:** `https-*.pem`, `.env`, `*.db`,
   `*.db-wal`, `*.db-shm`, anything in `.dev/`. Release signing keys exist only
   in CI secrets.
3. **`data/json/` is generated.** Never hand-edit it; rerun a generator (see
   `palstudio-game-data`). Exception: the UI strings in `data/json/ui/*.json`
   are maintained by hand.
4. **`modules/ps-server/backups/` holds real save backups** (git-ignored).
   Never delete it.
5. **File-size budget:** every source/script file stays under ~700–900 lines.
   Split before you grow a big file; the offenders are tracked in
   `docs/Arch/tech-debt.md`.
6. **Architecture changes get written down:** a dated file in `docs/Arch/`
   plus an index line in `docs/Arch/README.md`, in the same change.
7. **Compat names stay.** Legacy `psp` names (e.g. the one-time `psp.db`
   importer) and the GHCR image `ghcr.io/oman-rod/palworld-save-pal` are
   load-bearing; don't rename them.

## Repo layout

```
PalStudio/
├── AGENTS.md            Entry point + rules (read first)
├── Cargo.toml/.lock     Workspace root (members: modules/*, excludes ps-amity)
├── dev.sh, dev.ps1      Dev launchers (see palstudio-dev-scripts)
├── modules/             Rust crates + the ps-amity C++ mod
│   ├── ps-core/         Domain: save sessions, DTOs, game data, breeding, mods (pure)
│   ├── ps-app/          Transport-agnostic app layer: dispatcher + handlers + bundled plugins
│   ├── ps-db/           SQLite ps-rs.db, DbDriver trait, migrations/
│   ├── ps-server/       Axum host: /ws, /api/convert, SPA, services, signal, network
│   ├── ps-network/      Pure network policy (listen modes, allowlists, PIN, TLS)
│   ├── ps-desktop/      Tauri v2 shell (binary `palstudio`)
│   ├── palstudio/       Launcher CLI (serve, service install, first-run provisioning)
│   ├── ps-web/          wasm-bindgen engine for the browser worker
│   ├── ps-plugin/       Lua plugin host (sandbox, capabilities)
│   ├── ps-lua-sys/      Vendored Lua 5.4 FFI
│   └── ps-amity/        UE4SS C++ live-game bridge mod (own CMake build)
├── frontend/            SvelteKit SPA (bun) → builds into ../ui_build/
├── ui_build/            Generated SPA output (git-ignored; never edit)
├── cloudflare/          palstudio.app Worker: signaling broker, TURN, /install router, site
├── data/json/           Generated game data (+ hand-kept ui/*.json strings)
├── tests/fixtures/      Save fixtures + contract/ (wire-contract golden files)
├── scripts/             Build, install-test and data-generator scripts (scripts/README.md)
├── docker/              Dockerfile, Dockerfile.dockerignore, compose.yml, compose.build.yml
├── install/             desktop.sh/.ps1 + server.sh/.ps1 installers
├── docs/                index, guides/, plugins/, Arch/ (architecture KB), install.md
├── .github/workflows/   CI, release, docker, web deploy, amity, nexus, discord
├── .skills/             These agent skills
└── .dev/                Local dev DB, certs, downloads (git-ignored, made by dev.sh)
```

Old paths (upstream `main`, older commits, older docs) map to new ones in
`docs/Arch/restructure-2026-12-06.md`: crates were at the root (`ps-core/`…),
the UI was `ps-ui/`/`psp-ui/`, Docker files and `install.sh` sat at the root,
and fixtures were in `contract/`.

## How a request flows

```
UI (SvelteKit) ── WebSocket /ws/{client_id} ──▶ ps-server router
                                                 │ network_gate (ACL / PIN / write check)
                                                 ▼
                                   ps-app dispatcher (MessageType)
                                                 ▼
                    ps-app handlers ──▶ ps-core (SaveSession, GameData, domain)
                           │                         │
                    ps-db (ps-rs.db)          uesave-rs (GVAS parse)
```

Frames are JSON `{type, data}`. The same frames also run in-browser against
the wasm engine (worker transport) and over WebRTC (Signal transport).

## Where things live at runtime

| What | Where |
|---|---|
| Settings, presets, UPS, servers, blueprints, plugins, mods | `ps-rs.db` (SQLite, WAL). Dev: `.dev/ps-rs.db`; Docker: the `palstudio-db` volume; desktop: per-user app dir |
| TLS cert/key, mod downloads | beside the DB (`https-cert.pem`, `https-key.pem`, `downloads/`) |
| Save backups | `<app_root>/backups/steam/<world>_<timestamp>/` (`PS_APP_ROOT` or cwd) |
| Managed game servers | `<app_root>/servers/<name>/{saves,mods,logicmods,nativemods}` |

## Docs worth knowing

- `AGENTS.md`: rules, layout, branch model.
- `docs/Arch/overview.md`: system map. `save-files.md`, `networking.md`,
  `tech-debt.md`, `restructure-2026-12-06.md`.
- `docs/guides/rust-dev-guide.md`: canonical Rust workflow.
- `docs/install.md`: installers, network policy, Docker, release checklist.
- `docs/plugins/`: plugin authoring guide + API reference.
- `scripts/README.md`: every script and its callers.

## Outside the repo (sibling folders, maintainer machine only)

`../palworld_data_parser/` (C# generator for `data/json`, meshes, tiles),
`../.SaveData/` (real save archives; read-only test material),
`../PalStudio_Install/` (self-hosted /install stand-in). Don't assume they
exist on another machine.

## Which skill next

- Running it: `palstudio-dev-scripts`. Building/shipping: `palstudio-building`,
  `palstudio-release-install`, `palstudio-docker`.
- Backend: `palstudio-rust-backend`, `palstudio-save-files`,
  `palstudio-networking`. UI: `palstudio-frontend`, `palstudio-map`.
- Features: `palstudio-breeding`, `palstudio-plugins`, `palstudio-mods-amity`,
  `palstudio-remote-signal`. Data: `palstudio-game-data`.
- Tests: `palstudio-testing`. Committing: `palstudio-git-workflow`.
