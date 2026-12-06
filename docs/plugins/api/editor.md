# The plugin editor

> Part of the [plugin API reference](README.md) — the complete runtime
> reference for PalStudio plugin authors. New to plugins? Start with the
> [plugin guide](../README.md).

# The plugin editor

The plugins page is master-detail: selecting a plugin from the list opens its
detail pane, which has a Run tab and, for a user-installed plugin only, a Code
tab that opens the editor - a bundled plugin's pane has no Code tab (see
"Bundled plugins are read-only" below). "New plugin" prompts for a name,
derives an id from it (lowercased, runs of non-alphanumeric characters
collapsed to a single `-`, leading/trailing `-` trimmed, and cut to the 64
characters a manifest id may hold, trimming a `-` the cut lands on), creates
the plugin with a one-command Lua scaffold and `log` as its only capability,
and opens its detail pane on the Code tab directly. The same header actions
also allow exporting any plugin as a `.zip` and cloning a plugin into a new
user plugin (including a bundled plugin) with a new id/name.

### Files, the manifest tab, and canonical storage

The editor shows one tab per file: `manifest.json` first, then every entry in
`sources`, alphabetically. The `manifest.json` tab is not the row's raw
stored text - it is the parsed manifest re-serialised as indented JSON for
editing, and on save it is parsed again and stored back through Rust's own
`serde_json` serialisation (compact, key order fixed by the struct
definition), not as whatever text was typed. Saving a `.lua` tab writes that
file's text into the plugin's `sources` map unchanged.

A manifest whose `id` does not match the plugin it is being saved into is
refused. The id keys the row, its storage, and its capability grant, so a
manifest declaring a different one would leave a running command's
`ctx.plugin_id` disagreeing with everything the host looks up by it.

A refused save - a manifest that will not parse, one that asks for a
capability its origin may not have, a mismatched id, or a bundled plugin -
answers under `save_plugin_source` with an `error` string rather than as a
transport-level error, and creating a plugin answers under `create_plugin`
the same way. The editor keeps the unsaved buffer and shows the message as a
toast; nothing is lost and no other tab is disturbed.

### Adding and deleting source files

The editor is not limited to editing files a plugin already has - it can add
a new `.lua` source and delete an existing one, which is how a multi-file
plugin using `require` grows past its `entry` file. A new file's path must be
relative, use forward slashes only, and end in `.lua`; the editor checks this
as the name is typed, but that check is convenience, not the boundary - the
same validation runs again on the server for every add, regardless of what
the client sent, and rejects an absolute path, a `..` or `.` segment, a
backslash, a drive-letter prefix, and similar attempts to write outside the
plugin's own source map. `manifest.json` cannot be deleted, and neither can
whichever file the manifest currently names as `entry`.

### Syntax and manifest checks

Every edit (debounced) is checked: a `.lua` tab is parsed - not run - with
`luaL_loadbufferx`, the exact same call the runtime uses to load a script
before invoking a command, so a syntax error the editor flags is a syntax
error a real run would also hit. This holds on every deployment, because
desktop, the standalone server, and the web build all dispatch
`CheckPluginSyntax` (and every other plugin message) through the same
`ps-app` handler table - desktop embeds `ps-server` directly, and `ps-web`
imports the identical `dispatch` function `ps-server` uses. The
`manifest.json` tab is checked by parsing it as a manifest under the plugin's
real origin (bundled manifests are judged more permissively than user ones),
using the same `Manifest::parse` the install and save paths use.

### Two tiers: baseline and full

The editor's checks and assists come in two tiers.

The **baseline** tier works on every deployment the editor runs on - desktop,
a self-hosted Docker deployment, and the web build alike. It is the syntax
check described above, plus the completion, hover, and signature help
described next, all generated from the host API definition and filtered by
the plugin's granted capabilities.

The **full** tier adds `lua-language-server` on top of the baseline, and only
where that binary can run: desktop and a self-hosted Docker deployment. It
adds type inference, go-to-definition, find-references, rename, and
diagnostics beyond what a syntax-only parse can report. It is not available
in the web build - a language server is a native process a browser has
nowhere to run - so the web editor never attempts it and shows a visible,
non-blocking notice explaining why, while continuing to work on the baseline
tier. See below for how the full tier is acquired and what happens when it
is not available.

### Completions, hover and signature help

Typing in a `.lua` tab offers completion, hover, and signature help for the
host API's **global tables and their members** - the globals themselves, and
what follows the dot on `save.`, `log.`, `ui.`, and the rest - generated from
the same `ApiDefinition` the Rust host builds from its own function
registrations, not maintained separately. Each entry is filtered against the
plugin's granted capabilities: a global or function gated on a capability the
plugin was not granted is left out of every list, exactly as if it did not
exist. This grant is the plugin's **stored** `granted_capabilities`, fetched
when the editor opens - editing the manifest's `capabilities` array does not
change what the editor offers until the manifest is saved and the plugin is
reopened.

Completions stop at the global tables. A value held in a variable gets none:
inside `for p in save.players() do`, typing `p.` offers nothing, because
knowing that `p` holds a player handle means inferring the type of an
expression, and the editor does no type inference. Handle types - player,
pal, guild, container - are exactly where that shows: they are fully
described in the `ApiDefinition` and rendered in the `---@meta` output
(`ps.lua`, written into the workspace alongside your sources when the full
tier starts), so `lua-language-server` reading that file does offer their
fields, but the editor's own completion lists only ever start from a global
name.

