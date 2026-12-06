# Plugin API reference

> New to plugins? Start with the [plugin guide](../README.md). This page is the
> complete runtime reference for authors who need exact schemas, APIs, and
> sandbox behavior.

This is the plugin reference for PalStudio. It covers the manifest,
command model, UI contract, capability model, host API, and sandbox rules.
Use it when you need the exact behavior of the runtime.

## Contents

The reference is split into one file per topic so each stays small enough
to read whole:

| File | Covers |
|---|---|
| [this page](README.md) | Quick start, the ten-second mental model |
| [manifest.md](manifest.md) | Manifest schema, command/param objects, plugin-defined interfaces |
| [capabilities.md](capabilities.md) | The capability model and cheat sheet |
| [host-api.md](host-api.md) | The `ctx`/`log`/`storage`/`ui`/`gamedata`/`save`/`raw` host API |
| [runtime.md](runtime.md) | The API definition, mutation-during-iteration rule, sandbox limits, `require` |
| [examples.md](examples.md) | Worked example and the bundled `pst.*` plugins, annotated |
| [editor.md](editor.md) | The built-in plugin editor |

## Quick start

A plugin is a `manifest.json` plus one or more `.lua` source files. It can be
installed from the UI either as a single bare `.lua` file or as a `.zip`
containing `manifest.json` and its sources. Installed plugins can also be
exported back to `.zip` and cloned into a new editable plugin id.

### Minimal plugin

```json
{
  "id": "example.cleanup",
  "api_version": 1,
  "name": "Example Cleanup",
  "version": "1.0.0",
  "entry": "main.lua",
  "capabilities": ["log"],
  "commands": [
    {
      "id": "hello",
      "title": "Hello",
      "params": []
    }
  ]
}
```

```lua
function hello()
  log.info("Hello from the plugin")
end
```

### Core rules

- The manifest is the plugin contract.
- Every command must have a matching top-level Lua function.
- Capabilities are explicit and enforced before the script runs.
- `ui` is data only. It arranges commands, it does not execute code.
- The sandbox is strict. Read the limits and the mutation rules carefully.

## At a glance

| Topic | What matters most |
|---|---|
| Manifest | Defines the plugin id, entry file, capabilities, and commands. |
| Commands | Each command must exist as a top-level Lua function with the same name. |
| Params | Values are validated and defaulted before a command runs. |
| Capabilities | These are the permission gates for save access, raw access, storage, UI, logs, and game data. |
| UI | JSON only. It builds layout, not logic. |
| Sandbox | Scripts run in a restricted Lua environment with strict limits. |
| Mutations | Writes and structural changes follow explicit validation and dry-run rules. |

### Common patterns

```lua
function list_players()
  for player in save.players() do
    log.info(player.name .. " (uid: " .. tostring(player.uid) .. ")")
  end
end
```

```lua
function hello_with_args()
  local count = ctx.args.count or 1
  log.info("Processing " .. tostring(count) .. " items")
end
```

```lua
function save_last_run()
  storage.set("last_run", tostring(ctx.now))
  log.info("Saved timestamp: " .. tostring(storage.get("last_run")))
end
```

Use the typed save API whenever possible. Use `raw` only when you truly need direct access to data the typed model cannot reach.
