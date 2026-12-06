---
name: palstudio-breeding
description: Work on PalStudio's breeding calculator — the game's breeding rules (palcalc semantics, CombiRank formula, unique combos, IgnoreCombi, self-pairs), the breeding JSON files and their generator, the ps-core breeding engine (BreedingDB, direct lookups, reachability, inheritance odds, the effort model, the effort-ranked chain solver and its pruning), source adapters for Direct/Selection/Save modes, the WS messages, and the /breeding UI with its dendrogram.
---

# Breeding

## Game rules (what the data encodes)

The rules follow **palcalc** (reverse-engineered from the Palworld
1.0.5.102999 binary; its `PALWORLD-BREEDING-MECHANICS.md` is the spec). The
header of `scripts/gen-breeding-data.mjs` is the authoritative statement.

- **Roster:** every tribe in `breeding.pal_info`, plus standalone pals that
  `pals.json` has but `pal_info` dropped (`restoreDroppedPals`, e.g.
  `PlantSlime_Flower`).
- **Parents (universe):** pals with a real CombiRank (`0 < rank < 9999`).
  IgnoreCombi pals **are** valid parents.
- **Formula results (pool):** the universe minus unique-combo children
  **minus IgnoreCombi pals**. The game skips IgnoreCombi pals when it picks a
  child by rank, though a unique recipe can still produce them.
- Every unordered pair, **self-pairs included**, goes recipe first
  (`DT_PalCombiUnique`), then the formula:
  `childPower = floor((rankA + rankB + 1) / 2)` → the pool pal nearest to it.
  Ties go to the higher `combi_duplicate_priority`, then table order. The
  parser doesn't keep row order, so the generator uses "the row whose id is
  the tribe, then the non-variant, then the id" and proves it against
  palcalc's `InternalIndex`. Self-pairs don't automatically "breed true" (e.g. `PlantSlime_Flower +
  PlantSlime_Flower → PlantSlime`).
- **Distances** (`MinBreedingSteps`): `dist(a,a)=0`, 1 for direct children,
  otherwise 1 + the minimum over breedable children. Unreachable = `10000`
  (`UNREACHABLE`).
- Fixed regressions worth re-checking after any change: Bastigor + Chikipi →
  Felbat (the old table dropped IgnoreCombi parents); KingWhale + KingWhale
  must **not** give KingWhale; WorldTreeDragon must not appear as a formula
  child.

## Data (`data/json/`, generated: never hand-edit)

| File | Contents |
|---|---|
| `breeding.json` | `pal_info` (name, combi_rank, rarity, ignore_combi, icon), `unique_combos`, `child_to_parents_formula`, `child_to_parents_unique` |
| `breeding_distance.json` | `species → species → min steps` (10000 = unreachable) |
| `breeding_meta.json` | `gender_prob`, `breedable_genders`, `display_names` |

Regenerate with `node scripts/gen-breeding-data.mjs`.
`PALCALC_DIR=<palcalc checkout>` adds parity checks; the maintainer's copy
lives at `../.OtherTools/palcalc` (`PalCalc.GenDB/PalBreedingCalculator.cs`).

## Engine (`modules/ps-core/src/breeding/`, pure, wasm-safe)

