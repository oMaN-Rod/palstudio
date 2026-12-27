# 5. PS Amity — how the bridge mod works

`modules/ps-amity/` is a UE4SS C++ mod (version `0.3.2`, wire protocol v2). It
runs inside Palworld (client or Windows dedicated server) and serves live game
state, plus a set of edits, to PalStudio over a local, authenticated
WebSocket. These notes come from reading its source on 2026-12-07. For install
and configuration, see its `INSTALL.md`.

## Source layout

| Path | Unreal? | Contents |
|---|---|---|
| `core/include/amity/`, `core/src/` | No | `server` (IXWebSocket), `protocol`, `auth` + `hmac` + `token` (nonce/HMAC-SHA256 login), `command_queue`, `capability_registry`, `config` (`PSAmity.ini` + `PSAMITY_*` env vars), `endpoint_file`, `mod_paths`, `item_slot_plan`. |
| `core/tests/` | No | doctest suite `AmityCoreTests`, which replays `fixtures/*.json`. |
| `mod/entry/` (`dllmain.cpp`, `amity_mod.*`) | Yes | Entry points; `on_unreal_init` starts the server; `pump_game_thread`. |
| `mod/runtime/game_thread.*` | Yes | Engine-tick pump and LoadMap pre/post world-transition tracking. |
| `mod/runtime/game_executor.*` | Yes | `GameExecutorImpl`: routes each op to its read or write handler (read table, `kWrites`). |
| `mod/unreal/reflect.*` | Yes | Lookup helpers, liveness check, enum by name, mode/authority, player and palbox resolution. |
| `mod/unreal/values.hpp` | Yes | `amity_rt::snap` value helpers: read/write properties, GUIDs, enums, arrays, save parameters by name. |
| `mod/unreal/game_call.*` | Yes | `ParamBlock` (reflection-built `ProcessEvent` buffers), slot-ID writers, component accessors. |
| `mod/checks/signature_check.*` | **No** (deliberately) | Expected parameter tables for each write op, so the core tests cover them. |
| `mod/checks/resolution_report.*` | Yes | Startup check of every symbol the mod uses, logged to `UE4SS.log`. |
| `mod/ops/common.hpp`, `ops/capabilities.*` | Yes | Shared op helpers (arg parsing, live player, results); capability gating: authority + live signature verdicts, seeding and refresh. |
| `mod/ops/reads/` | Yes | Read ops, declared in `reads.hpp`: players, pals (+ detail, base pals), inventory (+ guild containers), guild(s), introspect (`reflect`), amity_info (build info, loaded mods). |
| `mod/ops/commands/` | Yes | Write ops, declared in `commands.hpp`: pal_heal, pal_edit, pal_slot (remove/move/add), player_edit, guild_edit (+ setRole), item_set_slot. |
| `tools/probe.ts` | — | bun CLI client: does the handshake and has a subcommand per op, plus `reflect`, `find` and `holder`. |
| `tools/namecheck.py` | — | Offline: checks every object path and name alias Amity looks up against a UE4SS object dump. See [07 §3](07-game-class-reference.md). |
| `tools/dumpcheck.py` | — | Offline: checks a header dump against the object dump of the same session. See [07 §2](07-game-class-reference.md). |
| `scripts/*.ps1` | — | `setup-workspace`, `build`, `install-local`, `package-mod` (Windows/PowerShell). |

## Lifecycle

1. **DLL load → constructor:** logs `[PSAmity] loaded v0.3.2`.
2. **`on_unreal_init`:** loads and validates config (a non-loopback bind
   needs a token, and a configured port must be free), creates a token if none
   is set, seeds capabilities, starts the WebSocket server, writes
   `%LOCALAPPDATA%\Pal\Saved\PSAmity\endpoints\<pid>.json`, and installs the
   engine-tick pump.
3. **Every engine tick (game thread):** drain up to **4 commands within a
   2 ms budget**. Every 60 ticks, refresh capabilities. Once a world is
   ready, run the resolution report, retrying every 60 ticks until every
   symbol is settled.
4. **`on_update`:** a watchdog only. If the tick hook has not fired after
   1000 updates, it logs "engine tick hook never fired".
5. **Destructor:** stop the pump, shut down the queue and server, and delete
   the endpoint file.

## Wire protocol (v2)

