# 6. Getting started — a plan for this machine

This machine runs Linux, with Palworld under Proton. **Status 2026-12-07:**
Phase 0 is done (UE4SS installed, dumps taken: see [07](07-game-class-reference.md)),
two test C++ mods (HelloPal, PalPeek) were built on Linux and HelloPal loaded
in-game, and Amity cross-builds with its core tests passing. The rest of the
sequence still applies. Each phase gives you something
useful before the next one starts. **Back up your saves before modding**
(`%LOCALAPPDATA%`-equivalent `Pal/Saved/SaveGames` inside the Proton prefix).
Never test against a world you care about.

## Phase 0: explore, write no code

1. Download `UE4SS-Palworld_zDev.zip` from
   [Okaetsu/RE-UE4SS releases](https://github.com/Okaetsu/RE-UE4SS/releases).
   Use the release matching the build you will compile against; see the pin
   question in [05](05-ps-amity.md).
2. Manual install: unzip next to `Pal/Binaries/Win64/Palworld-Win64-Shipping.exe`
   so that `dwmapi.dll` and `ue4ss/` sit beside it. Do **not** also subscribe to
   the Workshop UE4SS.
3. Steam → Palworld → Properties → Launch options:
   `WINEDLLOVERRIDES="dwmapi=n,b" %command%`.
   If UE4SS doesn't load, try Proton Experimental. See the
   [RE-UE4SS#1189](https://github.com/UE4SS-RE/RE-UE4SS/issues/1189)
   resolution in [01](01-mod-landscape.md).
4. In `UE4SS-settings.ini`, set `GuiConsoleEnabled = 1` and
   `GuiConsoleVisible = 1`. If the window is blank, set `GraphicsAPI = dx11` or
   `opengl`.
5. Load a throwaway world, then in **Live View** look at `PalPlayerState`,
   `PalIndividualCharacterParameter` and `PalBaseCampModel`, and set some
   watches.
6. Dump once, at the main menu, then restart the game:
   - `Ctrl+Numpad 6` produces a `.usmap`. Compare it with
     `../palworld_data_parser/tools/oodle/Mappings-511.usmap`.
   - `Ctrl+Numpad 5` produces a `.jmap`, which is greppable JSON reflection.
   - `Ctrl+H` produces CXX headers.
   Keep the dumps **outside the repo**. They are derived from Pocketpair's
   game and must not be committed (see `docs/THIRD_PARTY_NOTICES.md`).
7. Optional: install FModel (UE5.1 + usmap) and open
   `DT_PalMonsterParameter` to see how rows map to `data/json/`.

## Phase 1: a Lua mod (minutes per iteration)

Make `ue4ss/Mods/HelloPal/Scripts/main.lua` and add `HelloPal : 1` to
`mods.txt`. Try `RegisterHook` on a `/Script/Pal…` function you found in
Phase 0, `NotifyOnNewObject("/Script/Pal.PalPlayerCharacter", …)`, and
`ExecuteInGameThread`. The existing
`~/Dev/Dev/Modding_Projects/Palworld/BaseRadius` script is a worked example of
`FindAllOf` and property reads. Lua is the cheapest way to confirm a name or
behaviour before writing C++ for it.

## Phase 2: build PS Amity (the C++ toolchain shake-out)

1. Link your GitHub account to an Epic Games account and accept the
   `@EpicGames` org invite. **Nothing builds without this.**
2. Pick a build host:
   - **Windows (VM or dual-boot): the supported route.** Install VS 2022
     ≥ 17.13 with C++ workload, CMake ≥ 3.22, the Rust toolchain and git, then
     run `.\dev.ps1 -Amity -Check`, then `.\dev.ps1 -Amity`.
   - **Linux cross-compile: works.** UE4SS's xwin + clang-cl toolchain
     (see [02 §C](02-toolchain.md)) builds Amity unchanged as a subdirectory.
     On this machine: `cd ~/Dev/Dev/Coding_Projects/PalModding && ./build.sh
     PSAmity`, then `./stage.sh --install ~/Gaming/Steam/steamapps/common/Palworld`
     with the game closed (it keeps an existing `PSAmity.ini`).
3. Install the DLL into the UE4SS `Mods` folder as `PSAmity/dlls/main.dll`
   with `enabled.txt`. Launch, and check `UE4SS.log` for the `[PSAmity]` lines
   and a `resolution report complete: N ok, 0 MISSING` line.
4. Run `bun modules/ps-amity/tools/probe.ts status`, then try
   `reflect /Script/Pal.PalIndividualCharacterParameter`,
   `find Guild` and `holder PalItemContainer`. Note that `probe.ts` reads
   endpoint files from `%LOCALAPPDATA%`; running it from Linux against a Proton
   game needs `PS_BRIDGE_ENDPOINT_DIR`, or a path tweak inside the prefix.

## Phase 3: your own C++ op or mod

Follow "How to add a new op" in [05](05-ps-amity.md), or start a separate mod
with the same workspace pattern and the same safety nets (resolution report,
signature check, game-thread pump).

## Open questions this research could not settle

- [ ] Does a C++ DLL ship and load through the **official Workshop loader**
      under a `Lua` InstallRule? Pocketpair's docs are silent, and the
      community wiki says yes.
- [x] Should Amity re-pin from `2281fa31` to Okaetsu's `palworld-4.0.0`
      target commit `30afe5f`? Yes: Amity 0.3.2 requires UE4SS 4.0.0.
- [ ] Does Palworld use **GameplayTags** for anything mod-relevant? Check with
      `probe.ts holder GameplayTag`.
- [ ] Which engine version does `palworld_data_parser` really need? It mounts
      with `GAME_UE5_3` flags against a usmap named `-511`.
- [ ] Is the Workshop UE4SS really broken on Linux/Proton, or only for
      particular Proton builds?
- [x] Does UE4SS's cross-compile route build Amity end to end on Linux?
      Yes: DLL links and the core tests pass under Wine. Loading it in-game
      is the remaining check.
- [ ] Can the native-Linux `ue4ss-linux` port resolve the UFunctions Amity
      needs on a stripped `PalServer-Linux-Shipping`?
- [ ] Pocketpair's mod usage guideline
      (`eula.pocketpair.jp/palworld-mod-guideline`) has not been read. Read it
      before publishing anything.
