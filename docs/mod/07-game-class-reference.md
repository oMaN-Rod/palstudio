# 7. Game class reference: dumps, verification, and what we found

Everything here was **verified locally on 2026-12-07** against Palworld Steam
build **25246127**, UE4SS `2281fa31` (zDev), under Proton. Class and field
names are quoted from the UE4SS dumps. The dumps themselves are derived from
Pocketpair's game: keep them **outside the repo**
(`~/Dev/Dev/Coding_Projects/PalModding/dumps/<buildid>/` on this machine) and
never commit them.

## 1. Making the dumps

1. Load into a world (base, party out). The class headers do not care, but the
   object dump only lists what is loaded at that moment.
2. In the UE4SS window: **Ctrl+H** (C++ headers → `ue4ss/CXXHeaderDump/`) and
   **Ctrl+J** (object dump → `ue4ss/UE4SS_ObjectDump.txt`). The Dumpers tab has
   the same buttons.
3. Close the game and copy both into `dumps/<buildid>/`. The build id is
   `"buildid"` (the first one) in `steamapps/appmanifest_1623730.acf`.
4. Redo this after every Palworld update.

Sizes for build 25246127: 1,712 header files (14 MB), object dump 51 MB.
`CXXHeaderDump/Pal.hpp` (≈39k lines) is the reference to search: every native
Palworld class with its variables (and offsets) and functions.

## 2. Is the dump complete? (`tools/dumpcheck.py`)

`modules/ps-amity/tools/dumpcheck.py <dump dir>` cross-checks the header dump
against the object dump, name by name. Result for build 25246127:

| `/Script/Pal` | In memory | In headers |
|---|---|---|
| Classes | 2,024 | 2,024 |
| Structs | 1,055 | 1,055 |
| Enums | 478 | 478 |
| Variables | 12,597 | 12,597 |
| Functions | 10,310 | 10,310 |

What that does and does not prove:

- **Native classes are complete.** Unreal registers every reflected native type
  when the game module loads, before the title screen, so nothing in
  `/Script/Pal` can be "not loaded yet". Both dumps come from the same UE4SS
  walk, so the check proves the headers dropped nothing. For an independent
  check, dump a `.usmap` (Ctrl+Num6) and open the paks with it in FModel: an
  asset using a field the mappings lack fails to parse.
- **Non-reflected C++ members are invisible to every dumper.** 195 Pal
  classes/structs have unexplained gaps ≥ 8 bytes between variables (19,382
  bytes in total). Reaching those needs raw offsets from Ghidra/IDA, which break
  every patch. Look for a reflected `Get…` function first.
- **Blueprint classes (`/Game/...`) are partial:** only those loaded at dump
  time (1,309 here). For all of them set `LoadAllAssetsBeforeGeneratingCXXHeaders = 1`
  (slow, RAM-heavy, may crash) or browse them in FModel.
- **DataTable rows are not classes.** Items, Pal stats, drop tables: FModel.

Header naming quirks to know when grepping: classes carry a `U`/`A` prefix,
interfaces `I`, structs `F`, and deprecated classes appear as
`UDEPRECATED_<Name>` while their object path is `/Script/Pal.<Name>`.

## 3. Does Amity still resolve? (`tools/namecheck.py`)

`modules/ps-amity/tools/namecheck.py <dump dir>` checks every game name Amity
looks up (object paths, `{STR("A"), STR("B")}` alias groups, direct
`GetPropertyByNameInChain`/`FindAllOf` lookups) against the object dump,
offline. An alias group passes when any alias exists. Exit status 1 on any miss.

Build 25246127: **59 object paths and 116 name lookups, 0 missing.** Run it
before launching a new game build; the mod's startup resolution report is the
live confirmation.

Build 27405241 (Palworld v1.1), checked 2026-12-26 without a dump, by decoding
the reflection tables inside `Palworld-Win64-Shipping.exe`: all 59 object paths
and 116 name lookups are present, and all 39 function signatures in
`mod/checks/signature_check.cpp` (Amity 0.3.2) match, including the 904-byte
save parameter (880 before v1.1). None of the class or struct properties Amity
uses changed type. This is a static check; a live run on v1.1 is still to do, and
so is a fresh dump. The rest of this page still describes build 25246127.

## 4. Reading a character's stats (the PalPeek chain)

```
APalPlayerCharacter (: APalCharacter)
 └ CharacterParameterComponent   UPalCharacterParameterComponent*   (APalCharacter 0x0630)
    └ IndividualParameter         UPalIndividualCharacterParameter*  (component 0x0178)
       ├ IndividualId             FPalInstanceID
       └ SaveParameter            FPalIndividualCharacterSaveParameter, inline struct (0x03D0)
          ├ CharacterID FName · Level uint8 · Rank uint8 · Exp int64 · NickName FString
          ├ Hp / MaxHP / ShieldHP / MP   FFixedPoint64 { int64 Value }  — real value × 1000
          ├ Talent_HP/Melee/Shot/Defense uint8 · Rank_HP/Attack/Defence/CraftSpeed uint8
          ├ EquipWaza / MasteredWaza TArray<EPalWazaID> · PassiveSkillList TArray<FName>
          └ OwnerPlayerUId FGuid · OldOwnerPlayerUIds TArray<FGuid>
```

