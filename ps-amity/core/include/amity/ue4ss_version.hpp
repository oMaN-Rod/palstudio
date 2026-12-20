#pragma once

#include <optional>
#include <string>
#include <string_view>

namespace amity {

struct Ue4ssVersion {
    std::string version;
    std::string build;
};

std::optional<Ue4ssVersion> read_module_version(const wchar_t* module_name);
bool build_shas_match(std::string_view first, std::string_view second);

}
