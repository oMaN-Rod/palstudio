# PalStudio Amity

In-game bridge mod for Palworld (UE4SS C++ mod). Hosts a local, token-authenticated
WebSocket that PalStudio connects to for live game state.

## Layout

```
ps-amity/
├── core/             Unreal-free bridge library (AmityCore): WebSocket server, protocol,
│   │                 nonce/HMAC auth, command queue, capability registry, config
│   ├── include/amity/   public headers (<amity/...>)
│   ├── src/
│   └── tests/        doctest suite AmityCoreTests (replays fixtures/)
├── mod/              the UE4SS mod (PSAmity.dll); includes are relative to mod/
│   ├── entry/        dllmain + AmityMod: UE4SS entry points, starts/stops the bridge
│   ├── runtime/      game-thread pump, GameExecutorImpl (routes each op to its handler)
│   ├── unreal/       reflect (lookups), values (property read/write), game_call (ProcessEvent)
│   ├── checks/       resolution_report (startup symbol check), signature_check (Unreal-free tables)
│   └── ops/          common.hpp (arg parsing, live player), capabilities (op gating)
│       ├── reads/    reads.hpp + one file per read area (players, pals, inventory, guild, ...)
│       └── commands/ commands.hpp + one file per write op family (pal_heal, pal_edit, ...)
├── fixtures/         wire-protocol JSON fixtures (core tests, ps-server contract test)
├── dist/             PSAmity.ini, the default config shipped with the mod
├── scripts/          Windows build / install / package (PowerShell)
├── tools/            probe.ts (live client), namecheck.py / dumpcheck.py (offline dump checks)
└── third_party/      IXWebSocket, nlohmann/json, doctest
```

To add an op: a read goes in `mod/ops/reads/` (declared in `reads.hpp`), a write in
`mod/ops/commands/` (declared in `commands.hpp`, signature table in
`mod/checks/signature_check.cpp`); register it in `mod/runtime/game_executor.cpp`, add its
symbols to `mod/checks/resolution_report.cpp`, and list the new `.cpp` in `CMakeLists.txt`.

## Building

The everyday path is the repo-root launcher: `.\dev.ps1 -Amity` builds the mod and
installs it into the Palworld install Steam reports, with the game closed. Its `-Check`
form lists what is missing. The scripts underneath take every machine-specific value as
an argument and default to an `amity-build` workspace folder beside the repo:

- `scripts/setup-workspace.ps1 [-Root <dir>]` — one-time dev setup: clones the pinned UE4SS
  fork into a CMake workspace and junctions this directory into it as `PSAmity`. The mod's
  CMakeLists.txt links the `UE4SS` target, so it only configures as a subdirectory of that
  workspace.
- `scripts/build.ps1 [-Root <dir>] [-Targets PSAmity,AmityCoreTests]` — build the mod DLL,
  and optionally the core test runner. cmake is taken from PATH or the Visual Studio install.
- `scripts/install-local.ps1 -GameDir <...\steamapps\common\Palworld> [-Root <dir>]
  [-Ue4ssZip <zip>]` — build, then copy the mod into whichever UE4SS instance the game has
  (Workshop or Win64); the zip is only needed to create a Win64 instance from scratch.
- `scripts/package-mod.ps1 [-Root <dir>]` — produce the distributable mod zip, versioned
  from `mod/entry/amity_mod.hpp`
- `tools/probe.ts` — bun client for driving the bridge by hand: every read and write op has
  a subcommand, and `reflect`, `find` and `holder` answer reflection questions over the live
  socket. It discovers the running instance from `%LOCALAPPDATA%\Pal\Saved\PSAmity\endpoints\`
  and performs the v2 nonce/HMAC handshake; pass `--pid=<pid>` to pick a specific instance when
  more than one is running. Run it with no arguments for a usage list.
- `tools/namecheck.py <dump dir>` — offline check of every object path and name alias the mod
  looks up against a UE4SS object dump (`UE4SS_ObjectDump.txt`); run it on a fresh dump after
  a game update. `tools/dumpcheck.py <dump dir>` checks a CXX header dump for completeness.
  Both are described in `docs/mod/07-game-class-reference.md`.

On Linux the CMake project cross-builds unchanged with UE4SS's xwin + clang-cl toolchain, from
any workspace that adds both RE-UE4SS and this directory as subdirectories
(`docs/mod/05-ps-amity.md`).

The mod's startup resolution report (`[PSAmity] resolve ...` lines in UE4SS.log) checks
every game symbol the ops depend on against the running build and ends with a one-line
`ok`/`MISSING` count. `docs/` holds the build identifiers and the live-verification evidence
for each milestone, including the reflection findings the guild ops rest on.
