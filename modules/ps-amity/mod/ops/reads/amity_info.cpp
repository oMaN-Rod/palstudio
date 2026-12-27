#include "ops/reads/reads.hpp"

#include "entry/amity_mod.hpp"
#include "unreal/values.hpp"

#include <amity/mod_paths.hpp>
#include <amity/ue4ss_version.hpp>

#include <DynamicOutput/DynamicOutput.hpp>
#include <Mod/CppMod.hpp>
#include <Mod/LuaMod.hpp>
#include <UE4SSProgram.hpp>
#include <Unreal/UnrealVersion.hpp>

#include <algorithm>
#include <cwctype>
#include <map>
#include <string>

using namespace amity_rt::snap;

namespace
{
const int kModuleAnchor = 0;

const auto& running_ue4ss_version()
{
    static const auto version = amity::read_module_version(L"UE4SS.dll");
    return version;
}

const std::string& loaded_mods_unavailable_reason()
{
    static const std::string reason = []() -> std::string {
        const auto& version = running_ue4ss_version();
        if (version && amity::build_shas_match(version->build, UE4SS_LIB_BUILD_GITSHA))
        {
            return {};
        }
        const std::string build = version && !version->build.empty() ? version->build : "unknown";
        const std::string mismatch = "Loaded mod enumeration requires UE4SS build " UE4SS_LIB_BUILD_GITSHA
                                     ". Running build is " + build;
        RC::Output::send<RC::LogLevel::Warning>(STR("[PSAmity] {}\n"), amity_rt::widen(mismatch));
        return mismatch;
    }();
    return reason;
}

bool has_component(const std::filesystem::path& path, std::wstring_view wanted)
{
    for (const auto& part : path)
    {
        std::wstring text = part.wstring();
        std::transform(text.begin(), text.end(), text.begin(), [](wchar_t c) { return static_cast<wchar_t>(std::towlower(c)); });
        if (text == wanted)
        {
            return true;
        }
    }
    return false;
}
} // namespace

namespace amity_rt
{
void check_ue4ss_version_at_startup()
{
    (void)loaded_mods_unavailable_reason();
}

amity::GameResponse snapshot_build_info()
{
    const std::filesystem::path config = amity::config_path_beside_module(&kModuleAnchor);
    const std::filesystem::path game_executable = amity::game_executable_path();
    amity::GameResponse response;
    response.data = {
        {"gameVersion", nullptr},
        {"engineVersion", std::to_string(RC::Unreal::Version::Major) + "." + std::to_string(RC::Unreal::Version::Minor)},
        {"ue4ssCompiledBuild", UE4SS_LIB_BUILD_GITSHA},
        {"amityVersion", AMITY_VERSION},
        {"platform", has_component(game_executable, L"wingdk") ? "wingdk" : "win64"},
        {"ue4ssMode", has_component(config, L"nativemods") ? "workshop" : "standard"},
    };
    if (const auto& version = running_ue4ss_version())
    {
        response.data["ue4ssVersion"] = version->version;
        if (!version->build.empty())
        {
            response.data["ue4ssBuild"] = version->build;
        }
    }
    return response;
}

amity::GameResponse snapshot_loaded_mods()
{
    const auto& reason = loaded_mods_unavailable_reason();
    if (!reason.empty())
    {
        return amity::GameResponse::fail("capability_unavailable", reason);
    }

    struct Loaded
    {
        bool enabled = false;
        bool has_lua = false;
        bool has_dll = false;
    };
    std::map<std::string, Loaded> by_name;
    for (const auto& mod : RC::UE4SSProgram::get_program().m_mods)
    {
        Loaded& loaded = by_name[to_utf8(std::wstring(mod->get_name()))];
        loaded.enabled = loaded.enabled || mod->is_started();
        loaded.has_lua = loaded.has_lua || dynamic_cast<RC::LuaMod*>(mod.get()) != nullptr;
        loaded.has_dll = loaded.has_dll || dynamic_cast<RC::CppMod*>(mod.get()) != nullptr;
    }
    nlohmann::json list = nlohmann::json::array();
    for (const auto& [name, loaded] : by_name)
    {
        list.push_back({{"name", name}, {"enabled", loaded.enabled}, {"hasLua", loaded.has_lua}, {"hasDll", loaded.has_dll}});
    }
    amity::GameResponse response;
    response.data = {{"ue4ss", list}};
    return response;
}
} // namespace amity_rt
