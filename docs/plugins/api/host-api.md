# The host API

> Part of the [plugin API reference](README.md) — the complete runtime
> reference for PalStudio plugin authors. New to plugins? Start with the
> [plugin guide](../README.md).

# The host API

### `ctx` - always installed

A plain table, rebuilt once per run before the script's command function is
called:

| Field | Type | Meaning |
|---|---|---|
| `ctx.dry_run` | bool | Whether this run is a dry run. Every mutating host function checks this itself - a script does not need to branch on it except to change its own wording (see the worked example). Branching the *logic* on it means maintaining two implementations of one count, which is how the two drift apart; reach for a bulk form whose predicate pass is mode-independent instead. |
| `ctx.api_version` | integer | The manifest's declared `api_version`. |
| `ctx.plugin_id` | string | The manifest's `id`. |
| `ctx.command_id` | string | The command id this run invoked. |
| `ctx.now` | integer | Unix seconds, sampled once before the script runs. Lua's `os` library is excluded from the sandbox, so this is the only clock a script has. |
| `ctx.args` | table | The command's declared parameters, coerced and defaulted, keyed by their `id`. |

### `progress` - always installed

- `progress.report(message, fraction)` - `fraction` is optional; when given it
  must be a finite number in `[0.0, 1.0]` or the call errors. Reports go to the
  same progress sink `ps-core`'s own domain calls use, so a consumer can see
  more updates than the script explicitly sent - treat it as "more updates
  than expected," not a 1:1 count with `report` calls.

### `log` - requires `log`

- `log.info(message)`, `log.warn(message)`, `log.error(message)` - each
  appends one line to the run's log, returned to the caller alongside the
  result. Capped at 1000 lines; the 1000th line is replaced with a single
  truncation notice and every call after that is a silent no-op.

### `storage` - requires `storage`

Per-plugin key/value persistence across runs.

- `storage.get(key) -> string|nil`
- `storage.set(key, value)` - `key` is capped at 128 bytes, `value` at 64 KiB;
  either limit is a hard error. Writes are buffered in memory for the run and
  only persisted by the caller once the run finishes with an `ok` status -
  a failed or timed-out run's storage writes are discarded.

### `ui` - requires `ui.dialog`

- `ui.confirm(message) -> bool` - under a dry run this always returns `true`
  without prompting anything (a dry run never actually needs confirmation,
  since nothing is written). On a real run it calls back into the host's
  confirmation channel if one was supplied, and returns `false` if not.

### `gamedata` - requires `gamedata`

- `gamedata.is_valid_item(id) -> bool` - `id` is the item's internal catalog
  id (e.g. `Wood`), matched exactly, never a display name.
- `gamedata.is_valid_pal(id) -> bool` - `id` is the pal's internal catalog id
  (e.g. `CuteFox`), matched case-insensitively (a save's `character_id` casing
  does not always match the catalog).
- `gamedata.version() -> string`
- `gamedata.catalogs() -> string[]` - the name of every top-level catalog the
  loaded game data ships, sorted. A catalog name is extension-less and
  lowercase (`pals`, `items`) - never `pals.json` or `Pals`. Catalog names are
  matched case-insensitively wherever `keys` or `get` take one below. The game
  data also loads two nested subtrees - the game's locale strings and the
  application's own interface strings - and neither is listed here.
- `gamedata.keys(catalog) -> string[]|nil` - the named catalog's top-level
  keys. `nil` if no catalog by that name exists. A catalog that exists but is
  not a JSON object answers an empty table rather than `nil` - five of the
  loaded game data's 33 top-level catalogs (`camps`, `eggs_spawners`,
  `kinship_peach`, `presets`, `skill_fruits`) are JSON arrays and hit this
  today. Unlike the catalog name - and unlike `is_valid_item` and
  `is_valid_pal`, which both fold case - a catalog's own keys are
  case-sensitive, and the two halves do not meet:
  `gamedata.is_valid_pal('cutefox')` is `true` while
  `gamedata.get('pals', 'cutefox')` is `nil`. An id that passes a validity
  check is not thereby a key you can look one up with; take the key from
  `gamedata.keys(catalog)`.
