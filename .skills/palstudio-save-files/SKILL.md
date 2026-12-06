---
name: palstudio-save-files
description: Read, edit and write Palworld saves safely in PalStudio — the PlM/Oodle container and GVAS parse via uesave-rs, SaveSession and its caches (the invalidate_performance_caches trap), lazy players, the write path and mandatory backups, Game Pass saves, the browser/wasm save flow, sav↔json conversion, and save-related performance facts.
---

# Save files

Full detail: `docs/Arch/save-files.md`. This skill is the working summary plus
the rules.

## Rules first

1. **Back up before any write.** The write path calls `backup_save_directory`
   (`modules/ps-app/src/handlers/save_file.rs`). It copies the world into
   `<app_root>/backups/steam/<world>_<timestamp>/` (`app_root` = `PS_APP_ROOT`
   or cwd). `GlobalPalStorage.sav` sits outside the world folder and gets a
   sibling `.backup`. A new write path must go through the same backup.
2. **Invalidate caches after structural edits.** Any edit that inserts or
   removes entries in the character, item-container, character-container or
   group maps **must** call `SaveSession::invalidate_performance_caches()`
   (`modules/ps-core/src/session.rs`). Nothing enforces it, and a stale index
   silently resolves the *wrong pal*. Check for it in every review.
3. **Tests only use fixtures** (`tests/fixtures/`: `saves/`,
   `reference_saves/`, `world_option/`, `pst/`, `contract/`). Real saves
   (`../.SaveData/`, backups) are never test inputs or write targets.
4. Never delete `modules/ps-server/backups/`.

## Byte format (`modules/ps-core/src/savio.rs`)

`.sav` = 12-byte `PlM` header (uncompressed len, compressed len, magic `PlM1`,
save-type byte, offset), then the compressed GVAS.

- `read_sav_bytes`: header → Oodle decompress → GVAS.
- `write_sav_bytes`: serialize GVAS → recompress → rewrap.
- The save-type byte: `0x31` = single zlib, `0x32` = double zlib (the browser
  worker handles both itself).
- GVAS parse **must** install the Palworld type registry:
  `SaveReader::new().game::<Palworld>().types(palworld_types())`. Without it,
  RawData (guild tail, containers) comes back as opaque bytes.
- Parser: uesave-rs git dependency (branch `palworld-v1`, pinned in
  `Cargo.lock`).

| Target | Oodle codec |
|---|---|
| Native (desktop, server, Docker) | uesave's `oodle` feature (linked C++ ooz) |
| Browser worker | `ps-core/src/oodle.rs` bridge → vendored `ooz.wasm` (`frontend/src/lib/worker/ooz.ts`; rebuild with `scripts/build-ooz-wasm.sh`, rarely needed) |

## Session model (`SaveSession`)

1. `select_save` loads `Level.sav` (+ `LevelMeta.sav`, `WorldOption.sav`,
   `LocalData.sav` for map unlocks) and discovers `Players/*.sav` /
   `*_dps.sav` up front.
2. On load it builds `WorldCaches`: HashMap indexes for character → position,
   item containers, character containers, groups and guild extras, plus
   player/guild summaries.
3. Players and guild details load **lazily** (`ensure_player_loaded`,
   `player_sav_cache`).
4. Edits mutate the typed uesave structs in place (`ps-core/src/domain/`:
   `pal/`, `player/`, `guild/`, `containers/`, `world_option/`,
   `blueprint/`, `uid_swap.rs`, `relic.rs`, `gps.rs` …).
5. Save: `handle_save_modded_save` → backup → `write_sav_bytes` per file
   (`Level.sav`, `Players/`, GPS).

Where to put code: domain edits go in `ps-core/src/domain/` (pure, testable,
wasm-safe); request handling goes in `ps-app/src/handlers/` (`pals.rs`,
`players.rs`, `guilds.rs`, `save_file/`, `gps.rs`, `world_option.rs`,
`gamepass.rs`, `web_save.rs`).

## Other save sources

- **Game Pass / Xbox:** `ps-core/src/gamepass/` (scan the container store,
  convert); messages `ScanGamepassSaves`, `SelectGamepassSave`.
- **Zip uploads:** `LoadZipFile`. **Source save** for transfers:
  `LoadSourceSave` / `UnloadSourceSave` (`ps-core/src/transfer.rs`).
- **Managed servers:** `LoadServerSave` (Docker server mounts under
  `<app_root>/servers/<name>/saves`).
- **Steam ID ↔ player UID:** `ps-core/src/steam_id.rs` (`ConvertSteamId`).

## Browser (wasm) flow

The worker decompresses each `.sav` locally and sends GVAS bytes **one file
per frame** to `handlers/web_save.rs` (`handle_load_save_gvas_bytes`). A
whole save in one base64 JSON frame exceeds the browser's maximum string
length. Settings and UPS persist through OPFS SQLite
(`modules/ps-web/src/opfs_driver.rs`). Downloads re-pack in the worker.

## sav ↔ json

There are no `.sav.json` files on disk; conversion happens in memory
(`ps-core/src/convert.rs`). It's exposed as `POST /api/convert/sav-to-json`
and `/json-to-sav` (native, `spawn_blocking`) or as raw worker frames (web).
Round-trips are guaranteed only within this tooling generation; JSON from the
legacy Python tool can't be converted back.

## Performance facts

- Parse runs single-threaded on `spawn_blocking`; nothing uses rayon. Parallel
  player parsing is the biggest untapped win (`docs/Arch/tech-debt.md`).
- Caches: `WorldCaches`, `player_sav_cache`, `OnceLock` PalLookup in
  GameData, and the plugin host's DTO cache.
- `--dev` server logs show end-to-end timing (`select_save` etc.).
- The UI keeps big WS payloads in `$state.raw`, which avoids deep proxies.
- Frames can be up to 64 MiB (`MAX_WS_MESSAGE_BYTES`). A save import must
  fit.
