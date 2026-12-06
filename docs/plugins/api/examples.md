# Worked example: `delete_empty_guilds`

> Part of the [plugin API reference](README.md) — the complete runtime
> reference for PalStudio plugin authors. New to plugins? Start with the
> [plugin guide](../README.md).

# Worked example: `delete_empty_guilds`

From the bundled `pst.cleanup` plugin (`modules/ps-app/src/bundled/pst.cleanup/main.lua`):

```lua
function delete_empty_guilds()
  local removed, unresolved = save.guilds():delete_where(function(guild)
    return guild.player_count == 0
  end)
  local summary = string.format("Deleted %d empty guild(s)", removed)
  if unresolved > 0 then
    summary = summary .. string.format(" (%d could not be resolved and were left in place)", unresolved)
  end
  return {
    summary = summary,
    counts = { guilds = removed, unresolved = unresolved },
  }
end
```

- `save.guilds()` returns a fresh iterator; calling `:delete_where(...)` on it
  (rather than iterating it directly) invokes the bulk form. This requires
  both `save.read` and `save.write` in the manifest.
- The predicate reads one field (`guild.player_count`) off each guild handle
  and returns a plain boolean - no mutation happens inside it, satisfying the
  mutation-during-iteration rule; `delete_where` performs the actual deletes
  itself, afterward, in its own pass.
- `removed` is how many guilds were actually deleted; `unresolved` is
  `delete_where`'s own second return - guilds the predicate selected that the
  host could not resolve at apply time (a dangling reference), kept separate
  from anything the predicate itself chose to spare so a summary can report
  "the script chose to leave this alone" and "this could not be resolved at
  all" as two different things.
- The returned table's `summary` and `counts` are both lifted onto the run
  outcome directly (and the whole table is also available as `result`), so a
  UI panel can render either the summary text or the structured counts
  without parsing the other.

## The `pst.cleanup` plugin

Bundled at `modules/ps-app/src/bundled/pst.cleanup/` (`modules/ps-app/src/bundled/pst.cleanup/main.lua`),
`pst.cleanup` ("Save Cleanup") ports PalworldSaveTools' Delete family: thirteen
commands that remove dead or invalid save entries, as against resetting
regenerable state (`pst.reset`) or clamping a value back into range
(`pst.repair`). The manifest declares `save.read`, `save.write`, `save.raw`,
`players`, `gamedata`, and `log`: `save.raw` and `players` because several
commands address a `player:<uid>` or `player_dps:<uid>` raw target directly,
`gamedata` because several check an id against a loaded catalog, and `log`
for `remove_invalid_items_from_save`, the only command here that reports
unknown ids through `log.warn` rather than folding them into its result.

| id | title | params | does |
|---|---|---|---|
| `delete_all_skins` | Delete All Skins | none | Clears every applied-skin field in the world and clears each player's own stored skin-inventory record. Skins are cosmetic, so nothing else about the save changes. |
| `delete_imported_pals` | Delete Imported Pals | none | Removes every pal flagged DNA-imported, from the world and from each player's dimensional storage. |
| `delete_empty_guilds` | Delete Empty Guilds | none | Removes guilds with no remaining members. This is the command quoted in the worked example above. |
| `delete_inactive_players` | Delete Inactive Players | `days` (default `30`, `1..=3650`) | Removes players whose `last_online_ts` is older than `now - days`. Guild admins are never removed. |
| `fix_all_negative_timestamps` | Fix Future Timestamps | none | Clamps a `last_online` timestamp that sits in the future back to the world's current time. |
| `remove_invalid_pals_from_save` | Remove Invalid Pals | none | Removes pals whose species id is not in the game's pal catalog, from the world and from each player's dimensional storage. Bosses, lucky pals and predators are kept. |
| `remove_invalid_items_from_save` | Remove Invalid Items | none | Clears item slots whose item id is not in the game's item catalog. |
| `remove_invalid_passives_from_save` | Remove Invalid Passive Skills | none | Removes passive skills that are not in the game's passive-skill catalog, from pals in the world and in each player's dimensional storage. |
| `delete_duplicated_players` | Delete Duplicated Players | none | Where one player uid has more than one character record, keeps the most recently online one and removes the rest. |
| `delete_inactive_bases` | Delete Inactive Bases | `mode` (`inactive` / `below level` / `both`, default `inactive`), `days` (default `30`), `level` (default `10`) | Removes bases whose guild members all fail the chosen filter. |
| `delete_non_base_map_objects` | Delete Structures Outside Bases | none | Removes structures whose `base_id` is set but does not resolve to a base, and the work entries that referenced them. |
| `delete_invalid_structure_map_objects` | Delete Invalid Structures | none | Removes structures whose `id` is not in the game's building catalog, and the work entries that referenced them. Treasure boxes, resource nodes, dropped items and death bags are kept. |
| `delete_unreferenced_data` | Delete Unreferenced Data | none | Removes ownerless pals, clears stale structure-builder references, and removes orphaned work records and unreferenced item records. |