| File | Role |
|---|---|
| `data.rs` | `BreedingDB`: loads the three JSONs from `GameData`, gives every species a dense `u16` index (the hot path never hashes names), inverts the formula into `pair_formula`, unique combos override, `reachable_idx()` |
| `direct.rs` | `direct_child`, `direct_partners` (A + ? → target), `direct_parents` (? + ? → target) |
| `graph.rs` | `min_steps`, `can_reach` over the distance map, with a one-step fallback for pals added after the map was generated |
| `model.rs` | `BreedingSpec` (target, required passives ≤ 4, target gender, max generations/results, `max_irrelevant_passives` (default 1), `required_ivs: IvTarget`, `max_wild_pals` (default 1, `None` = unlimited)), `Chain`, `Gender`, `IvValues`, `RANDOM_PASSIVE`, … |
| `candidate.rs` | `PalRef`/`SourcePal` (a candidate and its lineage), `GroupKey` (what makes candidates interchangeable), `ChildTraits`, `Passives` |
| `prob.rs` | Inheritance odds for passives and IVs (ports of palcalc's `Passives.cs` / `IVs.cs`). Mutation and lucky random rolls aren't modelled, so estimates lean conservative |
| `effort.rs` | Time model: one breeding farm, several incubators (eggs are laid one at a time, hatch in parallel). Use it to compare routes, not as a promise |
| `solver.rs` | `solve(db, source, spec) -> Vec<Chain>`; `solve_detailed` also returns `SolveStats` |
| `chain.rs` | Flattens a solved tree into the wire `Chain`: parents first, lineage by index, nodes keyed by *(ref, gender)* |
| `hash.rs` | Fx-style hasher for the solver's small integer keys (SipHash was a real share of the pair loop's cost) |
| `sources.rs` | `OwnedSource` (Save mode: real pals with gender/passives/IVs/provenance), `SelectedSource` (Selection mode: typed picks, Wildcard gender by default), `WildSource` (one Wildcard ref per breedable species), `CompositeSource` |

### How the solver works (keep these properties)

- Routes are ranked by **estimated effort** (palcalc's model), not by step
  count; the shortest tree often isn't the fastest.
- Each step is priced as "eggs until a clean enough child hatches": the odds
  of exactly the wanted passives plus `k` unwanted ones, with one candidate
  per allowed `k` (capped by `max_irrelevant_passives`). A wanted gender
  multiplies the egg count by `1 / p(gender)`. With no passives requested,
  every egg of the right species counts.
- The search stays tractable because of:
  1. **Reachability pruning:** breed a pair only if the child can still reach
     the target within the remaining generations.
  2. **Grouping** by `GroupKey` (species, gender, wanted passives carried,
     extra slots filled, inheritable IVs), keeping only the cheapest per group.
  3. **Delta scheduling + a result ceiling:** re-breed a pair only when one
     side is new or got cheaper. Once enough routes are known, skip any child
     already costlier than the worst of them (effort only accumulates).

Design record: `docs/Arch/breeding-engine-2026-12-06.md` (why, the three
data-bug fixes, wire additions, what isn't modelled).

> This engine was being reworked in the working tree on 2026-12-06 (new
> `candidate`/`chain`/`effort`/`hash`/`prob` modules). If a file named here is
> missing or different, trust the code and update this table.

## Wire API

| MessageType (ps-app `handlers/breeding.rs`) | Frontend (`src/lib/breeding/api.ts`) |
|---|---|
| `get_breeding_pals` | `breedingApi.breedingPals()` |
| `breeding_direct_child` `{parent_a, parent_b}` | `breedingDirectChild` |
| `breeding_direct_partners` `{parent_a, target_child}` | `breedingDirectPartners` |
| `breeding_direct_parents` `{target_child}` | `breedingDirectParents` |
| `breeding_chain` (ChainRequest: spec + pool + `include_wild`) | `breedingChain` |

All five are read-only (allowed for view-only peers) and run in the browser
build too.

## UI (`/breeding`)

- `routes/breeding/+page.svelte` + `breedingPageHelpers.ts` +
  `components/` (`BreedingDirectView`, `BreedingChainControls`).
- The mode lives in the URL: `?mode=direct|selection|save` (`queryParam`).
  `save` needs a loaded save; the webapp falls back to `direct` without one.
- Shared widgets: `lib/components/breeding/` (PalPicker, PassiveMultiPicker,
  IvTargetInputs, PoolEditor, ChainCard, ChainDendrogram, GraphView,
  GenderRatio, …).
- Dendrogram: `lib/breeding/dendrogram/` (tree builder, layouts, engine, PNG
  export), with unit tests.
- Strings: `m.breeding_*` in `data/json/ui/en.json`.

## Tests

- Rust: unit tests in the breeding modules, plus
  `modules/ps-server/tests/breeding_save_mode.rs` (Save mode over a fixture
  save).
- UI: `lib/breeding/dendrogram/*.test.ts`,
  `routes/breeding/__tests__/*.render.test.ts`,
  `lib/components/breeding/__tests__/`.
- After regenerating data, spot-check the regression pairs listed under
  "Game rules" through `breeding_direct_child`.