- `gamedata.get(catalog) -> any|nil`, `gamedata.get(catalog, key) -> any|nil`
  - the whole catalog, or one entry of it when `key` is given. `nil` if the
  catalog (or, with a key, the entry) does not exist - and also if the stored
  value there is JSON `null`; nothing distinguishes "absent" from "present
  and null" once it has crossed into Lua.

Every value `gamedata` hands back - from `keys` or `get` alike - is a
snapshot: a fresh value each call, and a fresh table when the value is one
(the same rule field reads follow - see below). Mutating what you get back
changes nothing in the loaded game data.

#### Examples: looping through game data

The sandbox does not provide a console `print` function. To print values from
a command, declare `log` in the manifest and use `log.info`, `log.warn`, or
`log.error`; the messages are returned with the run. These examples use
`ipairs` for the sorted arrays returned by `catalogs` and `keys`, and `pairs`
for the object tables returned by `get`.

List every available catalog:

```lua
function list_catalogs()
  log.info("Game data version: " .. gamedata.version())

  for _, catalog in ipairs(gamedata.catalogs()) do
    log.info(catalog)
  end
end
```

List the top-level keys in one catalog without loading the catalog's values:

```lua
function list_pal_ids()
  local keys = gamedata.keys("pals")
  if not keys then
    log.warn("The pals catalog is not loaded")
    return
  end

  for _, key in ipairs(keys) do
    log.info(key)
  end
end
```

Fetch and print one entry. The key must use the exact spelling returned by
`gamedata.keys`; validity checks and lookups do not use the same casing rules:

```lua
function show_first_pal()
  local keys = gamedata.keys("pals")
  if not keys or #keys == 0 then
    log.warn("The pals catalog is empty or not loaded")
    return
  end

  local pal = gamedata.get("pals", keys[1])
  for field, value in pairs(pal) do
    log.info(string.format("%s = %s", field, tostring(value)))
  end
end
```

For nested data, this bounded walker prints object fields and array entries
without turning a large catalog into one enormous log. It also avoids relying
on table key order for object data:

```lua
local function dump(value, path, depth)
  if depth > 2 or type(value) ~= "table" then
    log.info(string.format("%s = %s", path, tostring(value)))
    return
  end

  for key, child in pairs(value) do
    dump(child, path .. "." .. tostring(key), depth + 1)
  end
end

function inspect_first_item()
  local keys = gamedata.keys("items")
  if not keys or #keys == 0 then
    log.warn("The items catalog is empty or not loaded")
    return
  end

  dump(gamedata.get("items", keys[1]), "items." .. keys[1], 0)
end
```

Each call to `gamedata.get` returns a new snapshot. Changing `pal` or the
value passed to `dump` in these examples would not change the loaded game
data. A manifest for any of these commands needs at least
`"capabilities": ["gamedata", "log"]`.

**A `gamedata.get` can refuse.** Building a value as one Lua table is capped
at 150,000 JSON nodes - one per array element or object entry, counted over
the whole tree - and a fetch past that cap errors, naming what was asked for
and the count against the limit, rather than building a table nobody could
use. The cap is one rule for the whole call: a single entry is measured the
same way a whole catalog is, so a keyed fetch can refuse too. The figure in
the message is that node count over the whole tree, which is not the number
of keys `gamedata.keys` lists.

Measured against the currently loaded game data, **every catalog and every
entry fits**, so no fetch refuses today:

- `gamedata.get('breeding')` (138,704 nodes) is the largest whole catalog,
  and its largest single entry,
  `gamedata.get('breeding', 'child_to_parents_formula')` (133,988 nodes),
  fetches on its own too.
- `gamedata.get('breeding_distance')` (92,720 nodes) is the next largest
  catalog, then `gamedata.get('pals')` (51,680 nodes).

The cap leaves the largest catalog room to grow by about 40% before it would
begin refusing. It is not a budget for the whole data set: each call builds
one table, and the 33 catalogs total roughly 390,000 nodes between them, so
loading every catalog means 33 separate fetches rather than one.

### `save` - read half requires `save.read`

- `save.info() -> { world_name, save_id, player_count, guild_count, pal_count }`
- `save.players()`, `save.pals()`, `save.guilds()`, `save.bases()`,
  `save.containers()`, `save.map_objects()` - each returns a stateless Lua
  iterator over handles, for use as `for x in save.players() do ... end`.