### Behavioural notes

- **`remove_invalid_pals_from_save` keeps bosses, lucky pals and predators.**
  A boss or predator's `character_id` carries a `BOSS_` or `PREDATOR_`
  prefix the pal catalog does not list under, so a straight catalog lookup
  would misread every one of them as invalid; both prefixes are checked
  directly instead of trusting the catalog for them. A lucky pal is not
  flagged `is_boss`, but its `character_id` carries the same `BOSS_` prefix a
  real boss's does, for the same reason - `is_lucky` covers exactly that gap.
- **`delete_non_base_map_objects` only removes an object whose base id is set
  but unresolvable.** An object with no base id at all is not an orphan -
  it is world content with no base to belong to in the first place: a
  treasure box, a resource node, a dropped item. Those are never touched by
  this command, only structures that name a base that no longer exists.
- **`delete_invalid_structure_map_objects` spares treasure boxes, resource
  nodes, dropped items and death bags.** The building catalog is not a
  superset of everything a save's structure list holds - those four are
  legitimate world content with no catalog entry, and are recognised by id
  rather than mistaken for invalid structures. The catalog match itself is
  case-insensitive, since several real structure ids differ from their
  catalog key only in case.
- **`delete_inactive_bases` skips a base whose guild has no readable
  members, counting it separately rather than deleting it.** A guild with no
  member found here means unknown, not inactive: a member's own `.sav` might
  simply be missing from the save bundle. Such a base is left alone and
  counted under its own `skipped_unknown`, not folded into the removed count
  or silently treated as empty.
- **`delete_duplicated_players` leaves guild membership records alone.** It
  deletes the discarded character entry from `CharacterSaveParameterMap`
  directly, but the guild roster's own copy of that player's membership
  lives in a typed struct `raw` cannot reach - see "Data unreachable through
  raw" below. Which record survives is decided by `last_online_ts` (most
  recent wins); a tie, including two missing timestamps, keeps the lower map
  index, so the outcome never depends on visit order.
- **`delete_all_skins` also clears each player's stored skin inventory.** A
  player's `SkinInventoryInfo` block exists in every player's save whether or
  not a skin was ever applied, unlike the `SkinName` and
  `SkinAppliedCharacterId` fields it clears everywhere else, which only exist
  where a skin actually is - so it is counted separately rather than folded
  into the same count.
- **`fix_all_negative_timestamps` only clamps the copy `save.players()` reads
  from.** A player's `last_online` timestamp also has a duplicate copy in the
  guild roster's own member-info block, for guild membership display; that
  copy is unreachable through `raw` for the same reason guild rosters always
  are (see below), so this command cannot update it and does not claim to.
- **`delete_unreferenced_data` cannot use `save.pals():delete_where` for its
  ownerless-pal sweep.** That bulk form's apply phase requires the pal's
  owning player or guild base to still resolve, which is exactly what an
  ownerless pal fails by definition. It deletes the
  `CharacterSaveParameterMap` entry directly instead, the same way
  `delete_duplicated_players` does, since a pal with no owner and no base
  worker slot needs nothing else resolved to remove it.