Offsets are for orientation only: code goes by name. The object hops use
`GetValuePtrByPropertyNameInChain<UObject*>`; the struct hop needs the
`FStructProperty` (`CastField`), `ContainerPtrToValuePtr<void>` for its memory
and `GetStruct()->GetPropertyByNameInChain` for its fields. A working example is
the PalPeek mod in the PalModding workspace (F7 → logs level, HP, EXP; reads on
the game thread via an engine-tick callback).

Useful `UPalIndividualCharacterParameter` delegates (hook targets):
`OnUpdateLevelDelegate`, `OnUpdateHPDelegate`, `OnAddExpDelegate`,
`OnDeadParameterDelegate`, `OnUpdateNickNameDelegate`.

## 5. Player UIDs

The dump has **105 reflected variables** holding a player UID
(`grep -n 'PlayerU[Ii]d' Pal.hpp`). Most are runtime-only (chat, arena, guild
request flows). The identity types:

- **`FPalInstanceID`** `{ FGuid PlayerUId; FGuid InstanceId; FString DebugName; }`
  keys every character: `CharacterSaveParameterMap` in the save,
  `UPalIndividualCharacterParameter.IndividualId` live.
- **`APalPlayerState.PlayerUId`** is a player's UID in the running game.
  (Also `OverridePlayerUIdFromClient`, `LoginTryingPlayerUId_InServer`.)

Every field PalStudio's cross-player swap rewrites
(`modules/ps-core/src/domain/uid_swap.rs`) has a reflected counterpart. Lines
are `Pal.hpp` for build 25246127:

| PalStudio swaps (save) | Live class / variable | `Pal.hpp` line |
|---|---|---|
| player `.sav` `SaveData.PlayerUId`, `IndividualId` | `FPalWorldPlayerSaveData.PlayerUId`, `.IndividualId` | 9089 |
| character map key | `FPalInstanceID.PlayerUId` | 4050 |
| pal `OwnerPlayerUId`, `OldOwnerPlayerUIds` | `FPalIndividualCharacterSaveParameter` | 3936 |
| structure `build_player_uid` | `UPalMapObjectModel.BuildPlayerUId` | 28011 |
| chest/booth `private_lock_player_uid` | `UPalMapObjectItemChestModel` / `ItemBoothModel` / `PalBoothModel.PrivateLockPlayerUId` | 27647 |
| booth trade `seller_player_uid` | `FPalItemBoothTradeInfo.SellerPlayerUId` (also `FPalPalBoothTradeInfo`) | 4276 |
| death drop / death storage `owner_player_uid` | `UPalMapObjectDeathDroppedCharacterModel` / `DeathPenaltyStorageModel.OwnerPlayerUId` | 26913 / 26926 |
| drop item / egg `pickupable_player_uid` | `UPalMapObjectPickable{Item,Character}ModelBase.PickupablePlayerUid` | 28728 / 28712 |
| signboard `last_modified_player_uid` | `UPalMapObjectSignboardModel.LastModifiedPlayerUid` | 29050 |
| guild admin, member `player_uid` | `UPalGroupGuild.AdminPlayerUId`, `FPalGuildPlayerInfoRepInfo.PlayerUId` | 23492 / 3795 |

Save names are not always the game's names: PalStudio decodes `RawData` byte
blobs into its own snake_case fields, so map by meaning, not by spelling.

**Possible gap in the swap (not yet checked on a real save):**
`FPalWorldSaveData.CharacterParameterStorageSaveData.StoredParameterInfoSaveData[]`
(`FPalCharacterStoredParameterInfoSaveData`, line 1745) is part of `Level.sav`
and carries `LostPlayerUId` and an `FPalInstanceID`; its pals carry their own
`OwnerPlayerUId`. Nothing in `ps-core` reads it. Live, it is
`UPalCharacterParameterStorageSubsystem.StoredParameterInfoMap`.
`LastNickNameModifierPlayerUid` is also unswapped, but it only records who
renamed a pal.

UID lookups worth exposing through Amity (`UPalUtility`):
`GetPlayerStateByPlayerUid`, `GetPlayerCharacterByPlayerUID`,
`GetPlayerControllerByPlayerUId`, `GetGuildByPlayerUId`,
`GetMoneyDataByPlayerUID`, `GetDimensionStorageDataByPlayerUID`.

Developer leftovers, probably inert in the shipping build *(unverified)*:
`APalPlayerState.Debug_SetOverridePlayerUID`,
`UPalNetworkPlayerComponent.Dev_SetOverridePlayerUID_ToServer`,
`UPalUtility.GetOverrideLoginPlayerUId`.

Swapping UIDs live is not recommended: the game keys many maps by UID and
replicates them, so changing one copy desyncs the rest. Keep the swap a save
edit (server stopped) and use Amity to read live UIDs.
