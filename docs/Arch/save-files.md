# Save-file pipeline

How a Palworld `.sav` goes from disk bytes to editable state and back.
Applies to both active branches.

## Byte format: PlM container → GVAS

Palworld saves are GVAS (Unreal) data wrapped in a `PlM` compression
container. `modules/ps-core/src/savio.rs` owns the bookends:

- **Read** (`read_sav_bytes`): 12-byte header — uncompressed_len,
  compressed_len, magic (`PlM1`), save-type byte (`0x31` = single zlib frame;
  the UI worker also handles `0x32` = double zlib), data offset — then Oodle
  decompression via uesave's linked ooz-rs, then GVAS parse.
- **Write** (`write_sav_bytes`): serialize GVAS, re-compress, re-wrap.

The parser is [uesave-rs](https://github.com/oMaN-Rod/uesave-rs) as a git
dependency (branch `palworld-v1`, exact commit pinned via `Cargo.lock`;
`cargo update --package uesave` to bump). GVAS parse **must** run with the
Palworld type registry installed:
`SaveReader::new().game::<Palworld>().types(palworld_types())` — skipping the
registry makes RawData codecs (guild tail, containers) come back as opaque
bytes.

## Session model (modules/ps-core/src/session.rs)

`SaveSession` is the parsed world:

1. Load input is `Level.sav` (+ optional `LevelMeta.sav`, `WorldOption.sav`,
   `LocalData.sav` for map unlock) and every `Players/*.sav` / `*_dps.sav`
   discovered up front (`PlayerFileData::{Paths,Bytes}`).
2. On load it builds `WorldCaches` — HashMap indexes for character → map
   position, item containers, character containers, groups, guild extras —
   plus player/guild summaries.
3. Players and guild details are **lazy** (`ensure_player_loaded`,
   `player_sav_cache`).
4. Edits mutate the typed uesave structs in place; write-back goes through
   `handle_save_modded_save` → backup → `savio::write_sav_bytes` per file.

**The one unenforced invariant:** any edit that inserts/removes entries in the
character/item/character-container/group maps MUST call
`SaveSession::invalidate_performance_caches()`. It isn't checked, and a stale
index silently resolves the wrong pal. When adding such an edit, call it; when
reviewing, look for it.

## Compression / Oodle per target

| Target | Codec |
|---|---|
| Native (desktop/Docker/source) | uesave's `oodle` feature → linked C++ ooz |
| Browser (ps-web worker) | `modules/ps-core/src/oodle.rs` thread-local bridge → vendored `ooz.wasm` (`frontend/src/lib/worker/ooz.ts`, built by `scripts/build-ooz-wasm.sh` via emsdk docker) |
| Worker frames | `ps.worker.ts` handles PlM / zlib-single (`0x31`) / zlib-double (`0x32`) itself |

## Web (wasm) flow

The worker decompresses `.sav` → GVAS locally; files are sent to
`modules/ps-app/src/handlers/web_save.rs` one at a time (`handle_load_save_gvas_bytes`)
because "a whole save base64'd into a single JSON frame runs past the longest
string a browser can hold". Settings/UPS persist through the OPFS sqlite
bridge (`modules/ps-web/src/opfs_driver.rs`).

## sav↔json conversion

There are **no `.sav.json` intermediates on disk** — conversion is in-memory
(`modules/ps-core/src/convert.rs`, uesave's JSON shape) exposed via
`POST /api/convert/sav-to-json|json-to-sav` (REST, `spawn_blocking`) or raw
worker frames. Round-trips are only guaranteed within this tooling generation;
legacy Python-tooling JSON cannot be converted back (README breaking change).

## Performance facts (see tech-debt.md for the roadmap)

- Parse runs on `tokio::task::spawn_blocking` — **single-threaded**; no
  rayon/`par_iter` anywhere in the pipeline.
- Caching: `WorldCaches` HashMaps, `player_sav_cache`, `OnceLock` PalLookup in
  GameData, DTO cache in the plugin host.
- Server `--dev` logs end-to-end request timing (e.g. `select_save`) — no
  separate perf harness needed.
- UI keeps WS payloads in `$state.raw` (no deep reactivity proxies).

## Backups (before any write)

`backup_save_directory` copies the world into
`<app_root>/backups/steam/<world>_<timestamp>/` (all root files in
`BACKUP_ROOT_FILES` + `Players/`). `GlobalPalStorage.sav` lives outside the
world dir and gets a sibling `.backup` instead. `app_root` = `PS_APP_ROOT` env
or cwd. Mod deployments keep their own `BackupSet`
(`modules/ps-server/src/services/mods/deploy/backup.rs`).