Every handle exposes fields through `__index` (a plain field read, not a
method call - `player.name`, not `player.name()`):

| Handle | Fields |
|---|---|
| `player` | `uid`, `name`, `level`, `guild_id`, `pal_count`, `last_online` (ISO string or nil), `last_online_ts` (Unix seconds or nil), `instance_id`, `exp`, `hp`, `stomach`, `sanity`, `technology_points`, `boss_technology_points`, `effigy_possess_num`, `pal_box_id`, `otomo_container_id`, `common_container_id`, `essential_container_id`, eight table-valued fields: `technologies`, `completed_missions`, `current_missions`, `unlocked_fast_travel_points`, `collected_effigies`, `defeated_bosses` (lists of id strings) and `status_point_list`, `ext_status_point_list` (points keyed by stat name), plus `pals` (a `player.pals()` iterator factory) |
| `pal` | `instance_id`, `character_id`, `character_key`, `nickname`, `owner_uid`, `guild_id`, `base_id`, `gender`, `level`, `hp`, `max_hp`, `rank`, `exp`, `talent_hp`, `talent_shot`, `talent_defense`, `rank_hp`, `rank_attack`, `rank_defense`, `rank_craftspeed`, `is_boss`, `is_lucky`, `is_awakened`, `is_imported`, `is_predator`, `is_tower`, `is_sick`, `group_id`, `stomach`, `sanity`, `friendship_point`, `storage_id`, `storage_slot`, and four table-valued fields: `learned_skills`, `active_skills`, `passive_skills` (lists of catalog id strings) and `work_suitability` (ranks keyed by work type) |
| `guild` | `id`, `name`, `admin_uid`, `player_count`, `base_count`, `level`, `pal_count`, `chest_container_id` (a container id string, or `nil` when the guild has no chest) |
| `base` | `id`, `guild_id`, `name`, `area_range` (the radius of the base's working area, in world units), `x`, `y`, `z`. Everything but `id` reads `nil` on a base whose record in the save could not be read - the iterator hands out a handle for any entry that has an id, without checking there is anything behind it. |
| `container` | `id`, `slot_count`, `slots` (a `container.slots()` iterator factory). Nothing on this handle is assignable - see below. |
| `slot` | `index`, `item_id` (nil for an empty slot), `count` |
| `map_object` | `id`, `instance_id`, `base_id`, `guild_id`, `build_player_uid`, `hp`, `max_hp`, `kind` |

A `map_object` handle covers built structures, chests and resource nodes.
`id` and `instance_id` answer two different questions: `id` is the
`MapObjectId` asset name shared by every instance of a kind - every
`PalBoxV2` in the world reads the same `id` - while `instance_id` is the
UUID of this one object and nothing else shares it. A predicate that wants
to act on one specific object needs `instance_id`; one that wants to act on
a kind of object needs `id`. `base_id`, `guild_id` and `build_player_uid`
read `nil` when the object has none of the corresponding kind - never the
save's own zero guid - and `kind` is the concrete model type name the
object was built from. Of the eight fields, only `hp` and `build_player_uid`
are assignable; the rest are read-only.

An unresolvable field name returns `nil` rather than erroring - reading a
typo'd field looks like reading an absent one. A field that *is* real can
still raise, though, and one class of read does: every `player` field that is
not answered from the save's player summary is served out of that player's full
DTO, and building that DTO reads the player's own `.sav`. If that file cannot be
read, the field raises - whichever of the two files the field itself comes from.
That is deliberate - `nil` already means "this field has no value", and
answering `nil` for "your save could not be read" would let a plugin quietly
compute from a wrong answer.

Most of a `player`'s fields are answered from a summary the save already holds.
The ones that are not - everything past `last_online_ts` in the table above -
come from that player's full DTO, built the first time one of them is touched and
then kept for the rest of the run. Building it reads the player's own `.sav` from
disk, which is what makes those fields cost something: reading `uid`, `name`,
`level`, `guild_id`, `pal_count` or the two `last_online` fields across every
player costs nothing extra; reading `exp` does.

`pal_count` is one of those summary fields: computed once, when the save's
player summaries are built, and never rebuilt from scratch during a run.
Deleting an owned pal keeps it accurate regardless of which write removed the
pal - `pal.delete()` and `save.pals():delete_where(...)` both decrement the
owning player's cached count as part of the delete - and `base.delete()`
never touches it because a base's worker pals are guild-owned, not
player-owned, so none of them were counted against a player to begin with.
The one write that leaves it wrong is ownership changing without a matching
adjustment: `save.restore_pals()` can hand a previously ownerless pal to a
player without updating anyone's `pal_count` - see the caveat under that call
below.

The DTO draws on two files, and which one a field comes from matters for what
follows:

- **From the player's own `.sav`** - `technologies`, `technology_points`,
  `boss_technology_points`, `completed_missions`, `current_missions`,
  `unlocked_fast_travel_points`, `collected_effigies`, `defeated_bosses`,
  `effigy_possess_num`, `pal_box_id`, `otomo_container_id`, `common_container_id`,
  `essential_container_id`.
- **From that player's entry in the level save** - `instance_id`, `exp`, `hp`,
  `stomach`, `sanity`, `status_point_list`, `ext_status_point_list`.

**All twenty need the `players` capability, not just `save.read`.** None was
reachable under `save.read` before these fields existed, but not for the same
reason: the thirteen needed `raw` with a `player:<uid>` target, which `players`
already gates, while the seven needed `raw` with the `level` target, which needs
only `save.raw`.

Gating both sets the same way is a deliberate choice, and for those seven it is
not the bar they came from. `save.raw` is an escape hatch for reaching what the
typed API cannot, not a sensitivity tier - those fields required it because no
typed accessor existed, never because anyone judged them sensitive. Making you
request the most dangerous capability in the system to read a player's stomach
value would push authors to ask for raw access for benign reads and users to
grant it, which is the opposite of what that capability's warnings are for.
`save.read` plus `players` is the right bar for per-player data of either origin.

A `pal` handle's `stomach` and `sanity` are the same numbers about a different
subject, and they need only `save.read`. That is not an oversight: `players`
gates data about a person - the account behind a save entry, what they have
unlocked, where they have been - and a pal's condition is data about a creature
in the world, which `save.read` has always covered. `pal.owner_uid` and
`pal.guild_id` were reachable under `save.read` before any of these fields
existed, for the same reason.

Reading one of the eighteen without `players` raises and names the capability.
The summary-backed fields are unaffected and need only `save.read`. `ps.lua`
says which is which, in each field's own entry.

*Writing* one of those fields needs only `save.write` - rewriting a player's
data, both their level-save entry and their own `.sav`, is what the write half
has always done. So a plugin holding `save.read` and `save.write` can set
`player.exp` but cannot read it back; declare `players` too if it needs to.

### `save` - write half requires `save.write` (and therefore also `save.read`)

Adds mutating methods onto the same handles, plus a bulk `delete_where` on the
three entity iterators that support it:

- `player.delete() -> bool` - refuses (returns `false`, does not error) rather
  than deleting a guild admin.
- `pal.delete() -> bool`
- `guild.delete() -> bool` - also deletes every loaded member's player entity.
- `base.delete() -> bool` - also deletes the base's worker pals.
- `slot.clear()` - **structural**, not an in-place empty: it removes the raw
  slot entry rather than overwriting it, so every later slot in that container
  shifts down one position. This invalidates the `container.slots()` iterator
  that produced the handle, exactly like any other structural write - see the
  mutation rule below.
- `container.set_slot_count(n) -> bool` - resizes the container to hold `n`
  slots. Returns `true` when it resized, `false` when it **refused** because
  an occupied slot falls outside the new capacity - a refusal writes nothing.
  Raises a catchable error if the container id no longer resolves. Growing
  raises the capacity without creating slot entries: the raw `Slots` array is
  sparse, holding an entry only for an occupied slot, so an empty slot is
  represented by absence, the same representation `slot.clear()` produces.
  A *successful* call is **structural**, exactly like `slot.clear()` - it
  bumps the mutation epoch and invalidates every live handle and iterator, so
  reading a field off the same handle right afterward raises; re-fetch it
  instead. A refusal does not bump the epoch and leaves every handle valid.
- `save.players():delete_where(fn(player) -> bool)`,
  `save.guilds():delete_where(fn(guild) -> bool)`,
  `save.pals():delete_where(fn(pal) -> bool)`,
  `save.map_objects():delete_where(fn(map_object) -> bool)` - collects a
  snapshot of every id first, calls `fn` once per id with a handle (no save
  mutation may happen from inside the predicate - see below), then deletes
  every id the predicate returned truthy for. Returns two integers: `removed,
  unresolved`. `unresolved` counts ids the predicate selected but that the
  host itself could not resolve at apply time (e.g. an already-dangling
  reference) - a different thing from the predicate choosing to skip an id
  itself, and worth keeping as a separate count in a command's own summary
  (see the worked example).
- `save.clear_slots_where(fn(slot) -> bool) -> cleared, examined` - the slot
  counterpart to `delete_where`, and the only practical way to clear more than
  one slot in a run. Walks every container once, calls `fn` with a slot handle
  while nothing has been mutated yet, then applies every selected clear
  afterwards, grouped so each container is written once. `examined` is the
  number of slots the predicate saw, `cleared` the number it selected. It hangs
  off `save` rather than off `save.containers()` because that iterator is a
  plain function value, which Lua gives you nowhere to attach a method to.
- `save.unlock_private_chests() -> integer` - clears the ownership lock
  (`private_lock_player_uid`) on every locked private chest and item booth in
  the world, and returns the number of locks **actually cleared**; a chest
  that was already unlocked is not counted. Deliberately does **not** touch
  `PasswordLock` module state (its `password`/`player_infos` fields) - that is
  a separate access-control mechanism, and clearing it is a larger change than
  a user asking to unlock chests has consented to. It is **structural**, and
  bumps the mutation epoch, exactly like `slot.clear()` and
  `container.set_slot_count()` - but only when the count is non-zero; a run
  that clears nothing (including any dry run, which never writes) leaves every
  handle and iterator valid.
- `save.remove_orphaned_works() -> integer` - removes every `WorkSaveData`
  entry whose owning map object no longer exists, returning how many were
  removed. Structural on a non-zero result, the same way
  `save.unlock_private_chests()` is.
- `save.remove_orphaned_dynamic_items() -> integer` - removes every
  `DynamicItemSaveData` entry that no item-container slot, dropped item, item
  booth trade or damage-drop table still points at, returning how many were
  removed. Structural on a non-zero result.
- `save.repair_item_links() -> integer` - the inverse: mints a
  `DynamicItemSaveData` entry for every container slot that points at one which
  is no longer there, returning how many were minted. A slot in that state is
  dropped by the reader, so `container.slots()` never sees it and cannot fix it
  from Lua - and the next write of its container deletes it for good. Only the
  link is restored: the minted record carries default condition, not the item's
  original durability, bullets or passive skills. A slot with no record at all
  (the nil dynamic id a plain stackable item carries) is not broken and is
  never given one. Structural on a non-zero result, because a restored slot
  reappears in its container's slot list and `container.slots()` walks that
  list by position.
- `save.restore_pals() -> restored, owners_assigned` - heals and recomputes
  HP for every non-player pal in the world's `CharacterSaveParameterMap`,
  restoring sanity and fullness the same way, and gives any ownerless pal it
  finds the owner of the player container holding it - `owners_assigned`
  counts only that second part. Dimensional storage is not covered: a
  player's dimensional storage lives in a separate `_dps.sav`, outside the
  map this walks. Not structural - every entry is rewritten in place, so no
  handle or iterator is invalidated - but it does drop the `pals` snapshot,
  since that snapshot caches the `hp` and `owner_uid` this just rewrote.
  Assigning an owner does not refresh that player's `player.pal_count` - see
  the caveat under that field above.
- `save.rebuild_guild_membership() -> reassigned, unresolved` - reassigns
  every non-player pal to the guild that should own it: its owning player's
  guild, or, failing that, the guild of the base whose worker container
  holds it. A pal that resolves to neither is left exactly as it is and
  counted under `unresolved` rather than orphaned - an ownerless pal is what
  `delete_unreferenced_data`'s sweep removes next, so guessing wrong here
  would turn a membership bug into a deletion. Not structural, for the same
  reason `restore_pals` is not: a reassigned pal's `group_id` is overwritten
  in place, so no handle or iterator is invalidated - but it drops the `pals`
  snapshot too, since that snapshot caches the `group_id` this just rewrote.
- `save.delete_dps_pals(player_uid, indexes) -> integer` - empties the given
  slot indexes of one player's dimensional storage in place: it nils the
  slot's instance id and resets its parameter bag to an unused slot's shape,
  the same way the slot got there in the first place, without changing the
  storage array's length. Returns how many of the given indexes were valid.
  Requires `players`, in addition to `save.write`.

Every write method's dry-run behaviour is: validate what it can, bump an
internal count, and return without changing anything. `slot.clear()` under a
dry run is a documented no-op, which is a trap for any loop that clears until a
container is empty: the loop's exit condition never arrives and the run times
out instead. `save.clear_slots_where` has no such split - its predicate pass is
identical in both modes and only the apply phase is skipped - so prefer it over
hand-rolling the loop, and reach for `ctx.dry_run` branching only if you must.

#### Writing a handle's fields

The writable fields of a `pal`, `player`, `guild`, `base` or `slot` handle are
written by assigning to them, not by calling a setter:

```lua
pal.level = 60
pal.talent_hp = 100
pal.nickname = "Sparky"

player.level = 50
player.technology_points = 200
player.name = "Ada"

guild.name = "The Guild"
guild.level = 12

base.name = "Main Camp"
base.area_range = 3500

slot.count = 5
slot.item_id = "Wood"
```

An out-of-range value raises rather than being clamped, and the message names
the field. Assigning a field that does not exist raises too, so a typo is an
error rather than a silent no-op. Not every readable field is writable -
identity fields (a pal's `instance_id`, `owner_uid`, `guild_id`, `base_id`; a
player's `uid`; a base's `id` and `guild_id`), derived ones (`player.pal_count`,
`guild.player_count`) and fields the game itself recomputes whenever the pal is
saved (`pal.hp`, `pal.stomach`, ...) are read-only, and assigning one raises
saying so. A base's `x`, `y` and `z` are read-only for a blunter reason:
nothing in this app writes a base's position at all, so there is no write path
to offer - and moving a base is not merely a missing setter, since its placed
structures and working pals carry their own coordinates that nothing relates
back to the base's. The authority on which is which is `ps.lua`: a
type-annotation file generated from the same host API definition these docs
describe, in which every read-only field says so in its own entry. It says so in
prose only: LuaLS has no read-only field modifier, so an assignment to one
type-checks like any other and is refused only once the command runs. The file
is written into the plugin's workspace only where the editor's full tier runs,
since it exists for that tier's language server to read - on the baseline tier
there is not even that entry to read, and the runtime error on a refused
assignment is all there is.

Assignment is non-structural: every live handle and iterator stays valid, and a
read straight afterwards sees the new value. That holds for a player too - a
player write deliberately leaves the player's own item containers out of what it
writes back, so nothing a `container` or `slot` handle points at can move under
it. A guild write does the same with the guild's bases and its shared chest, and
a base write with the base's storage containers: the save's own writers would
otherwise walk each of those into a container rewrite that no handle or iterator
could see coming. A `slot` write is non-structural for a blunter reason: it
overwrites that one raw slot entry in place and touches no other slot, so a
`container.slots()` iterator stays walkable across it - unlike `slot.clear()`,
which removes the entry and does not.

Some fields are refused not because the value is wrong but because the change is
**structural** - it adds or removes an entry, which invalidates every live
handle and iterator. Those stay calls, and the refusal names the call to use:

- `container.slot_count` is read-only; resizing is `container.set_slot_count(n)`.
  Nothing at all on a `container` handle can be assigned.
- `slot.item_id` cannot be assigned `"None"`: that is the one value the save
  reads as "delete this slot". Use `slot.clear()`.
- `slot.count` cannot be assigned zero or less, for the same reason - a slot
  holding none of its item is an empty slot.
- `slot.index` is read-only: moving a slot means removing and re-adding it.

`slot.item_id` also refuses `nil` and `""`, but not because either is
structural - neither removes anything. Both read back as an empty slot without
emptying one: the entry would still be there, holding an item with no id. They
are refused because emptying a slot is what they mean, and `slot.clear()` is
what does it.

`slot.item_id` must also name an item the loaded game data knows. The match is
case-insensitive, because save ids and the catalog do not agree on casing, and
the id reaches the save exactly as you wrote it. If no catalog is loaded the
check is skipped rather than refusing everything - an unavailable catalog is not
evidence that an id is wrong.

Finally, `slot.item_id` is refused on a slot carrying a per-item record - a
weapon's durability and remaining rounds, an egg's pal, armour's condition. That
record names its own item and nothing here can rewrite it, so re-pointing only
the slot would leave the two disagreeing. A `slot.count` write, on the other
hand, keeps the record exactly as it was: the record is carried across the write
untouched, not rebuilt and not dropped.

A few values are refused rather than written because the save itself reads them
as "leave this alone", so the assignment would quietly do nothing: an empty
`guild.name` or `base.name`, and a `guild.level` of zero. Assigning either
writable `base` field is refused outright on a base whose record could not be
read - the same base whose `name`, `area_range`, `x`, `y` and `z` all read
`nil` - since there would be nothing for the write to land in.

**Under a dry run** an assignment is validated and counted like the write
methods above, but it does not simply return - the new value goes into the
run's own cache for that handle, so every later read in that same run sees it,
which is what lets a preview compute from values it has itself assigned. Nothing
reaches the save, and the cache is discarded when the run ends. A `slot`
assignment behaves the same way from the outside, though it gets there
differently: on a real run it lands on the save at the point of assignment
rather than being held and flushed later, so the read afterwards is a read of
the save.

One asymmetry to know about, which predates field assignment: **a dry run never
invalidates handles**, because no structural operation performs its mutation
under one. So a dry run can call `slot.clear()` and then keep reading that slot,
where a real run would raise. A previewed clear does at least drop whatever the
same run had previewed assigning to that slot, so the two do not contradict each
other - the read falls back to what the save holds.

**Reads are snapshots, not live views.** A field read hands back a copy - for a
table field, a fresh table each time - so mutating what you read changes
nothing. Write the whole value back:

```lua
-- mutates a copy; does nothing
table.insert(pal.active_skills, "EPalWazaID::FireBall")

-- correct
local skills = pal.active_skills
table.insert(skills, "EPalWazaID::FireBall")
pal.active_skills = skills
```

The three skill fields are checked entry by entry against the game's own skill
catalogs, so their ids have to be spelled exactly as the catalog spells them -
`"EPalWazaID::FireBall"`, not `"FireBall"` and not `"fireball"` - and the
refusal names the entry it rejected. `work_suitability` is not catalog-backed:
its keys are checked against a fixed set of work types the host knows, and a
key outside that set is refused with the whole accepted set listed for you.

A player's two stat-point maps (`status_point_list`, `ext_status_point_list`)
work the same way, and their key sets are not identical: `capture_rate` is a
base stat with no extended-stat row. A key outside either set is refused rather
than dropped - writing the save itself would drop it silently.

Those two maps are a genuine replacement, and the host has to work for it: the
save's own writer *merges*, so a key left out of the assigned table would keep
whatever it already held. Every key is therefore written, with the ones you left
out set to zero - the only way the save can say "no points spent", since a stat
row cannot be removed once it exists. A stat the save has never carried and that
you leave out stays absent and reads back `nil`, so assigning `{}` clears every
stat that has a row and leaves the rest alone. The read agrees with that before
and after the change is written, which is the point.

Three of a player's fields refuse a value that would not read back as what was
written. `player.name` refuses an empty string and refuses the exact
placeholder the save uses for a nameless player, because writing either one
makes the name read back as a generated placeholder instead. `player.stomach`
and `player.sanity` are stored as 32-bit floats, so a value outside that range
is refused rather than written as an infinity.

A player's `technologies`, `completed_missions` and `current_missions` are not
checked against anything: no part of the save-writing path compares those names
to the game's own lists, so any string is accepted and stored as given.

`player.collected_effigies` moves `player.effigy_possess_num` as a side effect,
by the number of keys newly collected minus the number un-collected, floored at
zero. `effigy_possess_num` counts *unspent* effigies rather than collected ones,
so the two are not a running total of each other: replacing a 58-key set with a
2-key one takes a count of 3 down to 0, not to -53.

### `raw` - requires `save.raw`

Direct GVAS tree access, available to any plugin that declares `save.raw`.
Per-player targets also require `players`. Writes here bypass schema
validation and can produce a save the game cannot load - see the capability
notes above before using it.

```lua
raw.get(target, path)              -- read one scalar; errors if path does not resolve
raw.exists(target, path) -> bool   -- true when path resolves to anything at all
raw.kind(target, path) -> string|nil  -- "scalar"|"struct"|"map"|"array"|"entry"|"opaque", or nil
raw.set(target, path, value)       -- write one scalar at that path
raw.delete(target, path) -> bool   -- remove a key/element; false (not an error) if absent
raw.len(target, path)              -- element count of a map/array; errors if path does not resolve
raw.visit(target, path, fn)        -- host-driven depth-first walk; fn(node) returns "keep"|"remove"|"stop"
```

`target` is one of:

- `"level"` - the level file's GVAS root.
- `"player:<uid>"` - one player's own `.sav` tree. Requires `players`.
- `"player_dps:<uid>"` - that player's `_dps.sav` tree. Requires `players`.

`path` is a dotted/indexed address:
`worldSaveData.CharacterSaveParameterMap[3].value.RawData.SaveParameter.IsPlayer`
- a segment is a property key, or `[n]` for a map/array index.

**`[n]` also steps into a scalar array's own elements**, not only into an
array of structs. An array whose elements are themselves scalars - a `Name`,
`Str` or `Enum` array, an array of integers of any width, a `Float` or
`Double` array, a `Bool` array, or a `Byte`/`Label` array - has each element
individually addressable by index, the same way `SaveParameterArray[3]`
addresses one struct element of that array. `raw.get`, `raw.set`,
`raw.delete`, `raw.len` and `raw.kind` all reach an element this way, and a
`raw.visit` walk descends into one the same way it descends into a struct
array, handing the callback one node per element with its own `path`. `raw.kind`
reports an individual element as `"scalar"` and the array itself as
`"array"`, exactly as it does for an array of structs. **`raw.set` writes one
element at a time and can never write a whole array in one call** - the path
has to name an element, not the array, so replacing an array's contents means
setting each element (or deleting and re-adding elements) one at a time
rather than assigning a new array wholesale.

Error discipline: `raw.get` and `raw.len` **error** when `path` does not
resolve to any node at all (a typo'd segment or an out-of-range index) - a
literal path string is exactly the kind of typo that needs to fail loudly at
the point of use. `raw.exists` and `raw.kind` are the deliberate probes for
"is anything here" and "what shape is it", and never error on an unresolved
path - they answer `false`/`nil`. `raw.delete` returns `false` (not an error)
when nothing was there; scripts rely on that as a meaningful outcome, not an
error case.

`raw.visit`'s callback receives one table per visited node:

| Field | Meaning |
|---|---|
| `node.key` | The node's own key/field name, or `nil` at the root. |
| `node.value` | The node's scalar value, or `nil` if it is not a scalar (a struct/map/array/opaque node). |
| `node.path` | A ready-made, re-parseable path string for this node, usable directly with `raw.get`/`raw.set`/`raw.delete` - or `nil` when the node cannot be faithfully addressed (an unfaithful path would be worse than none). |
| `node.index` | The node's index within its parent array/map, or `nil`. |
| `node.depth` | Depth from the walk's starting path. |
| `node.kind` | `"scalar"`, `"struct"`, `"map"`, `"array"`, `"entry"`, or `"opaque"`. |

The callback returns one of `"keep"` (default - anything other than `"remove"`
or `"stop"` is treated as `"keep"`), `"remove"`, or `"stop"` (stop the walk
immediately). `raw.visit` returns
`{ visited, removed, stopped, removal_errors }`. Under a dry run, a
`"remove"` action is applied to the traversal (so counts match a real run
exactly) but never actually queued for writing.

Nested `raw.visit` calls, and calling `raw.visit`/`delete_where` from inside
another one's callback, are refused with an error rather than silently
reentering.

