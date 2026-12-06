# Breeding calculator: palcalc-parity rework (2026-12-06)

Branch: `v1.5.x-opt`. Touches `modules/ps-core/src/breeding/`,
`modules/ps-app/src/handlers/breeding.rs`, `scripts/gen-breeding-data.mjs`,
`data/json/breeding*.json` and `frontend/src/{lib,/routes}/**/breeding/`.

## Why

The calculator answered "is there a chain" but not "which chain should I
actually run": it ranked by step count, modeled passive inheritance as a bare
possibility, and had no notion of time. PalCalc (`.OtherTools/palcalc`) solves
the same problem against rules that were reverse-engineered from the Palworld
1.0.5.102999 binary, so its model is the reference. This change brings the
engine to parity with it where the data allows, and fixes three child-species
bugs the old table had.

## Child species: three data bugs

`scripts/gen-breeding-data.mjs` now follows PalCalc's
`PalBreedingCalculator` exactly, and verifies itself against PalCalc when
`PALCALC_DIR` is set (44,850 / 44,850 shared pairs match, self-pairs included).

| Rule | Old behaviour | Now |
|---|---|---|
| `IgnoreCombi` pals are skipped when the game picks a child by breeding rank (a recipe may still produce one) | They could be formula results: `KingWhale + KingWhale → KingWhale`, `DomeArmorDragon + WorldTreeDragon → KingWhale` | Never a formula result. Nothing breeds a Panthalus; you catch it |
| Self-pairs take the same recipe → rank path | The engine short-circuited "same species breeds true" | Table-driven. `KingWhale + KingWhale → DomeArmorDragon`, `PlantSlime_Flower + PlantSlime_Flower → PlantSlime` |
| Roster completeness | `PlantSlime_Flower` (flower-crowned Gumoss) was missing, so 299 pairs had no answer | Restored from `pals.json` by the generator |

