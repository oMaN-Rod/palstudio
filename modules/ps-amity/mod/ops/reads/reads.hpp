#pragma once

// Read ops: one snapshot_* per wire op, dispatched by runtime/game_executor.cpp.

#include <amity/game_port.hpp>

#include <Unreal/UObject.hpp>
#include <Unreal/UnrealCoreStructs.hpp>

#include <nlohmann/json.hpp>

namespace amity_rt
{
amity::GameResponse snapshot_players();
amity::GameResponse snapshot_pals(const nlohmann::json& args);
amity::GameResponse snapshot_pal_detail(const nlohmann::json& args);
amity::GameResponse snapshot_inventory(const nlohmann::json& args);
amity::GameResponse snapshot_guild(const nlohmann::json& args);
amity::GameResponse snapshot_guilds(const nlohmann::json& args);
amity::GameResponse snapshot_base_pals(const nlohmann::json& args);
amity::GameResponse snapshot_guild_containers(const nlohmann::json& args);
amity::GameResponse snapshot_reflect(const nlohmann::json& args);
void check_ue4ss_version_at_startup();
amity::GameResponse snapshot_build_info();
amity::GameResponse snapshot_loaded_mods();

// Guild lookups (ops/reads/guild.cpp), also used by commands.
RC::Unreal::UObject* guild_by_id(const RC::Unreal::FGuid& guild_id);
RC::Unreal::UObject* guild_info_for(const RC::Unreal::FGuid& guild_id);
}
