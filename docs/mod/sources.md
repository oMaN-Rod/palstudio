# Sources

Gathered 2026-12-07. Official and primary sources come first.

## Official / primary

- Pocketpair — PalworldModUploader (Info.json, InstallRule, PalModSettings.ini, platforms):
  <https://github.com/pocketpairjp/PalworldModUploader>
  (`PalworldModUploader/docs/en/01-General.md`, `02-Package.md`, `03-ModUploader.md`, `04-Tech.md`)
- Pocketpair — "Important: About MODs and 1.0!" (Steam news; the article body could not be fetched):
  <https://store.steampowered.com/news/app/1623730/view/686383649529010209>
- Pocketpair — mod usage guideline (not read): <https://eula.pocketpair.jp/palworld-mod-guideline>
- UE4SS upstream: <https://github.com/UE4SS-RE/RE-UE4SS> · docs <https://docs.ue4ss.com/>
  - Creating a C++ mod: <https://docs.ue4ss.com/dev/guides/creating-a-c++-mod.html>
  - Installing a C++ mod: <https://docs.ue4ss.com/dev/guides/installing-a-c++-mod.html>
  - Dumpers: <https://docs.ue4ss.com/dev/feature-overview/dumpers.html>
  - Live View: <https://docs.ue4ss.com/dev/feature-overview/live-view.html>
  - Fixing compatibility problems (AOB signatures):
    <https://docs.ue4ss.com/dev/guides/fixing-compatibility-problems.html>,
    <https://docs.ue4ss.com/dev/guides/fixing-compatibility-problems-advanced.html>
  - Custom game configs: <https://docs.ue4ss.com/custom-game-configs.html>
  - Lua API: <https://docs.ue4ss.com/dev/lua-api.html> and the
    `global-functions/` pages for `registerhook`, `executeingamethread`,
    `notifyonnewobject`, `findallof` and `staticfindobject`
  - C++ template: <https://github.com/bitonality/UE4SSCPPTemplate>
- Okaetsu — Palworld UE4SS fork and releases: <https://github.com/Okaetsu/RE-UE4SS>,
  <https://github.com/Okaetsu/RE-UE4SS/releases>
- Okaetsu — PalSchema docs: <https://okaetsu.github.io/PalSchema/docs/gettingstarted>,
  <https://okaetsu.github.io/PalSchema/docs/installation>
- UE4SS issue #1189, "UE4SS Path Issue for Wine/Proton":
  <https://github.com/UE4SS-RE/RE-UE4SS/issues/1189>

## Community

- Palworld modding wiki: <https://pwmodding.wiki/>, including
  [Workshop packaging](https://pwmodding.wiki/docs/developers/mod-publishing/workshop/packaging)
  and [PMK installation](https://pwmodding.wiki/docs/developers/palworld-modding-kit/installation).
  `/docs/developers` returned 404.
- Palworld Modding Kit: <https://github.com/localcc/PalworldModdingKit>
- Native Linux UE4SS port (RLDevDE): <https://www.curseforge.com/palworld/cpp-code-mods/ue4ss-linux-by-rl-dev-de>,
  source <https://github.com/XarminaEu/ue4ss-linux>
- Dumper-7: <https://github.com/Encryqed/Dumper-7>
- Palworld modding setup notes (gist): <https://gist.github.com/arawrshi/30cc62758a3286fd0fc633717aceff87>
- PalMods.gg guides (formats, PalSchema authoring, packaging): <https://www.palmods.gg/docs/authors/creating-mods/choose-a-format>
- palworld.wiki.gg game-file structure: <https://palworld.wiki.gg/wiki/Game_Files/Folder_Structure/Data_Tables>
- Steam discussion on UE4SS + Linux servers: <https://steamcommunity.com/app/1623730/discussions/0/680734801618110165/>
- CurseForge, "How to start modding Palworld 1.0": <https://blog.curseforge.com/how-to-start-modding-palworld-1-0/>

## Local (verified on this machine)

- `modules/ps-amity/`: the entire mod source, scripts, fixtures, `README.md` and `INSTALL.md`.
- `~/Gaming/Steam/steamapps/common/Palworld/`: the game install. Contains
  `Mods/PalModSettings.ini` and `Manifest_DebugFiles_Win64.txt`.
- `../palworld_data_parser/`: CUE4Parse extractor and `.usmap` files.
- `~/Dev/Dev/Modding_Projects/Palworld/BaseRadius/`: example Lua mod.
- `~/Documents/Game Modding/Palworld Ghidra/`: Ghidra project.
