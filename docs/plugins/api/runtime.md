# The API definition

> Part of the [plugin API reference](README.md) — the complete runtime
> reference for PalStudio plugin authors. New to plugins? Start with the
> [plugin guide](../README.md).

# The API definition

Every global table, its functions, and every handle and its fields also
exist as data, not just as prose. `ps_plugin::host::api_def::api_definition()`
returns an `ApiDefinition` built from the same Rust source that registers
these functions with Lua - not maintained separately from it - describing
every global table, every function's parameters, return type, and doc string,
every handle type and its fields, and the capability each one requires. It
serialises to JSON, adjacently tagged so a consumer can discriminate on a
single `kind` field per type variant (a type's own key on the wire is named
`type`). The same definition can also be rendered as a `---@meta` file
(`ps_plugin::host::api_meta::lua_meta`) in the annotation format
`lua-language-server` reads, for anyone who wants type information for the
host API in their own Lua tooling.

The reason to trust either output is a test, not a promise: it installs every
host global into a real Lua state with every capability granted, asks Lua
itself what it can see, and compares that against the definition in both
directions - everything Lua exposes is described, and everything described
actually exists in Lua. A drift between the two fails that test, not a
review.

Handle fields get a further check: every field this document lists under a
handle is probed against a live handle from a real save fixture and confirmed
to resolve without error, with a value whose Lua type matches what's
described. That check only runs one way, though. It cannot also prove the
reverse - that nothing a handle answers goes undescribed - because a handle's
fields are dispatched through an `__index` function rather than a plain
table, with no `__pairs` to enumerate them, so Lua has no way to ask a handle
what it holds, only to ask about one name at a time. An unrecognised field
name comes back as plain `nil`, indistinguishable from a legitimately-nilable
field that just happens to be absent on this instance - so a phantom field
only gets caught here if the description also claims it is never nil. In
short: a field listed under a handle above is proven to exist with the type
stated; a name not listed there is not thereby proven absent.

## The mutation-during-iteration rule

A **handle** (returned by `save.players()`, `player.pals()`,
`save.containers()`, etc.) carries the mutation epoch that was current when it
was created. Every structural change - anything that adds or removes an
entity, including `slot.clear()` - bumps that epoch. A handle whose epoch no
longer matches the run's current epoch is refused on its next field read or
method call with:

> this handle was invalidated by a change made during iteration; use a bulk
> form such as `delete_where`

This is why `for p in save.players() do if should_delete(p) then p.delete()
end end` is unsafe in general (deleting one player invalidates every handle
still live from that same iterator, including the one just used) and why the
bulk forms exist: `delete_where` does its own predicate pass first - no
mutation happens until every id has been decided - then applies the deletions
in a single pass afterward, once no live handle from the original iterator is
still in use. `save.clear_slots_where` does the same for item slots.

Restarting the walk after each single write is the shape to avoid, even though
it is the only one the per-handle methods alone permit. It is quadratic in
matches, and for slots it is worse than that: every `slot.clear()` also drops
the world's container index, so each restart pays to rebuild that index across
the whole save. On a large world it does not finish. If you find yourself
writing one, the bulk form you need is missing - say so rather than working
around it.

**`raw` writes trip this too, and across scope boundaries.** `raw.delete`
bumps the same `mutation_epoch` on a real (non-dry) run, but only when it
actually removes something; a removing `raw.visit` bumps it the same way,
once, after the walk finishes if it removed at least one node. `raw.set` does
not bump it - overwriting a scalar in place moves nothing, so handles and
iterators stay valid. The epoch itself is a single counter for the whole run,
not scoped to whichever `target` the raw call touched, so a `raw.delete`
against `player:<uid>` invalidates every live handle and iterator for the rest
of that run - including a `save.players()` iterator still walking the level
file, even though the two touch entirely different files. Concretely, this
shape does not work:

```lua
for player in save.players() do
  raw.delete("player:" .. player.uid, "SaveData.SomeArray")
end
```

It raises on the second iteration: the first `raw.delete` removes something
and bumps the epoch, and the next call into the `save.players()` iterator sees
its captured epoch no longer matches. The fix is the same two-pass shape
`delete_where` uses internally - finish reading everything first, then issue
the raw writes from a plain table with no live handle held across them:

```lua
local uids = {}
for player in save.players() do uids[#uids + 1] = player.uid end
for _, uid in ipairs(uids) do
  raw.delete("player:" .. uid, "SaveData.SomeArray")
end
```

`fix_missions` in the bundled `pst.reset` plugin uses exactly this shape -
see below.

Collecting first is worth reaching for even where nothing is invalidated and
the loop would run correctly: assigning a `pal` field drops the host's pal
snapshot, and the next step of a live `save.pals()` iterator rebuilds that
snapshot from every pal in the save, so a walk that assigns as it goes rebuilds
it once per pal where the two-pass shape rebuilds it not at all.

## Sandbox limits and terminating statuses

| Limit | Default | |
|---|---|---|
| Wall clock | 120,000 ms | Checked via a Lua instruction-count hook (every 10,000 VM instructions) against a wall-clock deadline sampled at the start of the run. Sized for the largest real worlds (a public server with thousands of players holds enough containers that a whole-world command legitimately runs for minutes), not for typical ones. |
| Memory ceiling | 256 MiB | Enforced by the sandbox's own allocator; an allocation that would exceed it fails Lua's allocation instead of succeeding. |