Envelope: `{"id": "<n>", "type": "<t>", "data": {…}}`. The handshake, from
`fixtures/`:

```
→ {"type":"hello","data":{"protocolVersion":2}}
← {"type":"hello_ok","data":{"mod":"PSAmity","protocolVersion":2,"version":…,"name":…,"nonce":"<64 hex>"}}
→ {"type":"auth","data":{"proof": HMAC-SHA256(key=token, msg=nonce) hex}}
← {"type":"auth_ok"}
```

The token never crosses the wire, but **everything after the login is plain
`ws://`, with no TLS.**

Commands: `{"type":"command","data":{"commandId","op","args"}}` →
`command_result {applied, verified, retrySafe, data.steps{…}}`. A per-step
report lets a partial edit say which parts landed. `commandId` is remembered in
a completed-command LRU, so a retry replays the earlier result instead of
applying the edit twice.

Errors (`fixtures/error_*.json`): `unauthorized`, `validation_failed`,
`capability_unavailable`, `not_authoritative`, `queue_full`, `timeout` ("the
command may still be running"), `shutting_down`, `game_error`.

Ops:

- **Read:** `status` (mode, authoritative, worldLoaded, versions,
  queueDepth), `players`, `pals`, `pal_detail`, `inventory`, `guild`,
  `guilds`, `base_pals`, `guild_containers`, `reflect`, `build_info`
  (engine and UE4SS versions; `gameVersion` is always null),
  `loaded_mods`, `resolution_report`.
- **Write:** `pal.heal`, `item.setSlot`, `pal.remove`, `pal.move`,
  `pal.add`, `pal.edit`, `player.edit`, `guild.edit`, `guild.setRole`.

## End to end: Palworld ⇄ Amity ⇄ PalStudio

Amity is a small server inside the game; PalStudio is its client. There are two
hops: the UI talks to PalStudio's own server over PalStudio's normal WebSocket,
and that server talks to Amity.

```
 UI (/live page)                ps-server                              Palworld + UE4SS
 gameState.svelte.ts  ──WS──▶   bridge_handlers.rs (game_* → op)       PSAmity.dll
   "game_heal_pals"             bridge/service.rs  ──ws://──▶            core/    WebSocket server + queue
                                (discover, dial, login,                  runtime/ game-thread pump, executor
                                 reconnect, timeouts)                    ops/     reads / commands
                                                                         unreal/  reflection + ProcessEvent
                                                                           ▼
                                                                         Palworld's own classes and functions
```

### Inside the game

1. UE4SS loads `Mods/PSAmity/dlls/main.dll`; `start_mod()` creates `AmityMod`
   (`mod/entry/`).
2. `on_unreal_init` starts the WebSocket server (`core/`): loopback, an
   OS-assigned port and a fresh random token per launch unless `PSAmity.ini`
   fixes name, port, token or bind.
3. It writes `%LOCALAPPDATA%\Pal\Saved\PSAmity\endpoints\<pid>.json`
   (protocol version, port, token, name, bind, pid, launch time). That file is
   the whole discovery mechanism.
4. Requests arrive on the socket thread and go into `core/command_queue`. The
   engine-tick pump (`mod/runtime/game_thread`) drains up to 4 per tick within
   2 ms, on the game thread, so the game never stalls.
5. `GameExecutorImpl` (`mod/runtime/game_executor`) routes each op: reads to
   `mod/ops/reads/` (walk Palworld objects by name), writes to
   `mod/ops/commands/` (call the game's own functions via `ProcessEvent`).
   Writes are gated by authority (solo/host/dedicated, never a co-op client)
   and by the live signature check; see "Safety nets" below.

### The link (`modules/ps-server/src/bridge/`)

- **Discovery** (`endpoint.rs`): the bridge supervisor rescans the endpoints
  folder every 2 s and skips files whose pid is not running or whose protocol
  version differs. `PS_BRIDGE_ENDPOINT_DIR` overrides the folder.
- **Login** (`client.rs`): `hello` → `hello_ok` (version, nonce) → `auth`
  (HMAC-SHA256 of the nonce, keyed by the token) → `auth_ok`, as in "Wire
  protocol" above.
- **Connection** (`service.rs`): 5 s dial timeout, 6 s per request, reconnect
  backoff doubling from 1 s to 60 s (randomly jittered), a `get_build_info` probe after each connect
  (retried at 5/10/20 s, then every 30 s, until it answers), and a
  `watch` channel publishing the connection status.
- **Instances** (`registry.rs`, `binding.rs`, `../bridge_instances_handlers.rs`):
  auto-discovered local games are merged with saved instances (host, port,
  token; `ps-rs.db`, migration `0010_amity_instances.sql`), and one is the
  active target. A saved/remote instance needs a fixed `port` and `token` in
  `PSAmity.ini`.

### Inside PalStudio

- **UI:** `frontend/src/routes/live/+page.svelte` with
  `$lib/components/live/*` (party, palbox, inventory, guild panes, edit
  modals) and `$lib/states/gameState.svelte.ts`. The page refreshes status,
  capabilities, players and the open tab every 5 s, and polls instances
  every 5 s.
- **Handlers:** `modules/ps-server/src/bridge_handlers.rs` validates input and
  forwards. Each UI message maps to one Amity op:

  | UI message (`game_*`) | Amity | UI message (`game_*`) | Amity |
  |---|---|---|---|
  | `game_status` | `get_status` | `game_heal_pals` | `pal.heal` (one per target) |
  | `game_capabilities` | capabilities | `game_set_item_slot` | `item.setSlot` |
  | `game_players` | `get_players` | `game_remove_pal` | `pal.remove` |
  | `game_pals` | `get_pals` | `game_move_pal` | `pal.move` |
  | `game_pal_detail` | `get_pal_detail` | `game_add_pal` | `pal.add` |
  | `game_inventory` | `get_inventory` | `game_edit_pal` | `pal.edit` |
  | `game_guilds` / `game_guild` | `get_guilds` / `get_guild` | `game_edit_player` | `player.edit` |
  | `game_base_pals` | `get_base_pals` | `game_edit_guild` | `guild.edit` |
  | `game_guild_containers` | `get_guild_containers` | `game_set_guild_role` | `guild.setRole` |

  Instance management (`game_instances`, `game_add_instance`,
  `game_update_instance`, `game_delete_instance`, `game_select_instance`,
  `game_test_instance`, `game_instance_set_target`) stays inside PalStudio.
- **Mod manager:** `modules/ps-server/src/services/mods/verifier.rs` asks
  Amity for `get_loaded_mods` and `get_resolution_report` whenever the
  connection changes, so the mod manager can show which installed mods really
  loaded in the game.

### Example: "Heal" on two pals

1. UI → `game_heal_pals {playerUid, targets: [slot 0, slot 3]}`.
2. `handle_game_heal_pals` checks the target count, then sends one
   `command {op: "pal.heal", commandId: "<base>:<slot>", args}` per target.
3. Amity queues each; on the next tick `command_pal_heal`
   (`mod/ops/commands/pal_heal.cpp`) finds the player and the party pal,
   revives it, restores HP and sanity, clears sickness and hunger, and verifies.
4. `command_result` (with per-step outcomes) goes back; PalStudio returns one
   result per pal to the UI, and the next 5 s refresh shows the change.

### What it is not

- **Not the save editor.** Save editing rewrites `.sav` files offline; Live
  changes the running game, which persists those changes through its own
  saving.
- **Not the live map feed.** `modules/ps-app/src/live/`, `liveHandler.ts` and
  `$lib/data/liveActors.svelte.ts` draw actors on the map from a
  `GameData.json` file or a server REST API
  (`modules/ps-server/src/signal/*_source.rs`). That feed does not use Amity.

### Linux + Proton

Amity writes its endpoint file inside the Proton prefix's `%LOCALAPPDATA%`,
not the Linux home, so a Linux PalStudio does not auto-discover it. Either
point `PS_BRIDGE_ENDPOINT_DIR` at
`<Steam library>/steamapps/compatdata/1623730/pfx/drive_c/users/steamuser/AppData/Local/Pal/Saved/PSAmity/endpoints`
(on this machine the library is `~/Gaming/Steam`),
or set a fixed `port` and `token` in `PSAmity.ini` and add a saved instance.
*(Neither route has been tested yet.)*

## Safety nets (worth copying into any new mod)

1. **Capability registry.** Each op is marked available or unavailable, with a
   reason. Ops are refused up front instead of being attempted blind.
2. **Resolution report.** On world load, every class, struct, enum, function
   and property the mod depends on is looked up and logged as `ok`,
   `MISSING` or `deferred`, ending in `resolution report complete: <n> ok, <m>
   MISSING`. **A game patch shows up here first.**
3. **Signature check.** Before a write op's functions are first called, their
   live parameter names, types and sizes are compared with the table in
   `signature_check.cpp`. On a mismatch the op is unavailable and is never
   called with a bad stack.
4. **Authority gate.** Write ops need `solo`, `dedicated` or `coop_host`. A
   `coop_client` gets `not_authoritative`.
5. **World-transition gate.** No work during LoadMap, and no dead objects
   (`object_is_live`).
6. **Uses the game's own RPCs and setters** (`*_ToServer`, `Set*`, `Add*`) rather
   than raw memory writes.

## How to add a new op (pattern from the code)

1. Find the class, function or property with Live View or `probe.ts
   reflect/find/holder` (see [04](04-variables-and-tags.md)).
2. Read op: add `snapshot_<x>(args)` in `mod/ops/reads/<area>.cpp`, declare
   it in `mod/ops/reads/reads.hpp`, and register it in the read table in
   `mod/runtime/game_executor.cpp`.
   Write op: add `command_<x>` in `mod/ops/commands/<x>.cpp`, add a `kOp…`
   constant and the declaration in `mod/ops/commands/commands.hpp`, add it to
   `kWrites` in `mod/runtime/game_executor.cpp`, and add its function
   signatures to `mod/checks/signature_check.cpp` (capabilities are seeded
   from that table by `mod/ops/capabilities.cpp`).
3. Add every symbol it uses to `mod/checks/resolution_report.cpp`.
4. Add the new `.cpp` to the `PSAmity` source list in `CMakeLists.txt`. Mod
   sources are listed by hand there; only `core/` is globbed.
5. Add request and response fixtures under `fixtures/`, plus a core test. Then
   update the PalStudio side: `ps-server/src/bridge/protocol.rs`, a handler
   in `ps-server/src/bridge_handlers.rs` (and its `Game*` entry in
   `ps-app/src/messages.rs`), the UI in `frontend/src/lib/states/gameState.svelte.ts`
   and `$lib/components/live/`, and the wire-contract fixtures if a `Game*`
   message changes.
6. Keep each file under the repo's ~700–900 line budget.
   `mod/ops/commands/pal_slot.cpp` (869 lines) is already at the limit.

## Findings and gaps from this review

- **UE4SS pin (resolved 2026-12-26).** This review found Amity pinned to
  `2281fa31` (UE4SS 3.0.1) while Okaetsu's `palworld-4.0.0` release targets
  `30afe5f`. Amity 0.3.2 is now pinned to `30afe5f` and requires UE4SS 4.0.0.
- **Stale README reference.** `modules/ps-amity/README.md` says "`docs/` holds
  the build identifiers and the live-verification evidence for each milestone",
  but `modules/ps-amity/docs/` does not exist on this branch.
- **Linux cross-build works (verified 2026-12-07).** The scripts are
  PowerShell + MSVC, but the CMake project builds unchanged with UE4SS's
  xwin + clang-cl toolchain when a workspace `add_subdirectory()`s both
  RE-UE4SS and `modules/ps-amity`: `PSAmity.dll` links, and
  `AmityCoreTests.exe` passes 158/158 test cases under Wine. On this machine
  the workspace is `~/Dev/Dev/Coding_Projects/PalModding` (see
  [06](06-getting-started.md)). Loading that DLL in-game is not yet verified.
  Running on Linux works only as a Windows DLL under Proton or Wine. A native Linux dedicated server would need
  a `.so` port against the third-party `ue4ss-linux`, whose "Limited Mode" on
  stripped binaries may not resolve the UFunctions Amity calls.
- **No TLS after the handshake.** Already documented in `INSTALL.md` §7.
- **`build_info.gameVersion` is always `null`.** A future op could expose the
  game build or revision. `MinRevision` in `Info.json` uses the same number.
- **Not on the official Workshop path.** Amity is sideloaded into the UE4SS
  `Mods` folder. Shipping it through the Workshop would rely on the
  unofficial "C++ DLL under a Lua InstallRule" route (see
  [01](01-mod-landscape.md)), which needs testing.
