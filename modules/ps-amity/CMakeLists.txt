cmake_minimum_required(VERSION 3.22)
project(PSAmity CXX)

file(GLOB AMITY_IXWS_SOURCES third_party/IXWebSocket/ixwebsocket/*.cpp)
add_library(amity-ixws STATIC ${AMITY_IXWS_SOURCES})
target_include_directories(amity-ixws PUBLIC third_party/IXWebSocket)
target_compile_features(amity-ixws PRIVATE cxx_std_17)
target_compile_definitions(amity-ixws PRIVATE _WIN32_WINNT=0x0A00 _CRT_SECURE_NO_WARNINGS)
target_link_libraries(amity-ixws PUBLIC ws2_32 shlwapi crypt32)

file(GLOB AMITY_CORE_SOURCES core/src/*.cpp)
add_library(AmityCore STATIC ${AMITY_CORE_SOURCES})
target_include_directories(AmityCore PUBLIC core/include third_party)
target_compile_features(AmityCore PUBLIC cxx_std_20)
target_compile_definitions(AmityCore PRIVATE _WIN32_WINNT=0x0A00)
target_link_libraries(AmityCore PUBLIC amity-ixws bcrypt version)

file(GLOB AMITY_TEST_SOURCES core/tests/*.cpp)
enable_language(RC)
# mod/checks/signature_check.cpp is Unreal-free by design, so the write-op signature table is
# covered by the core suite instead of only being exercised inside the game.
add_executable(AmityCoreTests ${AMITY_TEST_SOURCES} core/tests/ue4ss_version.rc mod/checks/signature_check.cpp)
target_include_directories(AmityCoreTests PRIVATE mod)
target_link_libraries(AmityCoreTests PRIVATE AmityCore)
target_compile_definitions(AmityCoreTests PRIVATE
    AMITY_FIXTURES_DIR="${CMAKE_CURRENT_SOURCE_DIR}/fixtures")

# The UE4SS mod. Includes are relative to mod/ (e.g. "unreal/reflect.hpp").
add_library(PSAmity SHARED
    # entry: UE4SS entry points and the bridge lifecycle
    mod/entry/dllmain.cpp
    mod/entry/amity_mod.cpp
    # runtime: game-thread pump and op routing
    mod/runtime/game_thread.cpp
    mod/runtime/game_executor.cpp
    # unreal: reflection, value and ProcessEvent helpers
    mod/unreal/reflect.cpp
    mod/unreal/game_call.cpp
    # checks: startup resolution report and the signature tables
    mod/checks/resolution_report.cpp
    mod/checks/signature_check.cpp
    # ops: capability gating, read ops, write ops
    mod/ops/capabilities.cpp
    mod/ops/reads/players.cpp
    mod/ops/reads/pals.cpp
    mod/ops/reads/inventory.cpp
    mod/ops/reads/guild.cpp
    mod/ops/reads/introspect.cpp
    mod/ops/reads/amity_info.cpp
    mod/ops/commands/pal_heal.cpp
    mod/ops/commands/pal_edit.cpp
    mod/ops/commands/pal_slot.cpp
    mod/ops/commands/player_edit.cpp
    mod/ops/commands/guild_edit.cpp
    mod/ops/commands/item_set_slot.cpp
)
target_include_directories(PSAmity PRIVATE mod)
target_compile_features(PSAmity PRIVATE cxx_std_23)
target_compile_definitions(PSAmity PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN)
target_link_libraries(PSAmity PUBLIC UE4SS)
target_link_libraries(PSAmity PRIVATE AmityCore)
set_target_properties(PSAmity PROPERTIES OUTPUT_NAME "PSAmity")