A run ends with one of these statuses:

| Status | Wire value | Meaning |
|---|---|---|
| Ok | `"ok"` | The command function returned (or fell off the end without returning). |
| Timeout | `"timeout"` | The wall-clock limit was reached. |
| Cancelled | `"cancelled"` | The run was cancelled. **Not reachable in v1** - the `Cancel` registry and `cancel_plugin_run` message exist and are tested, but no client ever holds a run's id while it is still in flight (it first appears in the terminal result frame), so nothing can ever actually name a run to cancel. The panel shows the control disabled with an explanation instead of pretending it works. |
| MemoryExceeded | `"memory_exceeded"` | The memory ceiling was hit. |
| Error | `"error"` | A script error (a Lua error, a manifest/argument problem, or a host function refusing). The wire frame's `message` field carries the text. |

**Every limit above is enforced for ordinary Lua execution. Pattern-matching
backtracking is a documented exception.** `string.match`, `string.gmatch`,
`string.gsub`, and `string.find` with a backtracking pattern run entirely in C:
no Lua VM instruction retires and no Lua call is made while backtracking runs,
so the wall-clock hook cannot interrupt it. A pathological pattern can
therefore consume unbounded CPU with no way for the host to stop it. This is
accepted for v1 (every plugin today is first-party or one the user
deliberately chose to install) and is a **hard gate before any plugin
repository ships** - see spec §20.3.

The sandbox opens exactly six Lua libraries: the base library, `coroutine`,
`math`, `string`, `table`, and `utf8`. `io`, `os`, `package`, and `debug` are
never opened. `load`, `loadfile`, `dofile`, and `xpcall` are removed even
though the base library installs them (`xpcall`'s message handler runs with
interrupt hooks disabled, so neither the deadline nor cancellation could ever
reach a handler that hangs). `pcall` stays and is safe to use. Precompiled Lua
bytecode is refused at load - only text source is accepted. A script's
`setmetatable` calls are routed through a wrapper that strips any `__gc` key
before applying the metatable, since Lua's own garbage collector disables
hooks around finalisers and a `__gc` handler is therefore also outside the
timeout's reach.

A command's return value becomes the run's result: returning a plain string
sets the run's `summary` with no structured `result`; returning a table
converts the whole table to JSON as `result`, and additionally lifts a
top-level string `summary` field and a top-level object `counts` field (each
value coerced to an integer) up onto the outcome directly, alongside whatever
else the table contained. Returning nothing is a successful run with neither.
A table deeper than 32 levels or wider than 150,000 total nodes fails the
conversion - the run still succeeds, but with no `result`.

Under a dry run specifically, every mutating host function (`raw.set`,
`pal.delete`, `players():delete_where()`, ...) also bumps its own count key
(for example `"guilds.delete_where"`) the moment it runs, independently of
whatever the script itself returns. Assigning a handle field does the same,
under the handle's name followed by the field name - `pal.level = 60` bumps
`"pal.level"`, `guild.name = "x"` bumps `"guild.name"` - once per assignment
the host accepts, so a refused assignment contributes nothing and assigning the
same field twice counts twice.

The outcome's final `counts` map is the union of those host-bumped keys and
the script's own returned `counts` table - so a dry-run caller can see keys
the script never set itself (see the worked example below, where a live run
showed both `guilds` and `guilds.delete_where` in the same `counts` map). A
real (non-dry) run never gets these host-bumped keys - mutating functions
report what they did through their own return values instead, so a real run's
`counts` reflects only what the script itself put there.

## Multi-file plugins and `require`

A plugin's sources are not limited to the single file named by `entry`. Any
other file in `sources` is pulled in only when something calls `require` for
it - nothing scans the source map and runs every file it finds.

`require` is implemented by the host itself, not by Lua's own `package`
library - that library is one of the ones never opened (see the sandbox
limits below), so there is no `loadlib`, no C searcher, and no filesystem
`package.path`/`package.cpath` for a script to point anywhere. `load`,
`loadfile`, and `dofile` stay `nil` as well. `require` is the only way to pull
in another file, and it resolves exclusively against the plugin's own
`sources` - there is no way to reach another plugin's files, the filesystem,
or a Lua library installed on the machine running the host.

A module name maps dots to path segments and always resolves to a `.lua` key:
`require('lib.util')` looks up the source stored at `lib/util.lua`;
`require('util')` looks up `util.lua`. The name does not need to be a valid
Lua identifier, but the key it maps to has to exist, case-sensitively, in the
plugin's `sources`, or the call errors.

A module runs at most once per command run: the first `require` for a name
loads and executes that file's top level and caches whatever it returns.
Every later `require` for the same name in the same run returns the cached
value without executing the file again. A module whose top level returns
nothing caches as `true` rather than `nil`, so a later `require` for it does
not look uncached. A module that ends up requiring itself, directly or
through a chain of other requires, while its own top level is still running
is refused with a "circular require" error rather than recursing forever.

