---
name: palstudio-plugins
description: Write, review or change PalStudio Lua plugins and the plugin host — plugin format (.lua or .zip with manifest.json), commands and params, capabilities and what each unlocks, sandbox limits, bundled pst.* plugins, the in-app editor with Monaco + lua-language-server, where plugins run (server or wasm worker), storage, and the doc-pinned API reference.
---

# Lua plugins

User docs: `docs/plugins/README.md` (authoring guide) and
`docs/plugins/api/` (`manifest.md`, `capabilities.md`, `host-api.md`,
`runtime.md`, `examples.md`, `editor.md`). **The API reference is
test-pinned**: `modules/ps-plugin/tests/docs_plugin_api_md.rs` runs every Lua
sample in those files and checks counts against the host. If you change host
behaviour, update the docs in the same change, then run
`cargo test -p ps-plugin`.

## Format

- **`.lua` file:** must define `function main()`. It gets no capabilities.
- **`.zip`:** `manifest.json` + Lua files (+ optional custom layout). The
  manifest has `id`, `api_version` (1), `name`, `version`, `author`,
  `license`, `entry` (e.g. `main.lua`), `capabilities[]` and `commands[]`.
  Each command has `id`, `title`, `description`, `destructive` and `params[]`
  (`{id, type: int|string|…, label, default, min, max}`). **Each command
  `id` must match a top-level Lua function of the same name.**
- Example to copy: `modules/ps-app/src/bundled/pst.tools/manifest.json` +
  `main.lua`.

## Capabilities (declared by the plugin, granted per plugin by the user)

| Wire name | Unlocks |
|---|---|
| `save.read` | `save` global, read half: `save.info()`, `players()`, `pals()`, `guilds()`, `bases()`, `containers()`, handle field reads |
| `save.write` | Mutations: `delete_where`, `save.clear_slots_where()`, handle methods (`pal.delete()`, `slot.clear()`…), writable field assignment. Requires `save.read` |
| `save.raw` | `raw` global (`get`/`exists`/`kind`/`set`/`delete`/`len`/`visit`). **Bundled plugins only** in v1 |
| `players` | Per-player raw targets and player fields not in the summary |
| `gamedata` | `gamedata` global (`is_valid_item`, `is_valid_pal`, `get`, `keys`, …) |
| `ui.dialog` | `ui.confirm()` |
| `storage` | `storage.get/set` (persisted in `ps-rs.db` `plugin_storage`) |
| `log` | `log.info/warn/error` |

Grants are stored in `plugins.granted_capabilities` (migration
`0008_plugins.sql`).

## Runtime (`modules/ps-plugin`, raw FFI in `ps-lua-sys`)

- Runs **in-process in the backend**: ps-server natively, or inside the wasm
  worker in the browser. There's no separate process and no hot reload;
  plugins are re-read on every run.
- Sandbox: **256 MiB** memory ceiling (own allocator), **120 s** wall clock
  (checked every 10,000 VM instructions), cancellable. Errors come back as
  statuses (`timeout`, `memory_exceeded`, …). The host must **never panic**
  on plugin input.
- Typed field access through `context.rs`/`host/`. Raw access bypasses
  validation, which is why it's bundled-only.
- Save edits made by plugins follow the save rules (`palstudio-save-files`):
  the backup happens on write, and structural edits must invalidate the
  session caches.

## Bundled plugins

`pst.cleanup`, `pst.repair`, `pst.reset`, `pst.tools` in
`modules/ps-app/src/bundled/`, compiled in with `include_str!` and listed by
`plugin_registry.rs`. They may use `save.raw`.

## Editor

`/plugins/editor`: Monaco + lua-language-server over LSP (`ps-app/src/lsp.rs`,
`ps-server/src/lsp_service.rs`), **native only** (not the webapp). The LSP
binary and plugin workspaces live in the git-ignored `/lua-language-server/`
and `/plugin-workspaces/`. Messages: `CheckPluginSyntax`,
`CheckPluginManifest`, `GetApiDefinition`, `GetEditorTier`.

## Wire + UI

ps-app `handlers/plugins.rs` (`ListPlugins`, `ListPluginEntities`,
`GetPlugin`, install/run/cancel…); frontend `routes/plugins/`,
`ws/handlers/pluginHandler.ts`, `lib/plugins/`, `lib/data/plugins.svelte.ts`.

## Checklist for a plugin change

1. Manifest valid (command ids ↔ functions, `save.write` ⇒ `save.read`).
2. Destructive commands set `destructive: true` (the UI previews before
   applying).
3. Refuse rather than drop data (see the bundled resize commands).
4. `cargo test -p ps-plugin` and `cargo test -p ps-app`.
