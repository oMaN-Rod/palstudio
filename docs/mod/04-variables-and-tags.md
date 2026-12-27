# 4. Getting variables, enums, IDs and "tags"

## The mental model: Unreal reflection

Everything a mod can reach by name is described at runtime by Unreal's
reflection objects:

| Reflection object | What it describes | Palworld example |
|---|---|---|
| `UClass` | A class: its properties and functions. Actors, components and subsystems are all classes. | `/Script/Pal.PalPlayerState` |
| `UScriptStruct` | A plain struct type (a value, not an object). | `/Script/Pal.PalInstanceID`, `/Script/Pal.PalItemSlotId` |
| `UFunction` | A callable `UFUNCTION`, including its parameter list. | `/Script/Pal.PalIndividualCharacterParameter:GetLevel` |
| `UEnum` | A named enum. | `/Script/Pal.EPalPlayerInventoryType` |
| `FProperty` (`FIntProperty`, `FFloatProperty`, `FNameProperty`, `FStructProperty`, `FObjectProperty`, `FArrayProperty`, `FMapProperty`, `FEnumProperty`, `FBoolProperty`, …) | One field: name, type, size, offset. | `Level`, `HP`, `CharacterID` |
| **CDO** (Class Default Object, `Default__X`) | The default values for a class. | Editing it changes defaults for new instances. |
| `FName` | Interned string used for IDs and row names. | `"Kitsunebi"` |
| `FGuid` | 128-bit ID. | Player UID, pal `InstanceId` |

**Only reflected data is reachable this way.** Plain C++ members without
`UPROPERTY` are invisible. Reaching them needs offsets from reverse engineering
(see [02 §E](02-toolchain.md)), and those offsets break on every patch.

## Finding the names you need

Work through these in order of effort.

1. **Live View** (UE4SS GUI): search a class, click an instance, read and edit
   properties live, add watches. Use the "Has property" filter when you know a
   field name but not the class. This is the fastest way to learn.
2. **CXX header dump** (`Ctrl+H`): grep the `Pal*.hpp` headers for field and
   function names with their offsets. A Palworld modding note says the game's
   constants are found in the `Pal_*` CXX headers.
3. **`.jmap` / `.usmap` / object dump**: machine-readable, so write scripts
   against them.
4. **FModel**: DataTables and Blueprints *inside the pak*, such as
   `Pal/Content/Pal/DataTable/Character/DT_PalMonsterParameter`. This is where
   static game data lives. PalStudio's `data/json/` is already generated from
   it.
5. **Amity's probe** (`bun modules/ps-amity/tools/probe.ts`, needs the
   bridge running):
   - `reflect <path>`: the full property list (name, type, declared type, size,
     offset), the function list with parameters, and element structs of every
     `TArray` and `TMap` property. `includeSuper` defaults to on.
   - `find <text>`: every class or struct whose name contains the text. Capped
     at 400 matches.
   - `holder <TypeName>`: every class with a property whose *declared type*
     contains `TypeName`. This answers "who owns a `PalItemContainer`?".

   The code is in `mod/ops/reads/introspect.cpp`. It is the quickest way to answer
   reflection questions from a script, or from an agent, without the GUI.

## Reading and writing a property

**Lua:**
```lua
local ps = FindFirstOf("PalPlayerState")
if ps and ps:IsValid() then print(ps.PlayerUId.A) end
param.Level = 50            -- write
```
Wrap in `pcall` as the local `BaseRadius` mod does. A missing property throws.

**C++ (Amity pattern, `mod/unreal/values.hpp`):**
```cpp
FProperty* p = obj->GetPropertyByNameInChain(STR("Level"));        // by name, never by offset
if (auto* num = CastField<FNumericProperty>(p); num && !num->IsFloatingPoint()) {
    void* v = num->ContainerPtrToValuePtr<void>(obj);
    int64 level = num->GetSignedIntPropertyValue(v);
    num->SetIntPropertyValue(v, level + 1);                        // write
}
// object-typed member:
auto* op = CastField<FObjectPropertyBase>(prop);
UObject* child = op ? op->GetObjectPropertyValue(op->ContainerPtrToValuePtr<void>(obj)) : nullptr;
```