### Data unreachable through raw

Guild rosters (`GroupSaveDataMap`) decode to a typed Rust struct, not the
generic property bag `raw.*` walks - every entry's `RawData` reports
`raw.kind` as `"opaque"`, and an opaque node has no children no matter how
its path is written. That is why `delete_duplicated_players` leaves the
discarded record's guild-membership entry in place, and why
`delete_unreferenced_data` does not cascade a removed pal's or player's
membership out of its guild: neither command has anything to call and
nothing to walk that would reach it. This is not unique to this plugin - see
the note under `pst.tools` below.

`save.pals()` (and so `save.pals():delete_where`) covers the world only:
pals held in a player's own dimensional storage are a separate save file,
`player_dps:<uid>`, reached only through `raw.*` or
`save.delete_dps_pals()`. Coverage of dimensional storage varies by command:

| Command | Dimensional storage |
|---|---|
| `delete_all_skins` | Not touched - only world skin fields and each player's skin-inventory record. |
| `delete_imported_pals` | Swept, via `save.delete_dps_pals()` against every player whose storage has an imported-pal slot. |
| `delete_empty_guilds` | Not applicable. |
| `delete_inactive_players` | Not applicable. |
| `fix_all_negative_timestamps` | Not touched. |
| `remove_invalid_pals_from_save` | Swept, the same way as `delete_imported_pals`. |
| `remove_invalid_items_from_save` | Not applicable - dimensional storage holds pals, not item slots. |
| `remove_invalid_passives_from_save` | Swept - each stored pal's `PassiveSkillList` is filtered in place. |
| `delete_duplicated_players` | Not touched. |
| `delete_inactive_bases` | Not applicable. |
| `delete_non_base_map_objects` | Not applicable. |
| `delete_invalid_structure_map_objects` | Not applicable. |
| `delete_unreferenced_data` | Not touched - the ownerless-pal sweep only reaches the world's `CharacterSaveParameterMap`. |

A player missing a `_dps.sav` entirely - dimensional storage is unlocked
separately from the rest of the game - is treated as empty storage rather
than an error by every command that sweeps it.

## The `pst.reset` plugin

Bundled alongside `pst.cleanup` (`modules/ps-app/src/bundled/pst.reset/`), `pst.reset`
("World Reset") ports PalworldSaveTools' Reset family: seven commands that
each clear save state the game regenerates on next load. Every command but
one is a single `raw.delete` against one key under the level's
`worldSaveData`; the manifest declares `save.read`, `save.raw`, and
`players` - `players` because `fix_missions` addresses `player:<uid>` raw
targets. `raw.delete` is gated on `save.raw` alone, so the family needs no
`save.write` (which would additionally install `delete_where`/
`clear_slots_where`, a write surface this plugin has no use for) and no `log`
(no command calls `log.*`).

| id | title | removes |
|---|---|---|
| `reset_supply_drops` | Reset Supply Drops | `level`: `worldSaveData.SupplySaveData` |
| `reset_anti_air_turrets` | Reset Anti-Air Turrets | `level`: `worldSaveData.FixedWeaponDestroySaveData` |
| `reset_oilrig` | Reset Oil Rig | `level`: `worldSaveData.OilrigSaveData` |
| `reset_invader` | Reset Invaders | `level`: `worldSaveData.InvaderSaveData` |
| `reset_dungeons` | Reset Dungeons | `level`: `worldSaveData.DungeonPointMarkerSaveData` **and** `worldSaveData.DungeonSaveData` |
| `reset_lock_gimmick` | Reset Lock Gimmicks | `level`: `worldSaveData.LockGimmickSaveData` |
| `fix_missions` | Reset Missions | every player's `SaveData.CompletedQuestArray_FullRelease` |

- **`reset_dungeons` removes two keys under one command**, because they are
  meaningless apart: the point-marker key describes dungeons that the other
  key holds the actual state for, so removing only one would leave the world
  describing dungeons it has no state for. Its `counts.dungeon_save_data` is
  how many of the two keys were actually present and removed (0, 1, or 2) -
  not how many deletes were attempted.
