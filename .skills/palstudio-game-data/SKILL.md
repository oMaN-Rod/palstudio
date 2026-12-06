---
name: palstudio-game-data
description: Use and regenerate PalStudio's game data — what lives in data/json/ (tables, l10n, hand-maintained ui strings), how the C# palworld_data_parser and the scripts/gen-*.mjs generators produce it, how GameData loads it in Rust and the frontend gets its copy, 3D models/map tiles/DEM, and the rules for changing any of it after a game patch.
---

# Game data

## The rule

`data/json/` is **generated**. Change it by rerunning a generator, never by
hand-editing (a patch-day regeneration would wipe the edit). **One
exception:** `data/json/ui/{locale}.json` holds the app's own UI strings
(Paraglide messages) and *is* edited by hand.

## What's there

- **Tables (35 files):** `pals`, `items`, `active_skills`, `passive_skills`,
  `elements`, `technologies`, `lab_research`, `missions`, `buildings`,
  `exp`, `friendship`, `relics` + `relic_data`, `skill_fruits`,
  `work_suitability`, `presets`, `breeding` + `breeding_distance` +
  `breeding_meta`; map artifacts (`fast_travel_points`, `dungeons`,
  `bosses`, `effigies`, `towers`, `notes`, `eggs_spawners`, `camps`,
  `ancient_ruins`, `kinship_peach`); 3D/map meshes (`pal_meshes`,
  `scenery_meshes`, `map_object_meshes`, `structure_meshes`,
  `map_object_footprints`).
- **`l10n/<lang>/`:** game names and descriptions per language (16 game
  locales: `de en es es-MX fr id-id it ko pl pt-BR ru th tr vi zh-Hans
  zh-Hant`). Files: pals, items, skills, buildings, technologies, missions,
  relics, towers, fast travel, work suitability, `ui.json` (in-game UI
  terms).
- **`ui/<locale>.json`:** PalStudio's own UI strings (hand-maintained; see
  `palstudio-frontend` → i18n).

## Who produces it

| Producer | Makes |
|---|---|
| `../palworld_data_parser` (C#/.NET 10, CUE4Parse; reads the game `.pak` + `Mappings.usmap`) | Most JSON tables + `l10n/`, structure/map-object `.glb` meshes, textures, DEM, pal renders. `palworld run` = parse → meshes → textures → images → verify (`--with-dem` adds DEM). Output goes to its git-ignored `processed/`, then gets copied into this repo |
| `scripts/gen-breeding-data.mjs` | `breeding.json`, `breeding_distance.json` (see `palstudio-breeding`) |
| `scripts/gen-relic-data.mjs` | `relic_data.json` from the `DT_PlayerStatusRankMasterDataTable` export |
| `scripts/gen-relic-l10n.mjs` | `l10n/<lang>/relics.json` |
| `scripts/gen-relic-icons.mjs` | `frontend/src/lib/assets/img/relic_*.webp` |
| `scripts/gen-map-tiles.mjs` | MapLibre tile pyramid in `frontend/static/maps/` |
| `scripts/gen-json-manifest.mjs` | Copies `data/json/` (with `l10n/`, `ui/`) into `frontend/static/data/json/` + a manifest for the web build. `dev.sh`/`dev.ps1` and `build:web` run it automatically |

Run the `.mjs` generators from the repo root: `bun scripts/<name>.mjs <args>`.
The four that read an FModel/parser export (`<Exports>/Pal/Content`) print
their usage when run with no arguments. The parser and exports live outside
the repo, so on a machine without them, say you can't regenerate instead of
editing by hand.

## How it's consumed

- **Rust:** `ps_core::gamedata::GameData::load(data_dir)` loads every
  `*.json` under `--data-dir` recursively (`l10n/`, `ui/` included) and
  serves it by key. A malformed file fails loudly with its name. Server
  `--data-dir` defaults to `./data` (Docker `/app/data`, read-only). Static
  data reaches the UI through `Get*` messages (`GetPals`, `GetItems`,
  `GetMapLayer`…), all read-only.
- **Browser webapp:** the worker fetches `frontend/static/data/json/` via the
  manifest (that's why `chests.json`, 3 MB, isn't bound to a map layer).
- **UI caches:** `frontend/src/lib/data/*.svelte.ts` (one module per table).
- **Breeding:** `BreedingDB` from the three breeding files.

## Binary assets (in `frontend/static/`, generated)

- `maps/mainmap/`, `maps/tree/` tile pyramids; `maps/dem/` terrain;
  `maps/scenery_instances_{mainmap,tree}.bin` (instanced scenery streams).
- `models/pals/*.glb` (about 324, `<pal>_<hash>.glb`), `models/mapobjects/*.glb`.
- Pal icons under `/icons/pals/` (paths referenced from `breeding.json`).

The `.glb`s are optimised by the parser (gltfpack, draco, embedded webp
textures); don't re-export them by hand.

## After a game patch

1. Regenerate with the parser (and the relevant `gen-*.mjs` scripts).
2. Diff `data/json/` and review the changes (new pals, renamed keys).
3. Rerun the breeding generator. Spot-check pairs and new pals' distances.
4. `cargo test --workspace` (`gamedata` has a "loads the real repo data dir"
   test; `*.real.test.ts` map tests read the real assets), `bun run check`.
5. Wire-contract fixtures don't echo static data, so a data refresh shouldn't
   break them. If one breaks, look closer.