Rules Amity learned the hard way. Each appears as a code comment in Amity's
source.

- **Look up by name, with aliases**, as in `find_prop(obj, {STR("ContainerId"),
  STR("ContainerID")})`. Pocketpair renames and re-cases fields between patches.
- **Type-check with `CastField` before every read or write.** Check the size
  too, for example that a `Guid` struct is `sizeof(FGuid)`.
- **Weak object properties are not pointers.** `FWeakObjectProperty` stores an
  index and serial number. Reading one as an address crashes. `CastField<FObjectPropertyBase>`
  does not match them either. See `declared_type_name()` in `mod/unreal/reflect.hpp`.
- **`ContainerPtrToValuePtr` takes the container**, meaning the object or
  struct base, not an already-offset pointer. Passing a pre-offset pointer
  writes at double the offset, into the next field. See the `ParamBlock::value_of`
  comment.
- **Prefer the game's own setter `UFUNCTION`s to raw writes.**
  `SetPhysicalHealth`, `SetFullStomach`, `AddPassiveSkill`,
  `AddItem_ServerInternal` and similar keep derived state, saves and replication
  consistent. A raw field write can be overwritten next tick, or never reach
  clients.
- **Never hardcode offsets.** Palworld's engine edits are exactly why stock
  UE4SS needed a `MemberVariableLayout.ini`.

## Enums

Enums are looked up by name and converted to the underlying integer.
`UEnum::GetEnumNamesAsVector` gives pairs such as `("EPalPlayerInventoryType::Common", 0)`.
Amity accepts either the qualified or the short name (`enum_value_by_name`,
`set_enum_by_name`), so code never hardcodes the numeric value, which can
change. The enums Amity uses are `EPalItemOperationResult`,
`EPalPlayerInventoryType` and `EPalStatusPhysicalHealthType`. The save-side
equivalents (for example `EPalTribeID`) are read from the `.usmap` by
`palworld_data_parser`.

## "Tags": four different things share the word

1. **DataTable row names: Palworld's real IDs.** These are what you will use
   most. Every pal, item, skill, building and so on is a row keyed by an
   `FName`:
   - Pal species: `CharacterID` / `DT_PalMonsterParameter` row, such as
     `Kitsunebi` (Foxparks), `SheepBall`, `BlueThunderHorse`, `WeaselDragon`.
     Internal names differ from English names.
   - Items: `StaticItemId`. This is the `FName` parameter of
     `AddItem_ServerInternal`.
   - Passive skills and active skills (`Waza`): FName / enum IDs.
     `AddPassiveSkill`, `AddEquipWaza`.
   - PalStudio already ships all of these, generated, in `data/json/`
     (pals, items, skills, l10n). Use them as the lookup tables for any mod UI.
2. **Actor and component `Tags`** (`TArray<FName> Tags` on `AActor` /
   `UActorComponent`): standard UE. Read them like any property. Whether
   Palworld uses them meaningfully has not been checked.
3. **GameplayTags** (`FGameplayTag` / `FGameplayTagContainer`, a UE module):
   **this research found no evidence either way** of whether Palworld uses
   gameplay tags for its own systems. No public dump or mod mentions a Palworld
   tag list. To check in game:
   - `probe.ts holder GameplayTag` lists every class with a tag-typed property.
   - Live View → "Has property type" → `StructProperty`, then filter for
     `GameplayTag`.
   - In FModel, look for `Config/DefaultGameplayTags.ini` or `GameplayTag`
     DataTables in the pak.
4. **Workshop `Tags`** in `Info.json`: store categories only (see
   [01](01-mod-landscape.md)).

## IDs that connect live game state and save files

The same GUIDs appear in `Level.sav` (which PalStudio edits) and in the running
game (which Amity reads). That is what lets PalStudio line live objects up with
the save:

| ID | Live (reflection) | Save (`ps-core`) |
|---|---|---|
| Player UID | `PalPlayerState` → `PlayerUId` (`FGuid`) | Player save files and `CharacterSaveParameterMap` keys |
| Pal instance | `PalIndividualCharacterParameter` → `IndividualId` (`FPalInstanceID` = `{PlayerUId, InstanceId}`) | `CharacterSaveParameterMap` key |
| Container slot | `FPalCharacterSlotId` / `FPalItemSlotId` = `{FPalContainerId{FGuid ID}, int32 SlotIndex}` | Character and item container maps |
| Base / guild | `PalBaseCampModel`, `PalGroupGuildBase` → IDs | `BaseCampSaveData`, `GroupSaveDataMap` |

## Map of Palworld classes already in use (from PS Amity)

All `/Script/Pal.` unless noted. Every entry resolves on the build Amity was
last verified against, and the startup resolution report re-checks them on
every launch.

| Class / struct | Role | Members Amity uses |
|---|---|---|
| `PalUtility` (static library) | Global accessors; pass any world-context object (Amity uses a `PalPlayerController`). | `GetAllPlayerStates`, `GetCharacterManager`, `GetPalStorageDataByPlayerUID`, `GetNetworkTransmitterByPlayerCharacter`, `GetDatabaseCharacterParameter` |
| `PalPlayerController` / `PalPlayerState` | One per player. State holds UID, inventory and pal storage. | `PlayerState:GetPlayerController`, `PalPlayerState:GetInventoryData`, `Controller:K2_GetPawn` (Engine) |
| `PalCharacterManager` | Registry of every individual (pals and players). | `GetIndividualCharacterParameter`, `GetIndividualHandleFromCharacterParameter`, `CreateIndividualByFixedID` |
| `PalIndividualCharacterParameter` | **The per-pal data object**: level, HP, stomach, sanity, skills, work suitability. | `GetLevel`, `FullRecoveryHP`, `IsHPFullRecovered`, `IsDead`, `SetPhysicalHealth`, `SetFullStomach`, `GetMaxFullStomach`, `GetMaxSanityValue`, `AddPassiveSkill`, `RemovePassiveSkill`, `AddEquipWaza`, `ClearEquipWaza`, `SetWorkSuitabilityAddRank` |
| `PalIndividualCharacterSaveParameter` (struct) | The save-shaped payload of an individual. | Read for detail snapshots |
| `PalIndividualCharacterHandle` | Handle to an individual. | `TryGetIndividualParameter` |
| `PalIndividualCharacterSlot` | One slot in a pal container. | `GetHandle`, `GetSlotId`, `GetSlotIndex` |
| `PalPlayerDataPalStorage` | Palbox. | `GetPageNum`, `GetSlotsInPage`, `GetSlotBySlotIndex` |
| `PalOtomoHolderComponentBase` | Party ("otomo" = companion). | `GetOtomoIndividualHandle`, `AddOtomoHandleToFreeSlot` |
| `PalPlayerInventoryData` / `PalItemContainer` / `PalItemSlot` | Inventory. | `TryGetContainerFromInventoryType`, `AddItem_ServerInternal` |
| `PalDynamicItemDataBase` (+ `Weapon`, `Armor`, `PalEgg` variants) | Per-instance item data (durability, egg contents). | Read only |
| `PalNetworkTransmitter` → `PalNetworkItemComponent`, `PalNetworkCharacterContainerComponent` | Client→server RPC endpoints. | `RequestMove_ToServer`, `RequestDispose_ToServer`, `RequestSwap_ToServer_Rep`, `RequestEmptySlot_ToServer_Rep` |
| `PalDatabaseCharacterParameter` | Static species data access. | `SetupSaveParameter` |
| `PalBaseCampModel`, `PalGroupGuildBase`, `PalGuildInfo`, `PalGuildPlayerInfo` (struct) | Bases and guilds. | Found with `FindAllOf` |
| `PalMapObjectModel`, `PalMapObjectItemContainerModule` | Placed map objects and their storage. | Found with `FindAllOf` |

To get the full current list, run
`grep -rohE '"/Script/[^"]+"' modules/ps-amity/mod` (about 100 paths), or read
the `[PSAmity] resolve …` lines in `UE4SS.log`.