The last one has its root cause upstream: `palworld_data_parser`'s
`BreedingParser` de-dupes `DT_PalMonsterParameter` by **tribe**, and that pal
shares tribe `PlantSlime` with Gumoss. The generator repairs it on every run
(`restoreDroppedPals`: a dropped row is restored when it passes PalCalc's
catalog filters and isn't a case-variant of a pal already listed), so the
pipeline is correct as long as the generator runs after the parser — which
AGENTS.md already requires.

A rank tie is broken by table order in the game. The parser doesn't record row
order, so the generator stands in with "the row whose id IS the tribe, then the
non-variant, then the id", and proves that against PalCalc's real `InternalIndex`
for every genuine tie in the pool (one today: Gumoss over its flower form).

## The engine

| Module | Role |
|---|---|
| `data.rs` | Loads the three JSONs; dense `u16` species indices; `forward_idx` is the zero-allocation pair lookup the solver lives in |
| `candidate.rs` | `PalRef` (a starting pal or a bred child) and `GroupKey` — what makes two candidates interchangeable |
| `prob.rs` | Inheritance odds: `passives_exact` (port of PalCalc `Passives.cs`) and `ivs` (port of `IVs.cs`) |
| `effort.rs` | Time model: eggs × breed time, incubation by rarity, capture time, how two parents' efforts combine |
| `solver.rs` | The search (below) |
| `chain.rs` | Flattens a solved route into the wire `Chain` |
| `sources.rs` | Save Mode / Selection Mode / wild adapters |

### What a step costs

The game rolls how many passives to inherit, picks them from both parents'
combined list, then rolls random additions. For a child with exactly the wanted
passives plus `k` unwanted ones, `prob::passives_exact(pool, wanted, total)`
gives the odds. The solver emits one candidate per allowed `k` (capped by
`max_irrelevant_passives`, default 1, PalCalc's default), each priced at the
*cumulative* odds of hatching something at least that clean.

- `chance = passives × IVs`, where the IV part is P(the stats come from the
  parents) × ½ per stat only one parent can supply.
- `eggs = ceil(1 / chance)`, then `ceil(eggs / p(gender))` when the plan needs a
  specific gender.
- A step costs `eggs × 600 s + incubation(rarity)`. Two bred parents share one
  farm, so the second brood overlaps the first egg's incubation.

When no passives are requested every egg is accepted (odds 1); there is nothing
to gain from pricing a cleaner child nobody asked for.

### The search

Generation-by-generation working set, as before, ranked by effort instead of
step count:

1. **Reachability pruning** — a pair is bred only if its child can still reach
   the target within the remaining generation budget (`breeding_distance.json`).
2. **Grouping** — candidates sharing (species, gender, wanted passives, count of
   extra slots, IVs they can pass on) are interchangeable; only the cheapest
   survives.
3. **Delta scheduling** — a pair is re-bred only when one of its candidates is
   new or just got cheaper.
4. **Result ceiling** — once `4 × max_results` finished routes are known, a
   pair whose floor cost (parents + one egg + incubation) already exceeds the
   worst of them is skipped. Sound because effort only accumulates down a chain.
5. **Wild-pal cap** — `max_wild_pals` (default 1, PalCalc's `MaxWildPals`);
   `null` is unlimited.

Effect on the heavy cases (60 owned pals, 4 passives, owned + wild):

| Scenario | Before | After |
|---|---|---|
| owned + wild, 4 passives, 6 generations | 7.7 s | 0.25 s |
| 60 owned, 4 passives | 2.8 s | 0.22 s |
| wild only | 9 ms | 1 ms |

Both before/after numbers are the `dev` profile on the same machine.

## Wire format

Request `breeding_chain` gained optional fields; every one has a default, so
older clients keep working:

| Field | Meaning |
|---|---|
| `max_irrelevant_passives` | Extra passives a bred pal may carry (default 1) |
| `required_ivs` | `{hp, attack, defense}` minimums; left-out stats are "don't care" |
| `max_wild_pals` | Caught pals a route may use: absent = 1, explicit `null` = unlimited |
| `pals[].ivs` | `{hp, attack, defense}` per starting pal; `attack` is the save's `talent_shot` |

Passive ids are matched case-insensitively against `passive_skills.json`, since
the frontend already treats skill ids case-insensitively.

Response: `Chain` gained `expected_eggs` and `estimate_seconds`; `BreedingStep`
gained `parent_a_gender` / `parent_b_gender` / `child_gender` (the genders the
plan settles), `chance`, `expected_eggs` and `seconds`; the response gained
`stats` (`SolveStats`). A bred child reports `(Random)` for every passive slot
the game fills at random — we can't name it ahead of time.

No message type was added, so the wire-string count is unchanged and the
wire-contract corpus is untouched (it has no breeding fixtures — see gaps).

## Deliberately not modeled

Same list as PalCalc's own LIMITATIONS, plus what it models and we don't:

- **Attack skills, Special Cakes, surgery, Gender Reversers, optional passives,
  training.** PalCalc models these; they need data the breeding JSONs don't
  carry (move tables, cake effects, surgery tables).
- **Random passives on wild pals.** A wild pal counts as having none, so a
  required passive has to come from an owned or hand-picked pal. The UI says so
  when that is why a search came back empty.
- **Mutation, fresh random IVs that happen to qualify, the game's random-passive
  selection bug.** All make a real attempt cheaper, so estimates lean conservative.
- **Composite owned candidates** (PalCalc merges a male and a female of one pal
  so either gender is available later). We keep both as separate candidates.

## Frontend

`+page.svelte` went from 664 to 595 lines while gaining the controls, because
the state moved into one bound `ChainSettings` object and the duplicated markup
into shared components:

- `ChainTargetFields` — target, gender (impossible genders are disabled),
  required passives, unwanted-passive cap, IV targets. Used by both the list
  view and the graph's side panel.
- `PoolEditor` — Selection Mode's pool. The same species can be added twice;
  each entry has its own gender and passives.
- `PassiveMultiPicker` — built on the app's existing `Combobox` +
  `PassiveSkillOption`.
- `GraphLayout` — the frame shared by Direct Mode and the chain modes
  (error strip, canvas, side-panel column, phone bottom sheet).
- `ChainEstimate` — the "~2h 15m · ~12 eggs · 19%" badge; also drawn on the
  tree nodes (the card grew by one text line, `nodeHeight` 52 → 64).

Direct Mode no longer hides Parent A's species from Parent B: breeding two of
the same species is a real pairing, and it is exactly where the self-pair rules
above show up.

## Verification

- `cargo test -p ps-core --lib breeding` — 41 tests: the PalCalc README's worked
  passive example (2% / 5.5%) and IV table, the three data bugs, gender and IV
  pricing, the wild cap, chain lineage invariants.
- `cargo test -p ps-server --test integration breeding_save_mode::` — Save Mode
  end-to-end against the world1 fixture.
- Generator self-checks with `PALCALC_DIR` set (parity, priorities, tie order).
- Frontend: `svelte-check` (0 errors) and 31 vitest breeding tests. The page
  was also checked by hand in a browser against a dev server.
- **Not run:** `cargo test --workspace` as a whole, and an automated
  browser-level test of the new controls (a script for one exists in this
  change's history but was never executed). Neither gate should be assumed
  green from this document.

## Known gaps

- No breeding fixtures in `tests/fixtures/contract/`, so the wire-contract
  suite does not guard these messages.
- `breeding_meta.json` has no generator (legacy artifact). A restored pal falls
  back to 50/50 gender odds and `pal_info.name`, which is right for the one pal
  affected today.
- The frontier is capped at 4,000 groups by cost. Only requests that ask for
  the moon reach it, and it costs them their most expensive routes.
