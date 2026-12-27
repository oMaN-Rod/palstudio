# PS Amity mod layout (2026-12-07)

`modules/ps-amity/mod/` was 30 files in one flat folder. It is now grouped by
job. Only the Unreal-side mod moved: `core/` (the Unreal-free bridge library),
`fixtures/`, `scripts/`, `tools/`, the CMake target names (`PSAmity`,
`AmityCore`, `AmityCoreTests`), the wire protocol and every function name are
unchanged. Files were moved with `git mv`, so `git log --follow` keeps history.

## Layout

```
mod/                 includes are relative to mod/ (e.g. "unreal/reflect.hpp")
├── entry/           UE4SS entry points and the bridge lifecycle
├── runtime/         game-thread pump, GameExecutorImpl (op routing)
├── unreal/          reflection lookups, property value helpers, ProcessEvent calls
├── checks/          startup resolution report, Unreal-free signature tables
└── ops/             shared op helpers + capability gating
    ├── reads/       read ops (snapshot_*), declared in reads.hpp
    └── commands/    write ops (command_*), declared in commands.hpp
```

## Old → new

| Old (`mod/`) | New (`mod/`) |
|---|---|
| `dllmain.cpp` | `entry/dllmain.cpp` |
| `amity_mod.hpp`, `amity_mod.cpp` | `entry/amity_mod.*` |
| `game_thread.*` | `runtime/game_thread.*` |
| `game_executor.*` | `runtime/game_executor.*` |
| `reflect.*` | `unreal/reflect.*` |
| `game_call.*` | `unreal/game_call.*` |
| `snapshots.hpp` (value helpers, `amity_rt::snap`) | `unreal/values.hpp` |
| `snapshots.hpp` (read-op declarations, `guild_by_id`, `guild_info_for`) | `ops/reads/reads.hpp` (new) |
| `signature_check.*` | `checks/signature_check.*` |
| `resolution_report.*` | `checks/resolution_report.*` |
| `command_common.hpp` | `ops/common.hpp` |
| `game_commands.hpp` (op names, `command_*`, `add_item_layout_matches`) | `ops/commands/commands.hpp` |
| `game_commands.hpp` (`is_write_op`, signature checks, capability seed/refresh) | `ops/capabilities.hpp` (new) |
| `game_commands.cpp` (signature verdicts, capabilities) | `ops/capabilities.cpp` |
| `game_commands.cpp` (`command_pal_heal`) | `ops/commands/pal_heal.cpp` (new) |
| `snapshot_players.cpp` | `ops/reads/players.cpp` |
| `snapshot_pals.cpp` | `ops/reads/pals.cpp` |
| `snapshot_inventory.cpp` | `ops/reads/inventory.cpp` |
| `snapshot_guild.cpp` | `ops/reads/guild.cpp` |
| `snapshot_reflect.cpp` | `ops/reads/introspect.cpp` |
| `snapshot_amity.cpp` | `ops/reads/amity_info.cpp` |
| `command_pal_edit.cpp` | `ops/commands/pal_edit.cpp` |
| `command_pal_slot.cpp` | `ops/commands/pal_slot.cpp` |
| `command_player_edit.cpp` | `ops/commands/player_edit.cpp` |
| `command_guild_edit.cpp` | `ops/commands/guild_edit.cpp` |
| `command_item_set_slot.cpp` | `ops/commands/item_set_slot.cpp` |

The three splits were mechanical (declarations and whole functions moved, no
logic edited). Each file now includes exactly the halves it uses, and a `.cpp`
includes its own header first.

## Touched outside `mod/`

- `CMakeLists.txt`: grouped source list; `AmityCoreTests` compiles
  `mod/checks/signature_check.cpp`.
- `core/tests/signature_check_tests.cpp`: `#include <checks/signature_check.hpp>`.
- `scripts/package-mod.ps1`: version read from `mod/entry/amity_mod.hpp`.
- `tools/namecheck.py`: walks `mod/` recursively.
- `modules/ps-amity/README.md` (new Layout section), `docs/mod/03`, `04`, `05`,
  `.skills/palstudio-mods-amity/SKILL.md`.

## Verification

Linux cross-build (UE4SS xwin + clang-cl, UE4SS `2281fa31`): `PSAmity.dll`
links with no new warnings in Amity sources and still exports `start_mod` /
`uninstall_mod`; `AmityCoreTests.exe` passes 158/158 test cases (1,845
assertions) under Wine; `tools/namecheck.py` still finds all 59 object paths and
116 name lookups against the build-25246127 dump. The Windows MSVC build
(`scripts/build.ps1`, CI `amity.yml`) has not been run on this change.

Update 2026-12-26: with the upstream v1.1 changes merged in (Amity 0.3.2, UE4SS
4.0.0 at `30afe5ff`), the same cross-build links and `AmityCoreTests.exe` passes
163/163 test cases (1,874 assertions) under Wine. Not yet run in game.
