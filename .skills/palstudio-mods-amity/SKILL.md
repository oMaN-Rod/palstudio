---
name: palstudio-mods-amity
description: Work on PalStudio's game-side features — the mod manager (pure routing in ps-core::mods, impure deploy/scan/verify in ps-server services, profiles, frameworks UE4SS/PalSchema, Nexus integration), managed Palworld servers (Docker and native), and PS Amity, the UE4SS C++ mod that bridges live game state over a local authenticated WebSocket.
---

# Mods, game servers and the PS Amity live bridge

All of this is **native only** (ps-server's `ServerExtRouter`). None of it
exists in the browser webapp, so guard the UI with `isWebBuild`.

## Mod manager

**Pure half: `modules/ps-core/src/mods/`** (wasm-safe, no filesystem,
network or env):

- `analyzer.rs` + `manifest/`: `build_manifest`, which works out what an
  archive contains and where each file goes.
- `layout.rs` (`resolve_layout`, target layouts), `paths.rs`, `naming.rs`,
  `ids.rs`, `version.rs`, `modinfo.rs`.
- Codecs: `mods_txt.rs` (`mods.txt`), `palmodsettings.rs`
  (`PalModSettings.ini`).
- `plan.rs`: `build_plan`, the deployment diff. `conflicts.rs`,
  `frameworks.rs`, `pak_index/`.
- Routing is pinned by JSON fixtures in `modules/ps-core/tests/fixtures/mods/`
  (that folder's README explains adding one). **Change routing ⇒ add or update
  a fixture.**

**Impure half: `modules/ps-server/src/services/mods/`:** `extract`,
`install`, `deploy/` (with its own `BackupSet` in `deploy/backup.rs`),
`scan`, `detect`, `adopt`, `verify`/`verifier`, `library`, `uploads`,
`share`, `iostore`, `frameworks/` (UE4SS, PalSchema), `launch`, `running`,
`settings`. Handlers: `mods_handlers/`, `mods_profile_handlers/`,
`mods_framework_handlers/`, `mods_conflict_handlers.rs`,
`mods_verification_handlers.rs`, `mods_upload_handlers.rs`,
`mods_share_handlers.rs`, `mods_iostore_handlers.rs`,
`mod_target_service.rs`.

- DB tables: `mod_library`, `mod_profiles`, `mod_deployments`, `mod_targets`
  (migration `0011_mods.sql`).
- Refusals go to the UI as `error: { code, message }` next to the request's
  identifying fields (`mods_handlers::emit_refusal`).
- Deploying mods changes a game install, so back up and diff (`build_plan`)
  before touching files, the same as save edits.
- UI: `routes/mods/`, `states/modsState.svelte.ts`,
  `ws/handlers/modsHandler.ts` and siblings. Playwright suite: `bun run test:e2e:mods`.

**Nexus Mods:** API clients in `ps-core/src/nexus/` (`graphql.rs`, `rest.rs`,
`rate_limit.rs`, `links.rs`, `files.rs`); handlers in
`ps-server/src/nexus_handlers.rs` and `services/nexus`; UI state
`nexusState.svelte.ts`. Respect the rate limiter, and never log or commit API
keys.

## Managed game servers

`ps-server/src/servers_handlers/` + `services/docker.rs`
(Docker-hosted Palworld servers), `services/native_process.rs` +
`native_config/` (native servers), `services/palworld_api.rs` (the server's
REST API), `services/steam_news.rs`. Server folders:
`<app_root>/servers/<name>/{saves,mods,logicmods,nativemods}`. DB:
`0004_servers.sql`. UI: `routes/servers/`, `serverState.svelte.ts`.
`LoadServerSave` opens a managed server's world in the editor.

## PS Amity (live game bridge)

A UE4SS C++ mod (`modules/ps-amity/`, its own CMake build, **not** in the
Cargo workspace, **Windows only**). Inside the running game it hosts a local
WebSocket that PalStudio connects to for live state (players, pals, guilds,
bases, inventory) and live edits.

- Build/install: `.\dev.ps1 -Amity` (with `-Check` to list what's missing).
  Underneath, in `modules/ps-amity/scripts/`: `setup-workspace.ps1` (clones the pinned UE4SS fork into
  a CMake workspace and junctions the mod in as `PSAmity`), `build.ps1`,
  `install-local.ps1 -GameDir …`, `package-mod.ps1` (the zip, versioned from
  `mod/amity_mod.hpp`). CI: `amity.yml`. The release ships
  `PSAmity-UE4SS-<version>.zip`.
- **One UE4SS instance only** (Workshop *or* Win64), never both
  (`INSTALL.md` §2).
- **Discovery:** the mod writes
  `%LOCALAPPDATA%\Pal\Saved\PSAmity\endpoints\<pid>.json` (protocol version,
  port, token, name, bind, pid, launch time). PalStudio ignores files whose
  pid isn't running. Override the folder with `PS_BRIDGE_ENDPOINT_DIR`;
  reconcile interval `PS_BRIDGE_RECONCILE_INTERVAL_MS`.
- **Security:** the login is a nonce + HMAC handshake (the token never
  crosses the wire), but traffic after login is plain WebSocket with no TLS.
  `bind = 0.0.0.0` is only for trusted LANs/VPNs.
- PalStudio side: `ps-server/src/bridge/` (`client.rs`, `protocol.rs`,
  `registry.rs`, `endpoint.rs`, `binding.rs`, `service.rs`) +
  `bridge_handlers.rs`, `bridge_instances_handlers.rs`; normalisation in
  `ps-app/src/live/`; DB `0010_amity_instances.sql`. UI: `routes/live/`,
  `ws/handlers/liveHandler.ts`, `$lib/data/liveActors.svelte.ts` (also drawn
  on the map). Messages: `Game*` (`GameStatus`, `GamePals`, `GamePlayers`,
  `GameGuilds`, `GameInventory`, …).
- Debug by hand: `bun modules/ps-amity/tools/probe.ts` (a subcommand for every
  op, plus `reflect`/`find`/`holder`; `--pid=` picks an instance). Startup
  writes `[PSAmity] resolve …` lines to UE4SS.log, ending in an `ok`/`MISSING`
  count after it checks every game symbol it needs. A game patch that breaks
  symbols shows up there first.
- C++ tests: `modules/ps-amity/core/tests/` (`AmityCoreTests`).
- The mod's own `modules/ps-amity/THIRD_PARTY_NOTICES.md` ships inside the
  zip (`package-mod.ps1` copies it, and a `ps-core` manifest test expects
  `PSAmity/THIRD_PARTY_NOTICES.md`). Don't move it.
- Don't relocate `modules/ps-amity/` without being asked; CMake junctions,
  scripts and workflows depend on the path.
