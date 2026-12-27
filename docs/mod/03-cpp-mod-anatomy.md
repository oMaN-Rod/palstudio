# 3. Anatomy of a UE4SS C++ (DLL) mod

Sources: the UE4SS docs ("Creating a C++ mod", "Installing a C++ mod") and
**PS Amity's source**, which compiles against UE4SS commit
`30afe5fff94a94c2313e220b2002059a080da9a0` (UE4SS 4.0.0) since Amity 0.3.2,
and against `2281fa311e417b1dfddedbcd49972d764fddb244` before that. Anything
shown from Amity is known to compile against the current pin. Anything marked *(verify in headers)* is
API we expect exists but have not opened. Check it in the pinned checkout's
`UE4SS/include/` and `deps/first/Unreal/include/`.

## 1. Project layout

A C++ mod is never built standalone. It is a CMake subdirectory **beside**
UE4SS's source, and it links the `UE4SS` target. That is how it gets every
`<Unreal/...>` header and the ABI it must match.

```
amity-build/                  ← Windows workspace (scripts/setup-workspace.ps1 makes this)
├── CMakeLists.txt            ← add_subdirectory(RE-UE4SS); add_subdirectory(PSAmity)
├── RE-UE4SS/                 ← Okaetsu fork, branch "palworld", pinned commit
└── PSAmity/  → junction to modules/ps-amity
    └── CMakeLists.txt        ← add_library(PSAmity SHARED …); target_link_libraries(PSAmity PUBLIC UE4SS)
```

Any folder with that shape works. The Linux workspace on this machine,
`~/Dev/Dev/Coding_Projects/PalModding/`, holds RE-UE4SS directly, pulls
Amity in with `add_subdirectory(<repo>/modules/ps-amity PSAmity)` (no
junction), and adds one subdirectory per personal mod.

The mod **must** be built against the same UE4SS version the player runs.
A DLL built against one UE4SS commit and loaded by another can crash on ABI
drift. This is why Okaetsu's release names a target commit, `30afe5f`, for
DLL mods.

## 2. Entry points

UE4SS loads `Mods/<Name>/dlls/main.dll` and calls two exported C functions.
This is Amity's real `mod/entry/dllmain.cpp`:

```cpp
#define AMITY_API __declspec(dllexport)
extern "C"
{
    AMITY_API RC::CppUserModBase* start_mod() { return new AmityMod(); }
    AMITY_API void uninstall_mod(RC::CppUserModBase* mod) { delete mod; }
}
```

## 3. The mod class and its lifecycle

```cpp
#include <Mod/CppUserModBase.hpp>
#include <DynamicOutput/DynamicOutput.hpp>

class MyMod : public RC::CppUserModBase {
public:
    MyMod() {
        ModName = STR("MyMod"); ModVersion = STR("0.1.0");
        ModDescription = STR("…"); ModAuthors = STR("…");
        // Runs when the DLL loads: Unreal is NOT ready yet. Don't touch UObjects here.
    }
    ~MyMod() override { /* stop threads, unhook, clean up files */ }

    auto on_unreal_init() -> void override {
        // UE4SS has found GUObjectArray/FName etc.; reflection lookups work now.
        // The game world is usually NOT loaded yet (main menu at best).
    }
    auto on_update() -> void override {
        // Called repeatedly by UE4SS — NOT on the game thread (see §4).
    }
};
```

- Amity overrides `on_unreal_init` and `on_update`. The base class also
  declares others, such as `on_program_start`, `on_ui_init` (needed if you
  draw a UE4SS GUI tab) and Lua-related hooks *(verify in headers:
  `Mod/CppUserModBase.hpp`)*.
- **Logging** uses `std::format`-style placeholders and wide strings. It goes
  to `UE4SS.log` and the GUI console:
  `Output::send<LogLevel::Verbose>(STR("[MyMod] value = {}\n"), x);`
  The levels used in Amity are `Verbose` and `Error`.