**`delete_where` is not offered as a completion, on any plugin, regardless of
capability.** It is not a gap in the capability filter - it is a gap in what
the API definition describes at all. `save.players()`, `save.pals()`,
`save.guilds()` and `save.map_objects()` each return a plain Lua function
value, and `delete_where` is installed on that function's own `__index`
metatable, not on any global table or handle the generator walks. Nothing
built from `ApiDefinition` - the editor's completions included - knows it
exists. This is a known gap, not a broken install: code that calls
`save.players():delete_where(...)` is correct Lua and runs exactly as
documented above; the editor simply has nothing to suggest for it.

For the same reason, the generated LuaLS stub (`ps.lua`) offers no signature
for `delete_where` either: `save.pals()` and its siblings are declared to
LuaLS as a bare `fun(): pal|nil`, so that the `for p in save.pals() do` idiom
infers `p`'s type correctly - a function type carries no methods for LuaLS to
attach `delete_where` to. Describing it as a method of the `pal`, `player`,
`guild` or `map_object` handle would be wrong too: those handles describe the
element the iterator yields, not the iterator itself, and `delete_where` is
called on the iterator. There is nowhere in `ApiDefinition` to put a
signature that would not misdescribe the call. The return arity documented
above (`removed, unresolved`) is deliberately the only description this call
gets.

### The command/function agreement warning

The editor cross-checks the manifest's `commands` array against the entry
file's top-level function definitions and warns both ways: a command with no
matching function ("will fail"), and a function with no matching command
("nothing can run it"). This mirrors what the runtime actually does when a
command runs - it looks the command id up as a Lua *global* with
`lua_getglobal` - so the check only recognises a definition that lands in a
global of that exact name: `function name() ... end` at the start of a line,
or `name = function() ... end`, both counted even inside a long-bracket
string (the check is a line scan, not a parse, so it errs toward warning
rather than missing something). A `local function run()`, `function
M.run()`, or `function M:run()` binds no global the runtime's
`lua_getglobal` lookup - or this check - can see, so none of those satisfy a
command of the same name; the editor will warn "no global function of that
name" even though the code parses and the name reads correctly to a person.

### The language server: download on first use, and graceful degradation

On desktop and Docker, `lua-language-server` is downloaded on first use
rather than shipped inside the application - the editor opens on the
baseline tier immediately and upgrades to the full tier once the binary is
in place. The download is a pinned release (about 4.5 MB, platform-specific)
verified against a pinned SHA-256 digest before anything from it is
installed; a checksum that does not match leaves nothing on disk, rather
than installing an unverified binary. Once installed for a given version, it
is reused on every later launch - nothing is re-downloaded unless the pinned
version changes.

Anything that keeps the full tier from being available or running -
the platform has no pinned release, the download or verification failed, the
server has not finished starting yet, or a running server dies mid-session -
is a **degradation**, not a failure the editor surfaces as broken: the editor
falls back to the baseline tier automatically, a non-blocking notice explains
why, and typing, saving, and running a plugin all keep working. The editor
also keeps checking in the background and upgrades itself back to the full
tier on its own if the language server later becomes available, with no
action needed from the plugin author.

### Running a draft

The run panel below the editor runs the command as currently written,
including unsaved changes, without saving anything: the draft's sources and
manifest text go straight into the run request and are never written to the
plugin's row. Its capability grant, though, is **not** whatever the edited
manifest's `capabilities` array asks for - it is always the plugin's stored
`granted_capabilities`, intersected against whichever manifest capability
list actually governs the run (the draft's if one is supplied). Both the
panel's normal run and the editor's draft run pass through one function that
computes the grant this same way, so a draft cannot reach a capability the
plugin was never granted just by asking for it in the edited manifest.
Draft runs also skip the "plugin must be enabled" check the panel's normal
run enforces, so a disabled plugin's draft still runs from the editor.

A command the manifest marks `destructive` runs the same two-step way it does
in the plugin panel, and the editor's Dry run checkbox cannot turn that off:
the first press always runs a dry run, and only a second, explicit Apply
against the projected counts writes anything to the loaded save. Apply
re-runs the exact draft the preview ran, not whatever the buffers hold by
then, so editing the code after a preview and pressing Apply cannot smuggle
different code past the preview - it applies what you saw, and a fresh
preview is needed for the new text.

### Bundled plugins are read-only

The editor's Save button is disabled whenever the opened plugin is bundled,
and the save handler refuses the write server-side too, for the same reason:
every bundled plugin's manifest and sources are overwritten from the
compiled-in copy on every application startup, so an edit made through the
editor would simply vanish the next time the app launched. Only a plugin's
`enabled` flag and its granted capabilities survive that startup reseed.

The draft runner is disabled for a bundled plugin as well, and the draft
handler refuses it server-side too - this one is a privilege boundary rather
than a durability one. A draft run executes sources supplied by the caller
under the row's stored grant, and a bundled row's grant may include
`save.raw`, which exists only so that code compiled into the application can
use it. Running an edited script against that grant would hand raw save
access to code that was never shipped in the binary, so a bundled row's
draft is refused outright rather than run with a reduced grant. A bundled
plugin's detail pane has no Code tab at all, so none of this is reachable
from the plugins page's own navigation; the refusals above still hold in the
editor and its host handlers regardless. Its commands run normally from the
plugin panel's Run tab, from the sources the application shipped.
