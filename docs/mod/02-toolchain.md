# 2. Toolchain — everything you need

## A. Runtime: UE4SS (Palworld build)

- Get it from [Okaetsu/RE-UE4SS releases](https://github.com/Okaetsu/RE-UE4SS/releases).
  Use `UE4SS-Palworld_zDev.zip` while developing; it is the developer
  edition. Stock UE4SS builds crash or misbehave on Palworld after 0.4.1.5.
- Settings live in `UE4SS-settings.ini`, next to `UE4SS.dll`. Keys used during
  development (all under `[Debug]` unless noted):

  | Key | Why |
  |---|---|
  | `GuiConsoleEnabled = 1`, `GuiConsoleVisible = 1` | Opens the GUI window with the log, **Live View** and the **Dumpers** tab. |
  | `GraphicsAPI = dx11` (or `opengl`) | Fixes a blank or white GUI window. |
  | `GuiConsoleFontScaling` | Font size. |
  | `DefaultGameThreadExecutionMethod` | `EngineTick` or `ProcessEvent`; what Lua `ExecuteInGameThread` uses. |
  | `ConsoleEnabled = 1` | In-game UE console. |

- The log is `UE4SS.log`, in the folder that holds `UE4SS.dll`. Every C++
  `Output::send` call writes here, and so do Amity's `[PSAmity] …` lines.

## B. Discovery tools built into UE4SS

These are how you find variables, functions and types.

### Live View (GUI → "Live View" tab)

An object browser for the **running game**: search every UObject, inspect its
properties, **edit values live**, **watch** values over time (right-click →
watch), and call functions ("Find functions"). Its filters include
instances only, CDOs only, regex, class include/exclude, "Has property", "Has
property type", and match by memory address. It cannot show unreflected
(native-only) data. Filters and watches are saved under the working directory
in `liveview/filters.meta.json` and `watches/watches.meta.json`.

> First thing to do in a live world: Live View → search `PalPlayerCharacter`
> or `PalIndividualCharacterParameter` and browse.

### Dumpers

Hotkeys are defined in `Mods/Keybinds/Scripts/main.lua`. All of these also
appear on the GUI Dumpers tab.

| Dumper | Hotkey | Output | Use |
|---|---|---|---|
| C++ header (CXX) | `Ctrl+H` | One `.hpp` per class/blueprint, `<Module>.hpp`, `*_enums.hpp` | Read every class, property and function signature. `DumpOffsetsAndSizes=1` (default) annotates offsets. Padding is **not** accurate. |
| UHT headers | `Ctrl+Numpad 9` | UHT-compatible headers | Build a mirror `.uproject` (what the Palworld Modding Kit is built from). |
| Object dump | `Ctrl+J` | `UE4SS_ObjectDump.txt` | Every live object with address, class (`c:`), outer (`or:`), offsets (`o:`). Good for grep. |
| `.usmap` mappings | `Ctrl+Numpad 6` | `Mappings.usmap` | Needed by FModel, UAssetGUI and CUE4Parse to read unversioned assets. |
| `.jmap` | `Ctrl+Numpad 5` | `<Game>-<Engine>-<UE4SSSHA>.jmap` (JSON) | Machine-readable reflection dump; ideal for scripts and agents. |
| `.umap` recreation | `Ctrl+Numpad 7` | `ue4ss_static_mesh_data.csv` | Rarely needed. |

Warnings from the docs: the CXX dump can take gigabytes of RAM, and if you dump
and then load past the main menu, the game may crash. Dump, read the files,
restart the game.

## C. Building C++ mods

Everything here is documented in the UE4SS README and docs.

| Requirement | Version / note |
|---|---|
| Windows + Visual Studio | VS ≥ 17.13, MSVC ≥ 19.43, toolset ≥ 14.43 (C++23) |
| CMake | ≥ 3.22, with Ninja or the VS generator |
| Rust toolchain | ≥ 1.73. UE4SS builds a Rust component; on Linux cross-builds add the `x86_64-pc-windows-msvc` target. |
| git + submodules | `git submodule update --init --recursive` (never `--remote`) |
| **Epic Games ↔ GitHub link** | Required. The Unreal pseudo-source submodule at `deps/first/Unreal` is private to the `@EpicGames` GitHub org. Create an Epic account, link GitHub, accept the org invite email, and use SSH keys. Without this the submodule clone fails; Amity's `setup-workspace.ps1` reports it as "submodule init failed (UEPseudo access?)". |

Build mode names follow `<Target>__<Config>__<Platform>`. For a game mod you
want `Game__Shipping__Win64`. Other configs are `Dev`, `Debug` and `Test`.

```
cmake -B build -G Ninja -DCMAKE_BUILD_TYPE=Game__Shipping__Win64
cmake --build build
```

**Cross-compiling from Linux is documented:** clang-cl + lld-link + llvm-ml,
`cargo install xwin`, then `xwin --accept-license splat --output ./xwin`,
Wine registered with binfmt_misc, and the toolchain file
`cmake/toolchains/xwin-clang-cl-toolchain.cmake` (or
`bash tools/buildscripts/build.sh --toolchain xwin-clang-cl --target all`).
Nobody has tried this route for PS Amity yet. Its scripts are PowerShell and
assume MSVC.

Templates:
[UE4SSCPPTemplate](https://github.com/bitonality/UE4SSCPPTemplate) (xmake,
`new_mod_setup.bat`). Or copy PS Amity's CMake workspace approach (see
[03](03-cpp-mod-anatomy.md)).