- **`fix_missions` is filed under Reset despite its name.** It clears every
  player's completed-quest list so the game re-offers those missions, which is
  a reset of quest-completion state, not a repair of a broken value - hence
  its home in this family rather than Fix. The command id is `fix_missions`;
  the title shown in the UI is "Reset Missions".
- **`fix_missions` reports a count rather than writing a log file.** This port
  has no file system access from inside the sandbox, so it returns a count of
  affected players in the result instead (`counts.players`).
- Unlike the other six commands, `fix_missions` touches per-player files
  rather than the level, and does it with the two-pass collect-then-delete
  shape described in the mutation-during-iteration rule above - a `raw.delete`
  against one player's file bumps the same run-wide mutation epoch a
  `save.players()` iterator over the level relies on, so every uid has to be
  collected before any delete runs.

Bundled command ids are not guaranteed stable across releases - that is only
acceptable because no plugin repository exists yet and there are no
third-party plugins depending on where a bundled command lives; it would not
be acceptable once either exists.

## The `pst.tools` plugin

Bundled at `modules/ps-app/src/bundled/pst.tools/`, `pst.tools` ("Save Tools") ports
PalworldSaveTools' Misc family of world-clock, diagnostic, and
inventory-resize functions. The manifest declares `save.read`, `save.write`,
`save.raw`, and `players`: `save.write` for `container.set_slot_count()` and
`save.unlock_private_chests()`, `save.raw` for `edit_game_days`'s direct write
to the world clock, and `players` because `modify_all_player_slots` addresses
a `player:<uid>` raw target to find each player's inventory container id.

| id | title | does |
|---|---|---|
| `edit_game_days` | Set Game Day | Sets the world clock to the given in-game day (`0..=100000`). |
| `paldefender_commands` | PalDefender Commands | Generates a `/killnearestbase x y z` console command for every base camp. |
| `modify_one_container_slots` | Resize One Container | Sets one container's slot count by id (`1..=1000`). Refuses rather than dropping slots that still hold items. |
| `modify_all_player_slots` | Resize All Player Inventories | Sets every player's main inventory to the given slot count (`42..=999`). Refuses per player rather than dropping slots that still hold items. |
| `modify_all_guild_chest_slots` | Resize All Guild Chests | Sets every guild's chest container to the given slot count (`1..=1000`, default `50`). Refuses per container rather than dropping slots that still hold items. |
| `unlock_all_private_chests` | Unlock All Private Chests | Clears the ownership lock on every private chest and item booth in the world. No params. |
| `max_all_pals` | Max All Pals | Raises every world and dimensional-storage pal to the maximum level, soul ranks, condensing rank and friendship, and marks it awakened. `cheat_mode` (default `false`) uses `255` in place of the game's own caps for level, soul ranks and condensing rank. |
| `unlock_viewing_cage_for_player` | Unlock Viewing Cage | Adds the Viewing Cage technology to one player's unlocked list, without granting any other technology. |

### Behavioural notes

- **`paldefender_commands` returns its lines in the result rather than writing
  a log file.** A plugin has no filesystem access, so this returns the
  generated lines in the result's `lines` field instead, for the UI to offer
  as copyable text. A base whose location cannot be read is skipped and
  counted under its own `unresolved` key rather than folded into `bases` or
  dropped silently.
- **Every resize command refuses a shrink that would drop occupied slots.**
  `container.set_slot_count` compares the requested capacity against each
  slot actually holding an item, so it refuses precisely the shrinks that
  would destroy something and no others.
- **`unlock_all_private_chests` covers item booths, but leaves the
  `is_private_lock` flag untouched.** It clears `private_lock_player_uid` on
  every lockable model, item booths included, but does not zero each booth's
  own `is_private_lock` flag.
