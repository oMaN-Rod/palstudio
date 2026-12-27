# Palworld modding — research notes

Research gathered on 2026-12-07 to get from "knows nothing about Palworld
modding" to "can start writing a UE4SS C++ (DLL) mod and extend PS Amity".
It started as research only. Since then (same day) UE4SS has been installed,
test mods and PS Amity have been built on Linux, and the game has been dumped:
[07](07-game-class-reference.md) records those verified results. Where a claim
comes from a single community source, or could not be checked, it is marked
*(unverified)*.

## Reading order

| # | File | What it answers |
|---|---|---|
| 1 | [01-mod-landscape.md](01-mod-landscape.md) | What kinds of Palworld mod exist, which one to use for what, and how the 1.0 mod loader and Steam Workshop install them. |
| 2 | [02-toolchain.md](02-toolchain.md) | Every tool needed: UE4SS (Palworld build), the C++ build chain, dumpers, Live View, asset tools, reverse-engineering tools, and what is already on this machine. |
| 3 | [03-cpp-mod-anatomy.md](03-cpp-mod-anatomy.md) | What a UE4SS C++ mod is made of: project layout, entry points, lifecycle, threads, hooks, finding objects, calling game functions. |
| 4 | [04-variables-and-tags.md](04-variables-and-tags.md) | How to find and read or write game variables, enums, IDs and "tags", plus a map of the Palworld classes PS Amity already uses. |
| 5 | [05-ps-amity.md](05-ps-amity.md) | How PS Amity, PalStudio's bridge mod, is built, its threading and protocol, the end-to-end path Palworld ⇄ Amity ⇄ PalStudio (UI messages → ops), its safety nets, and the gaps found. |
| 6 | [06-getting-started.md](06-getting-started.md) | A concrete first-steps plan for this Linux + Proton machine, its progress, and the open questions. |
| 7 | [07-game-class-reference.md](07-game-class-reference.md) | Verified against the live game: how to dump, proof the dump is complete, Amity's name check, the character-stats chain, and every player-UID field mapped to PalStudio's UID swap. |
| — | [sources.md](sources.md) | Every external source used. |

## The short version

- **Palworld is an Unreal Engine 5.1 game.** Almost everything a mod does goes
  through Unreal's *reflection system*: classes, structs, functions, properties
  and enums that the engine can look up **by name at runtime**. Learning to
  find those names is most of the job.
- **UE4SS** (Unreal Engine Scripting System) is the injector and mod runtime.
  It loads through a proxy `dwmapi.dll`, finds the engine's internals, and hosts
  Lua mods and C++ DLL mods. Palworld needs a **Palworld-specific UE4SS build**
  from Okaetsu's fork, because Pocketpair changed engine internals in 0.4.1.5.
- **A C++ mod is a DLL** that exports `start_mod()` and `uninstall_mod()` and
  subclasses `RC::CppUserModBase`. It is built **against UE4SS's own source**,
  with MSVC on Windows, or cross-compiled from Linux.
- **PS Amity is one of these.** `modules/ps-amity/` is a working, test-backed
  example of nearly every technique in these notes. Read its code alongside
  these notes.
- **Getting variables means asking reflection.** Use `StaticFindObject` for a
  class or function by path, `FindAllOf` for live instances, and
  `GetPropertyByNameInChain` to get a property. Never hardcode memory offsets,
  because Palworld patches move them.
- **Discovering names:** use UE4SS **Live View** (an in-game object browser),
  the **header, `.usmap` and object dumpers**, **FModel** for DataTables, and
  Amity's own `probe.ts reflect / find / holder`.
- **Palworld 1.0 added an official mod loader** (Options → Mod Management) and
  Steam Workshop support. It is Windows only and marked experimental. It deploys
  UE4SS, Lua, PalSchema, LogicMods and Paks. Pocketpair's own docs never mention
  native C++ DLL mods.

## Confidence legend

- **Verified locally:** read from this repo, the local Palworld install, or
  sibling tools on this machine.
- **Documented:** taken from official docs: UE4SS docs, Pocketpair's
  PalworldModUploader repo, Okaetsu's release notes, the PalSchema docs.
- **(unverified):** a single community post or an inference. Test it before
  relying on it.

## Related in-repo docs

- [`modules/ps-amity/README.md`](../../modules/ps-amity/README.md) and
  [`INSTALL.md`](../../modules/ps-amity/INSTALL.md): build, install,
  configuration and security of the bridge.
- [`.skills/palstudio-mods-amity/SKILL.md`](../../.skills/palstudio-mods-amity/SKILL.md):
  PalStudio's mod manager, frameworks and the Amity bridge from the
  PalStudio side.
- [`docs/Arch/overview.md`](../Arch/overview.md): where the bridge sits in
  PalStudio.