## D. Asset and data tools

| Tool | Purpose | Notes |
|---|---|---|
| **FModel** | Browse and export everything in `Pal-Windows.pak`: DataTables, Blueprints, textures, meshes. | Set the engine to `GAME_UE5_1` and load a `.usmap`. Needs the .NET 8 Desktop Runtime. Windows app; runs under Wine *(unverified)*. |
| **CUE4Parse** | The library FModel is built on. | **Already used** by `../palworld_data_parser` (C#), which generates PalStudio's `data/json/`. |
| **UAssetGUI / UAssetAPI** | Edit a single `.uasset` by hand. | Needs a `.usmap`. |
| **repak** | Pack and unpack `.pak` (fast, multithreaded). | Cannot unpack IoStore `.utoc/.ucas`. |
| **retoc** | Convert between pak and IoStore containers. | Used by PakEditor and some Palworld pak converters. |
| **Palworld Modding Kit** ([localcc/PalworldModdingKit](https://github.com/localcc/PalworldModdingKit)) | A UE 5.1 project mirroring the game's classes, for building LogicMods and paks. | Community, not official. Needs Wwise plugin setup (see pwmodding.wiki), with VS2022 set in `BuildConfiguration.xml`. |
| **Palworld Mod Uploader** | Official Workshop upload tool. | In the Steam library; [docs](https://github.com/pocketpairjp/PalworldModUploader). |

## E. Native reverse-engineering tools (when reflection is not enough)

You need these only for **unreflected** native code: functions that are not
`UFUNCTION`s, private C++ members, and the engine internals UE4SS itself needs
signatures for.

- **Ghidra / IDA / Binary Ninja**: disassemble
  `Palworld-Win64-Shipping.exe`, which is about 162 MB.
- **x64dbg**: live debugging, and finding AOB signatures for UE4SS's
  `UE4SS_Signatures/*.lua` overrides.
- **Dumper-7**: an alternative SDK generator (C++ headers with **accurate
  padding**). UE4SS's docs recommend a second dump from another tool to check
  struct padding and bitfields.
- **Cheat Engine**: quick memory scanning. Note that the official mod
  guideline forbids cheating in multiplayer.
- **PDB:** the game's `Manifest_DebugFiles_Win64.txt` lists
  `Pal/Binaries/Win64/Palworld-Win64-Shipping.pdb` (dated 2026-09-11), but
  **the file is not installed locally**, and the shipped exe is dated
  2026-09-20, so even if it turned up it may not match. Whether Steam serves it
  anywhere is unknown *(unverified)*.

When a patch breaks UE4SS itself, UE4SS takes per-symbol AOB overrides. Put
them in `UE4SS_Signatures/<Symbol>.lua` (for example `GUObjectArray.lua`,
`FName_ToString.lua`, `FName_Constructor.lua`, `StaticConstructObject.lua`,
`GMalloc.lua`), each with a `Register()` that returns the byte pattern and an
`OnMatchFound(addr)` that returns the resolved address. In practice, wait for
Okaetsu's next Palworld release first.

## F. What is already on this machine

All of this was checked on 2026-12-07.

| Thing | Where | State |
|---|---|---|
| Palworld (Steam, Proton) | `~/Gaming/Steam/steamapps/common/Palworld` | Installed, Steam build 25246127. Exe dated 2026-09-20. **UE4SS `2281fa31` (zDev) installed manually** in `Pal/Binaries/Win64/` on 2026-12-07 (no `Mods/NativeMods/`). `Pal/Content/Paks/~mods/` exists. `PalModSettings.ini` present with mods globally enabled. A `vkd3d-proton.cache` file confirms Proton. |
| `.usmap` mappings | `../palworld_data_parser/tools/oodle/Mappings-511.usmap`, plus `Mappings.usmap` and `Mappings-padded.usmap` | Present. "511" suggests UE 5.1.1. |
| CUE4Parse-based extractor | `../palworld_data_parser/` | Working; reads `Pal-Windows.pak` with a usmap. Note it mounts with `EGame.GAME_UE5_3` version flags while the community says the game is 5.1. Not investigated. |
| Ghidra project | `~/Documents/Game Modding/Palworld Ghidra/Palworld/` | Project data present (`Palworld.rep`, about 518 MB). The `.gpr` file is 0 bytes. |
| A prior Lua mod reference | `~/Dev/Dev/Modding_Projects/Palworld/BaseRadius/.Ref/Scripts/main.lua` | Uses `FindAllOf("PalBaseCampModel")`, reads `OwnerMapObjectInstanceId` and scales a mesh. A good small example of reading properties from Lua. |
| C++ mod + Amity workspace (Linux) | `~/Dev/Dev/Coding_Projects/PalModding/` | RE-UE4SS checkout at `2281fa31` (with the private UEPseudo submodule), `build.sh` (xwin cross-build of UE4SS, PSAmity and own mods), `stage.sh` (assemble/install), the matching UE4SS release zips, and the dumps. Builds PSAmity straight from `modules/ps-amity`. The Windows default `../amity-build/` is not used here. |
| xwin Windows SDK + CRT | `~/.xwin` (download cache `~/.cache/xwin-cache`) | Splatted 2026-12-07; `xwin` is at `~/.cargo/bin/xwin` (not on PATH). Rust target `x86_64-pc-windows-msvc` installed. |
| UE4SS dumps | `PalModding/dumps/25246127/` | CXX headers + object dump for build 25246127. See [07](07-game-class-reference.md). |
