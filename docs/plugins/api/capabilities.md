# Capabilities

> Part of the [plugin API reference](README.md) — the complete runtime
> reference for PalStudio plugin authors. New to plugins? Start with the
> [plugin guide](../README.md).

# Capabilities

A capability that is not both declared in the manifest *and* granted at run
time installs no global at all - a script that references it fails with "field
X is nil" at the point of use, not with a capability error. This is
deliberate: the set of installed globals is exactly the set of things the
script is actually allowed to touch.

| Capability | Wire name | Installs |
|---|---|---|
| Save read | `save.read` | The `save` global's read half: `save.info()`, `save.players()`, `save.pals()`, `save.guilds()`, `save.bases()`, `save.containers()`, and every handle field read - except the `player` fields that are not answered from the save's player summary, which need `players` as well (see below). |
| Save write | `save.write` | The `save` global's write half: `delete_where` on the player/guild/pal iterators, `save.clear_slots_where()`, every handle's mutating methods (`player.delete()`, `pal.delete()`, `slot.clear()`, ...), and assignment to a `pal`, `player`, `guild`, `base` or `slot` handle's writable fields. Requires `save.read` to also be declared - the manifest is refused otherwise. |
| Save raw | `save.raw` | The `raw` global (`raw.get`/`exists`/`kind`/`set`/`delete`/`len`/`visit`). **Bundled plugins only in v1** - see below. |
| Players | `players` | Installs nothing of its own. Gates two things: the `player:<uid>` and `player_dps:<uid>` raw targets - `raw.get`/`raw.set`/etc. against a per-player scope refuse with an error unless this is also granted, and `raw` itself still needs `save.raw` - and reading any `player` handle field that is not answered from the save's own player summary. It is not a blanket gate on everything about a player: a player's entry in the level save (their `Exp`, `Level`, `FullStomach` and stat lists) is also reachable through the `level` raw target, which needs `save.raw` but not this. |
| Game data | `gamedata` | The `gamedata` global (`gamedata.is_valid_item()`, `gamedata.is_valid_pal()`, `gamedata.version()`, `gamedata.catalogs()`, `gamedata.keys()`, `gamedata.get()`). |
| UI dialog | `ui.dialog` | The `ui` global (`ui.confirm()`). |
| Storage | `storage` | The `storage` global (`storage.get()`, `storage.set()`). |
| Log | `log` | The `log` global (`log.info()`, `log.warn()`, `log.error()`). |

### Capability cheat sheet

Use this to decide what a plugin needs:

- `save.read` for reading save data and iterating players, pals, guilds, and bases.
- `save.write` when the command edits the save.
- `players` for player-scoped data that is not covered by the summary read path.
- `gamedata` for catalog lookups and validation.
- `storage` for small persistent plugin data.
- `ui.dialog` for user confirmation dialogs.
- `log` for returning debug and status messages.
- `save.raw` only for rare cases where the typed API is not enough.

`progress` and `ctx` are installed unconditionally for every run - reporting
progress and reading run metadata cannot leak anything, so neither needs a
capability.

A capability also has to appear in the manifest's own `capabilities` array to
take effect: `run_plugin_command`'s `granted` list is intersected against the
manifest's declared capabilities before installation, so a caller cannot grant
a plugin more than it declared it wants.

### `save.raw` is powerful, and the risk is yours to accept

Any plugin may declare `save.raw`. Read this before you do.

Every other capability writes through a typed model that validates what it is
given. `save.write` can make changes you did not want, but the result is always
a structurally valid save. **`raw.set` and `raw.delete` write untyped values at
arbitrary paths with no schema behind them, so a mistake can produce a save the
game refuses to load.** There is no undo inside a plugin run.

Three things follow from that:

- **A plugin only gets `save.raw` if you grant it.** The capability is declared
  in the manifest and granted at install time; the grant is where you decide
  whether you trust this code with unvalidated write access.
- **Back up the save before running a `save.raw` plugin you did not write.**
  Especially one from someone else.
- **Prefer the typed API where it can do the job.** `save.players()`,
  `save.pals()`, `save.containers()` and friends validate their writes and keep
  handles coherent. Reach for `raw` when the typed API genuinely cannot reach
  what you need - not as a shortcut around learning it.

Raw access is the main road for porting PalworldSaveTools' own functions, most
of which read and write the level tree directly rather than through a typed
model. That is why it is available rather than withheld.

If you publish a plugin that declares `save.raw`, say so plainly in its
description. Someone installing it is being asked to trust you with their save
file.