- **`max_all_pals` caps talents at 100 even under `cheat_mode`.** The host's
  own pal writer refuses a talent outside `0..=100`, so `cheat_mode`'s `255`
  applies to level, soul ranks and condensing rank only - a talent write is
  clamped to 100 before it is ever attempted. It also does not raise work
  suitability on a dimensional-storage pal: a world pal's `work_suitability`
  is a flat rank per work type, which this command maxes out, but a
  dimensional-storage pal's is stored as an additive list instead, a
  different shape the command does not attempt to touch.
- **`unlock_viewing_cage_for_player` writes a technology id it does not
  validate.** The id is `DisplayCharacter`. `player.technologies` is one of
  the fields nothing checks against the game's own lists (see above), so the
  spelling has to match `technologies.json`'s own key exactly, with no
  catalog lookup to catch a typo.

### Data unreachable through `raw`

Some save data lives on a **typed Rust struct** inside the save rather than in
the generic property bag `raw.*` walks. `raw.kind` reports a node backed by
such a struct as `"opaque"`, and an opaque node has no children - no `raw`
path expression can reach inside one, no matter how it is written. That data
is not undecoded, though - only unreachable through `raw`; a command can still
read or write it through a host method bound onto a typed field or handle, the
same way `save.unlock_private_chests()` and `guild.chest_container_id` do for
the map-object lock and the guild chest id.

`save.rebuild_guild_membership()` is the third and strongest example. Every
character-map entry's `RawData` decodes to `PalCharacterData`, a typed
struct with four fields; `raw`'s own struct-walking rule for it exposes
exactly one of them, `object` (the `SaveParameter` property bag - which is
why `RawData.SaveParameter.*` stays reachable everywhere else in this
document). `group_id`, the sibling field this method reassigns, is not
`object`, so no path expression reaches it - not opaque data with a route
around it, but a field the walker has no rule to descend to at all, on any
entry.

This is not unique to these three - the guild-tail data behind
`GroupSaveDataMap` (member online timestamps, base ownership, and more) is
opaque to `raw` for the identical reason, and any future command reaching for
it through `raw` will hit the same wall.

## The `pst.repair` plugin

Bundled at `modules/ps-app/src/bundled/pst.repair/`, `pst.repair` ("Save Repair")
ports PalworldSaveTools' Fix family onto the plugin API: ten commands that
clamp an out-of-range value back into its legal range or restore a piece of
state that has gone missing or drifted out of sync, as against removing dead
entries (`pst.cleanup`) or resetting regenerable state (`pst.reset`). It is
also the plugin the "Worked example" above quotes the view of. The manifest
declares `save.read`, `save.write`, `players`, and `gamedata`: `players`
because `trim_overfilled_inventories` reads a player's `common_container_id`
and `essential_container_id`, and `scan_illegal_players`/
`fix_illegal_players` read and write `status_point_list` and
`ext_status_point_list` - all four are among the fields gated behind
`players` (see the handle-fields table above) - and `gamedata` because
`fix_invalid_pal_active_skills` checks a pal's skills against the active-skill
and pal catalogs.

| id | title | params | does |
|---|---|---|---|
| `scan_illegal_pals` | Scan For Illegal Pals | `owner` (a player id, default any), `max_level` (default `60`, `1..=255`), `max_rank` (default `4`, `0..=255`) | Lists pals whose level or condensing rank is above the legal maximum. Changes nothing. |
| `fix_illegal_pals` | Fix Selected Pals | `ids` (multiselect), `max_level`, `max_rank` | Clamps the level and condensing rank of the selected pals down to the legal maximum. |
| `repair_structures` | Repair Structures | none | Restores every built structure, chest and resource node in the world to full HP. |
| `scan_illegal_players` | Scan For Illegal Player Stats | `max_points` (default `50`, `0..=9999`) | Lists players who have spent more points on a stat than the legal maximum. Changes nothing. |
| `fix_illegal_players` | Fix Selected Player Stats | `ids` (multiselect), `max_points` | Clamps every over-cap stat of the selected players down to the legal maximum. |
| `fix_all_pals` | Fix All Pals | none | Heals every pal in the world, recomputing its HP and restoring its sanity and fullness, and gives an ownerless pal the owner of the container holding it. Dimensional storage is not touched. |
| `fix_invalid_pal_active_skills` | Fix Invalid Pal Skills | none | Removes equipped and learned skills that a pal's own species cannot learn. A pal whose species does not resolve, or that holds a skill the game data does not list at all, is left untouched and reported. |
| `repair_items` | Repair Items | none | Restores the per-item record for every container slot whose record has gone missing, so the item survives instead of being dropped the next time its container is written. |
| `trim_overfilled_inventories` | Fix Inventory Sizes | none | Resizes every player's main inventory to the size their key items entitle them to: 42 slots plus 3 per inventory expansion, up to four. A resize that would drop an occupied slot is refused and reported. |
| `rebuild_all_guilds` | Rebuild Guild Membership | none | Reassigns every pal to the guild that should own it, taken from its owning player's guild or from the base whose worker container holds it. A pal that resolves to neither is reported and left untouched. |