- **Config files beside the DLL.** Amity locates its own folder from a static
  address inside the module (`config_path_beside_module(&kModuleAnchor)` in
  `core/src/mod_paths.cpp`), then reads `PSAmity.ini` there.

## 4. Threads: the rule that keeps you from crashing

**Touch UObjects only on the game thread.** UE4SS's `on_update` does not run
on the game thread. Amity treats it only as a watchdog. Real work runs inside an
**engine-tick hook**. This is from `mod/runtime/game_thread.cpp`:

```cpp
Hook::FCallbackOptions opts{}; opts.bReadonly = true;
opts.OwnerModName = STR("PSAmity"); opts.HookName = STR("GameThreadPump");

Hook::RegisterEngineTickPostCallback(
    [](Hook::TCallbackIterationData<void>&, UEngine*, float /*dt*/, bool) {
        /* runs on the game thread once per frame — safe to touch UObjects */
    }, opts);

Hook::RegisterLoadMapPreCallback (…);  // world about to be torn down → stop using cached objects
Hook::RegisterLoadMapPostCallback(…);  // new world ready
```

Amity's whole design follows from this:

```
network thread (IXWebSocket)  ──push──►  CommandQueue  ──drain(4 per tick, 2 ms budget)──►  game thread
        ▲                                                                                          │
        └──────────────────── future/promise result (with timeout) ◄──────────────────────────────┘
```

Other threading rules from the docs:

- Lua's `ExecuteInGameThread(fn)` is the Lua equivalent of the tick pump.
- Okaetsu's release notes call `LoopAsync` unsafe and say to use
  `LoopInGameThreadWithDelay` instead.
- **Map loads destroy the world.** `FindAllOf` can still return the previous
  world's actors while they wait for garbage collection. Amity's
  `object_is_live()` rejects objects flagged `Unreachable`, `PendingKill`,
  `PendingConstruction`, `RF_ClassDefaultObject`, `RF_BeginDestroyed` or
  `RF_FinishDestroyed`, and it refuses all work while a LoadMap is in progress.

## 5. Finding things

| Need | C++ (as used in Amity) | Lua |
|---|---|---|
| A class, struct, enum or function by full path | `UObjectGlobals::StaticFindObject<UClass*>(nullptr, nullptr, STR("/Script/Pal.PalPlayerState"))` | `StaticFindObject("/Script/Pal.PalPlayerState")` |
| Every live instance of a class | `std::vector<UObject*> v; UObjectGlobals::FindAllOf(STR("PalPlayerState"), v);` (**short** name, slow: full GUObjectArray pass) | `FindAllOf("PalPlayerState")` |
| Iterate everything | `UObjectGlobals::ForEachUObject([](UObject* o, int32, int32){ …; return LoopAction::Continue; })` | `ForEachUObject(fn)` |
| Be told when an object is created | *(verify in headers)* | `NotifyOnNewObject("/Script/Pal.PalPlayerCharacter", fn)` (subclasses included; return `true` to unregister) |
| A property on an object | `obj->GetPropertyByNameInChain(STR("Level"))` | `obj.Level` |
| Iterate a type's properties or functions | `TFieldRange<FProperty>(type, EFieldIterationFlags::IncludeSuper)`, `TFieldRange<UFunction>(klass, …)` | — |
| Type check | `Cast<UClass>(o)`, `CastField<FStructProperty>(prop)`, `klass->IsChildOf(other)` | `obj:IsA(cls)` |

Path syntax:

- Native class: `/Script/<Module>.<Class>`. Palworld's own module is **`Pal`**,
  so `/Script/Pal.PalUtility`.
- Native function: `/Script/<Module>.<Class>:<Function>`, for example
  `/Script/Pal.PalUtility:GetAllPlayerStates`.
- Blueprint class: `/Game/Pal/Blueprint/…/BP_Foo.BP_Foo_C`. The `_C`
  suffix marks the generated class.
- `FindAllOf` takes the **short** name with no `U` or `A` prefix:
  `PalPlayerState`, not `APalPlayerState`.

## 6. Calling game functions (`ProcessEvent`)

