# 1. The Palworld mod landscape

## The five kinds of mod

| Kind | What it is | Made with | Loaded by | Good for |
|---|---|---|---|---|
| **Pak** | Cooked Unreal assets (`.pak`, sometimes with IoStore `.utoc`/`.ucas`) that override or add game files. | Unreal Editor 5.1 (often the Palworld Modding Kit), then repak or retoc | The engine itself (pak mount order) | Model and texture swaps, replacing whole assets. Two paks replacing the same asset conflict. |
| **LogicMods** (Blueprint mods) | A pak containing a Blueprint actor that runs logic in game. | Palworld Modding Kit (UE 5.1) | UE4SS's `BPModLoaderMod` | Gameplay logic written as Blueprints, with no native code. |
| **UE4SS Lua** | `Scripts/main.lua` run by UE4SS's embedded Lua. | Any text editor | UE4SS | Hooking game functions, reading and writing properties, small behaviour changes. Fast to iterate, hot-reloadable. |
| **UE4SS C++** | A native `main.dll` linked against UE4SS. | MSVC (C++23) + CMake + UE4SS source | UE4SS | Anything heavy or long-running: sockets, threads, big data walks, performance-sensitive hooks. **PS Amity is this kind.** |
| **PalSchema** | JSON files that edit DataTable rows and Blueprint defaults *surgically*, by row and property, without replacing the whole asset. | Text editor + generated JSON schemas | PalSchema, which is itself a UE4SS C++ mod by Okaetsu | Balance and data changes (pal stats, items, spawns, translations) that must not conflict with other mods. |

How to choose:

- **Changing data** (numbers, rows, spawns): use **PalSchema**.
- **Reacting to or changing behaviour**: start in **Lua**. Move to **C++** when
  you need threads, networking, native libraries, speed, or a large codebase
  with tests. That is why Amity is C++: it runs a WebSocket server and a command
  queue.
- **Art and asset replacement**: use a **Pak**.

PalSchema's subfolders show what can be edited as data (documented in the
PalSchema 0.6.0 docs): `appearance`, `blueprints`, `buildings`, `enums`,
`helpguide`, `items`, `pals`, `raw` (raw DataTable edits, with "no hand holding
safety logic"), `skins`, `spawns`, `translations`. A raw edit names the table,
then the row, then the property:

```json
{ "DT_PalMonsterParameter": { "Kitsunebi": { "WorkSuitability_EmitFlame": 3 } } }
```

## The runtime under it all: UE4SS

UE4SS is a proxy DLL (`dwmapi.dll`) that the game loads at start. From there it
finds the engine's internal tables (`GUObjectArray`, `FName` functions,
`StaticConstructObject`, …) by **AOB signature scanning**, and loads mods from
its `Mods/` folder. Lua mods and C++ mods both live there.

**Palworld needs a Palworld-specific UE4SS build.** Pocketpair made *engine
edits* in patch 0.4.1.5, which moved internal member layouts. Okaetsu's fork
(`github.com/Okaetsu/RE-UE4SS`) publishes releases that are stock UE4SS plus a
`MemberVariableLayout.ini` describing the changed layouts:

| Release tag | Notes (from the release page) |
|---|---|
| `palworld-4.0.0` (Latest, 3 Dec) | "Palworld specific stable release of 4.0.0". Its only change is the bundled `MemberVariableLayout.ini`. Tells DLL-mod authors to target commit `30afe5f`. |
| `2281fa31` (3 Sep) | Palworld build of experimental `2281fa3`; "fixes crashing issues related to FText". PS Amity was pinned to this commit until 0.3.2, which targets `30afe5f`. |
| `experimental-palworld` | Older experimental build. The page's dates disagree with each other. |

Each release has two zips: `UE4SS-Palworld.zip` for players and
`UE4SS-Palworld_zDev.zip` for mod developers. Okaetsu's release notes also call
Lua's `LoopAsync` unsafe and say to use `LoopInGameThreadWithDelay` instead.

### One UE4SS instance only

The game crashes at start if two UE4SS copies load. The two are:

- the **Workshop** UE4SS, which lands in `<Game>\Mods\NativeMods\UE4SS\`, and
- a **manual** install, which puts `dwmapi.dll` + `ue4ss\` next to
  `<Game>\Pal\Binaries\Win64\Palworld-Win64-Shipping.exe`.

Use one or the other. To disable one, rename its `dwmapi.dll` to
`dwmapi.dll.bak`. PS Amity's `INSTALL.md` §2 says the same.

## Palworld 1.0: the official mod loader and the Workshop

Palworld 1.0 (sources date it July 2026) added an official mod loader and Steam
Workshop support. Key points from Pocketpair's
[PalworldModUploader docs](https://github.com/pocketpairjp/PalworldModUploader):

- Platforms are **Windows (Steam)** and the **Windows dedicated server** only.
  No Linux. Marked experimental.
- Players enable mods in **Options → Mod Management**. A sideloaded UE4SS mod
  such as PS Amity does **not** appear there, and that is normal.
- Mods are uploaded with the **Palworld Mod Uploader**, a separate app in the
  Steam library. Subscribed items land in
  `steamapps\workshop\content\1623730\<SteamItemID>\` (1623730 is Palworld's
  app ID). At launch the loader **copies** them into the game folder. It
  reinstalls when the `Version` string changes, compared as plain strings.
- Settings file: `<Game>\Mods\PalModSettings.ini`. The local install has:

  ```ini
  [PalModSettings]
  bGlobalEnableMod=True
  WorkshopRootDir=
  ConfigVersion=1.0
  bNeedShowErrorOnNextStart=False
  ```

  A dedicated server needs `WorkshopRootDir` set by hand, plus one
  `ActiveModList=<PackageName>` line per active mod. PalStudio already has a
  codec for this file: `modules/ps-core/src/mods/palmodsettings.rs`.

### `Info.json` (package manifest)

The example from Pocketpair's `02-Package.md`:

```json
{
  "ModName": "Ultra Fast Handiwork Quivern",
  "PackageName": "UltraFastHandiworkQuivern",
  "Thumbnail": "thumbnail.png",
  "Version": "1.0.0-1",
  "DebugMode": false,
  "MinRevision": 82182,
  "Author": "pocketpair_dev",
  "Dependencies": [],
  "Tags": [],
  "InstallRule": [{ "Type": "Lua", "Targets": ["./Scripts"] }]
}
```

- `PackageName`: alphanumeric only. It becomes the install folder name. If two
  packages share a name, only one is enabled, and which one is not guaranteed.
- `DebugMode: true`: reinstall on every launch, which is useful while
  developing.
- `MinRevision`: the last 5 digits of the game version shown in the title
  screen.
- `Dependencies`: package names only, with no version constraints. The
  wiki notes that Workshop "Required Items" must also be set by hand on the
  Workshop page.
- `Tags`: Workshop categories (`PalSchema`, `UE4SS`, `Model Replacement`,
  `Utilities`, `Gameplay`, `User Interface`). These have nothing to do with
  in-game tags.
- `InstallRule[]`: each rule has `Type`, `Targets`, and an optional
  `"IsServer": true`. Add a second rule with `IsServer` to deploy to the
  dedicated server as well.
- Thumbnail must be under 1 MB, or upload fails with `k_EResultLimitExceeded`.

### Where each `InstallRule.Type` deploys

Paths are relative to the game root, from Pocketpair's `04-Tech.md`:

| Type | Destination |
|---|---|
| `UE4SS` | `Mods\NativeMods\UE4SS` (UE4SS itself) |
| `Lua` | `Mods\NativeMods\UE4SS\Mods\{PackageName}` |
| `PalSchema` | `Mods\NativeMods\UE4SS\Mods\PalSchema\mods` (the PalSchema core package must be named `PalSchema`) |
| `LogicMods` | `Pal\Content\Paks\LogicMods` |
| `Paks` | `Pal\Content\Paks\~WorkshopMods` |

**Native C++ DLL mods on the Workshop:** Pocketpair's docs have no C++
install type, and no rule that allows or bans DLLs. The community wiki
(pwmodding.wiki) says to ship a C++ mod **under the Lua type**, with
`dlls/main.dll` in place of, or alongside, `Scripts/` *(unverified; test it)*.
Since the `Lua` rule copies the whole package folder into
`UE4SS\Mods\{PackageName}`, a `dlls/` folder would land where UE4SS expects
it. Develop in the live game folders, not the Workshop folder: edits in the
Workshop folder are overwritten when the loader copies.

## Manual (non-Workshop) layout, for reference

```
<Game>/
├── Mods/
│   ├── PalModSettings.ini
│   └── NativeMods/UE4SS/                ← Workshop UE4SS (if used)
│       ├── UE4SS.dll, UE4SS.log, UE4SS-settings.ini
│       └── Mods/
│           ├── mods.txt                 ← "ModName : 1" load list
│           ├── <LuaMod>/Scripts/main.lua
│           ├── <CppMod>/dlls/main.dll   (+ enabled.txt)
│           └── PalSchema/mods/<YourMod>/raw/*.json
└── Pal/
    ├── Binaries/Win64/
    │   ├── Palworld-Win64-Shipping.exe
    │   ├── dwmapi.dll + ue4ss/          ← manual UE4SS (if used, never both)
    └── Content/Paks/
        ├── Pal-Windows.pak              ← the game
        ├── ~mods/                       ← classic manual pak mods
        ├── ~WorkshopMods/<Pkg>/         ← Workshop paks
        └── LogicMods/                   ← Blueprint mods
```

## Linux

- **Steam client (Proton):** UE4SS is a Windows DLL and runs under Proton.
  Set the launch option `WINEDLLOVERRIDES="dwmapi=n,b" %command%` so Wine loads
  the proxy DLL instead of its built-in one. Community reports say the Workshop
  UE4SS is unreliable on Linux and recommend a manual install *(unverified)*.
  Upstream issue
  [RE-UE4SS#1189](https://github.com/UE4SS-RE/RE-UE4SS/issues/1189) was
  resolved by switching to Proton Experimental. Some Proton-GE and wine-staging
  builds broke DLL loading there, and the maintainer suggested keeping
  `dwmapi.dll` and `UE4SS.dll` in the same folder if loading fails.
- **Native Linux dedicated server:** upstream UE4SS has no native Linux build.
  A third-party port, `ue4ss-linux` by RLDevDE, loads via
  `LD_PRELOAD=libUE4SS.so`. It runs Lua mods, and C++ mods only as native
  ELF `.so` files under `libs/`. Windows DLLs never load there. On a stripped
  binary it runs in a "Limited Mode": Lua and basic operations only, with no
  Blueprint mod loader and no GUI. **PS Amity would need a Linux `.so` port to
  run there.** Alternatively, run the Windows `PalServer` under Wine with the
  same `WINEDLLOVERRIDES` trick.