**This is the shape to reach for whenever a command's output is what the
next command's input should be:** a scan, a pick, then an apply, with a
`ui` view wiring the three steps together - the scan's table feeds the pick,
and the pick feeds the apply's `ids` argument. Without a view, a plugin has
no way to hand a user's row selection to a second command at all, so the
only shape left is a single `fix_all_*` command with no selection -
everything eligible gets fixed, whether the user wanted all of it touched or
not. That shape is sometimes the right one, but it is worth avoiding
whenever a selection is what the user actually wants, which is exactly the
case a scan-then-fix pair exists to serve.

### Behavioural notes

**`scan_illegal_pals` checks level and condensing rank against two
thresholds** - `max_level` and `max_rank`, both parameters with defaults of
`60` and `4` - **and nothing else.** In particular, it does not check:

- **Talents.** A talent outside `0..=100` is a third kind of illegal value,
  but the host's own pal writer already refuses one out of range, so nothing
  a plugin could write would ever put a talent back in range, and no
  scan could find one to report.
- **An unknown species.** A pal whose species id no longer resolves against
  the loaded game data is a different kind of broken save state than an
  out-of-range number, and there is no legal value to clamp it down to -
  clamping only makes sense for a value with a valid range, which "which
  species this is" does not have.

- **`fix_all_pals` does not touch dimensional storage.** `save.restore_pals()`
  walks only the world's `CharacterSaveParameterMap`; a player's dimensional
  storage lives in a separate `_dps.sav` outside that map, so it is never
  reached. This is not an oversight the way it would be for a command that
  otherwise treats a DPS pal and a world pal identically: the pal writer
  itself already treats a DPS pal's heal as a different operation, skipping
  it outright (`apply_pal_dto`'s `if !is_dps { heal_save_parameter(...) }`).
  A DPS pal getting no heal from this command is that same asymmetry, not
  the same fix applied twice.
- **`fix_invalid_pal_active_skills` skips a pal holding a skill the catalog
  does not know, rather than dropping just that skill.** Of the 343 distinct
  skill names the loaded pal catalog's own learnsets name, 25 have no
  `active_skills.json` entry at all - every one of them a boss, gym or raid
  signature move. A pal carrying one of those in its equipped or learned
  list is left entirely untouched and counted under `skipped_uncatalogued`:
  the write path checks a skill list entry by entry against the catalog, so
  writing back a list that still contained an uncatalogued id would be
  refused and fail the whole pal, not just that one entry.
- **`repair_items` restores the link, not the condition.** The command wraps
  `save.repair_item_links()` (see above): a repaired slot's item comes back
  with the minted record's default condition, not its original durability,
  remaining bullets or passive skills. Left unrepaired, such a slot is
  invisible to `container.slots()` and to the game's own inventory reader
  alike, and is deleted outright the next time its container is written -
  this command exists to catch that slot before that happens.
- **`rebuild_all_guilds` never orphans a pal it cannot place.** A pal that
  resolves to neither its owner's guild nor the guild of the base whose
  worker container holds it is reported and left exactly as it is, never
  reassigned to no guild at all - an ownerless pal is exactly what
  `delete_unreferenced_data` (`pst.cleanup`) sweeps away on its next run, so
  guessing wrong here would turn an unresolved membership into a deletion.
- **`trim_overfilled_inventories` counts a refusal rather than retrying it.**
  `container.set_slot_count()` refuses outright when an occupied slot would
  fall outside the requested capacity, and that refusal is surfaced under
  `refused` in the result - it is not retried at a smaller size, and the
  container is left at whatever size it already had.

### Ordering reads and writes in a bulk pal loop

A command that writes fields on many pals in a loop, and also reads a field
it has not yet written on one of them, can turn into the slowest thing it
does without ever looking like a bug: it runs, it finishes, and it is just
slow - in the way "the sandbox is slow" reads, not "this loop is quadratic".

The mechanism is in `ctx.pals`, the pal-summary snapshot `save.pals()` builds
once and every pal handle's field read consults. Writing *any* field on *any*
pal drops that snapshot outright - deliberately, so a later read can never
serve a stale value out of it. A field read then takes one of two paths: if
that exact field was already written on that exact pal this run, it is
served straight from the cached, up-to-date DTO; otherwise the snapshot has
to answer it, and if the snapshot is gone, answering means rebuilding it -
`pal_summaries` over the entire `CharacterSaveParameterMap`, from scratch.
So this:

```lua
for pal in save.pals() do
  pal.level = 60             -- drops ctx.pals
  local ws = pal.work_suitability  -- "work_suitability" was not the field
                                    -- just written, so this rebuilds ctx.pals
                                    -- right here, before the loop even
                                    -- reaches the next pal
end
```

rebuilds the whole snapshot on this very line, for this very pal - not only
when the loop later moves on to find the next id to hand out (which also
consults `ctx.pals`, and would rebuild it again if nothing had already).
Every pal after the first can trigger its own full rebuild, which is
quadratic in the pal count. This is not hypothetical: the natural
single-loop form of `max_all_pals` (`pst.tools`) hit exactly this and
exceeded the sandbox's wall clock on a 2,150-pal fixture.

Moving only the *writes* into a second pass is not by itself enough: a
second pass that still reads each pal's other fields there for the first
time pays the identical cost, because the snapshot it falls back to is the
same shared one, dropped by the very writes that same pass just made to an
earlier pal. The reads have to move, not just the writes.

**The rule:** in a loop that writes pal fields, read every field any pal
will need - for every pal - before the *first* write to *any* pal in the
loop, because the snapshot the fallback path rebuilds from is shared across
every pal in the run, not scoped to one. The reliable shape is two full
passes: a read-only pass over every pal first, then a write-only pass over
the results, working from values the first pass already collected rather
than reading anything fresh. `max_all_pals`'s bundled source
(`modules/ps-app/src/bundled/pst.tools/main.lua`) is the worked example - it
collects `pal.work_suitability` for every pal in a read-only first pass,
*then* writes every field in a second pass over the results, so no read of
an unwritten field ever happens after the first write.

### Dimensional storage coverage

| Command | Dimensional storage |
|---|---|
| `scan_illegal_pals` | Not touched - `save.pals()` covers the world only, so a pal held in dimensional storage is invisible to the scan. |
| `fix_illegal_pals` | Not touched, for the same reason. |
| `repair_structures` | Not applicable. |
| `scan_illegal_players` | Not applicable - dimensional storage holds pals, not player stat points. |
| `fix_illegal_players` | Not applicable, for the same reason. |
| `fix_all_pals` | Not touched - `save.restore_pals()` walks only the world's `CharacterSaveParameterMap`. |
| `fix_invalid_pal_active_skills` | Not touched - only `save.pals()` is walked. |
| `repair_items` | Not applicable - dimensional storage holds pals, not item container slots. |
| `trim_overfilled_inventories` | Not applicable - dimensional storage holds pals, not inventory items. |
| `rebuild_all_guilds` | Not touched - `save.rebuild_guild_membership()` walks the same `CharacterSaveParameterMap` `restore_pals` does. |