Any `UFUNCTION` can be called by name through reflection:
`target->ProcessEvent(fn, params_buffer)`. The buffer must match the
function's parameter layout exactly, with return value and out-params included.

**Fragile way:** a hand-written struct that mirrors the parameters. Amity uses
this only for simple engine functions:

```cpp
struct GetAllPlayerStatesParams { UObject* WorldContextObject{}; TArray<UObject*> OutPlayerStates{}; };
```

**Robust way:** build the buffer from the function's own reflection data. This
is Amity's `ParamBlock` (`mod/unreal/game_call.hpp`):

1. Size the buffer with `fn->GetPropertiesSize()`, capped at 4096.
2. For each `CPF_Parm` property, call `InitializeValue_InContainer`.
3. Look up parameters **by name**, with aliases to survive renames. Use
   `set_integral`, `set_enum_by_name`, `name_at` and `guid_at`, each of which
   type-checks with `CastField` first.
4. Call `invoke(target)`, which runs `ProcessEvent`. The destructor calls
   `DestroyValue_InContainer` in reverse order.

Amity also **verifies every write function's signature before first use.**
`mod/checks/signature_check.cpp` holds a table of expected `{name, property type,
size}` for each parameter, such as `AddItem_ServerInternal(StaticItemId:
NameProperty 8, Count: IntProperty 4, …)`. If the running game disagrees, that
operation reports `capability_unavailable` and is never called with a wrong
stack. Copy this pattern for any function you call with a hand-shaped buffer.

**Hooking UFunctions (intercept instead of call):**

- Lua: `RegisterHook("/Script/Engine.PlayerController:ClientRestart", function(Context, Param1, …) … end)`.
  Each argument is a `RemoteUnrealParam`; use `:get()` and `:set(v)`. For a
  `/Script/` path the first callback is the pre-hook and an optional second is
  the post-hook. For `/Game/` (Blueprint) functions the callback runs post only.
  A non-nil return value overrides the original return value.
- C++: candidates are `UObjectGlobals::RegisterHook`, `UFunction` pre/post
  hook registration, and `Hook::Register…ProcessEvent…` callbacks *(verify in
  headers)*. Amity does not hook any UFunction today. It only calls them, plus
  the engine-tick and LoadMap hooks above.

## 7. Server authority

Palworld runs client/server even in single player. Edits must happen where the
data is authoritative. Amity works out its mode with
`KismetSystemLibrary:IsStandalone / IsDedicatedServer / IsServer` and gets
`solo`, `dedicated`, `coop_host` (all authoritative) or `coop_client`
(read-limited; writes refused with `not_authoritative`). Functions named
`*_ToServer` / `*_ServerInternal` are the game's own client→server RPCs and
server-side entry points. Amity calls them, for example
`PalNetworkItemComponent:RequestMove_ToServer`, instead of poking raw
memory, so the game's own validation and replication still run.

## 8. Packaging and enabling

```
Mods/<YourMod>/
├── dlls/main.dll        (UE4SS also accepts <YourMod>.dll if main.dll is absent)
├── enabled.txt          (empty file = enabled; or add "<YourMod> : 1" to Mods/mods.txt,
│                         ABOVE "Keybinds : 1" — mods.txt gives load order, enabled.txt doesn't)
└── <your config / notices>
```

Amity's `scripts/package-mod.ps1` builds exactly this, plus `PSAmity.ini` and
`THIRD_PARTY_NOTICES.md`. The version comes from `AMITY_VERSION` in
`mod/entry/amity_mod.hpp`.

## 9. Keep the testable half Unreal-free

Amity splits into `core/` (no Unreal headers: protocol, auth/HMAC, config,
queue, endpoint file, item-slot planning) and `mod/` (Unreal glue). `core/` is
unit-tested with doctest as the `AmityCoreTests` target, against JSON fixtures
in `fixtures/`, with no game needed. `mod/checks/signature_check.cpp` is deliberately
Unreal-free, so the signature table is tested too. Do the same for any new mod.
