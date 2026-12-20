#include <amity/ue4ss_version.hpp>

#include <windows.h>
#include <winver.h>

#include <algorithm>
#include <cctype>
#include <format>
#include <iterator>
#include <vector>

namespace amity {
namespace {

bool is_hex(unsigned int c) {
    return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F');
}

template <typename Char>
bool is_build_sha(std::basic_string_view<Char> sha) {
    return sha.size() >= 7 && sha.size() <= 40 &&
           std::all_of(sha.begin(), sha.end(), is_hex);
}

}

std::optional<Ue4ssVersion> read_module_version(const wchar_t* module_name) {
    HMODULE module = GetModuleHandleW(module_name);
    if (!module) {
        return std::nullopt;
    }

    wchar_t path[4096];
    const DWORD length = GetModuleFileNameW(module, path, static_cast<DWORD>(std::size(path)));
    if (length == 0 || length >= std::size(path)) {
        return std::nullopt;
    }

    const DWORD size = GetFileVersionInfoSizeW(path, nullptr);
    if (size == 0) {
        return std::nullopt;
    }

    std::vector<unsigned char> resource(size);
    if (!GetFileVersionInfoW(path, 0, size, resource.data())) {
        return std::nullopt;
    }

    void* value = nullptr;
    UINT value_length = 0;
    if (!VerQueryValueW(resource.data(), L"\\", &value, &value_length) ||
        value_length < sizeof(VS_FIXEDFILEINFO)) {
        return std::nullopt;
    }

    const auto& fixed = *static_cast<const VS_FIXEDFILEINFO*>(value);
    if (fixed.dwSignature != VS_FFI_SIGNATURE) {
        return std::nullopt;
    }

    Ue4ssVersion result{
        std::format("{}.{}.{}", HIWORD(fixed.dwFileVersionMS),
                    LOWORD(fixed.dwFileVersionMS), HIWORD(fixed.dwFileVersionLS)),
        {},
    };
    const auto revision = LOWORD(fixed.dwFileVersionLS);
    if (revision != 0) {
        result.version += std::format(".{}", revision);
    }

    if (VerQueryValueW(resource.data(), L"\\VarFileInfo\\Translation", &value, &value_length)) {
        const auto* translations = static_cast<const WORD*>(value);
        const auto words = value_length / sizeof(WORD);
        for (size_t i = 0; i + 1 < words; i += 2) {
            const auto key = std::format(L"\\StringFileInfo\\{:04x}{:04x}\\ProductVersion",
                                         translations[i], translations[i + 1]);
            void* product = nullptr;
            UINT chars = 0;
            if (VerQueryValueW(resource.data(), key.c_str(), &product, &chars) && chars > 0) {
                const std::wstring_view build(static_cast<const wchar_t*>(product), chars - 1);
                if (is_build_sha(build)) {
                    result.build.resize(build.size());
                    std::transform(build.begin(), build.end(), result.build.begin(),
                                   [](wchar_t c) { return static_cast<char>(c); });
                    break;
                }
            }
        }
    }
    return result;
}

bool build_shas_match(std::string_view first, std::string_view second) {
    if (!is_build_sha(first) || !is_build_sha(second)) {
        return false;
    }
    const auto length = (std::min)(first.size(), second.size());
    return std::equal(first.begin(), first.begin() + length, second.begin(),
                      [](char a, char b) { return std::tolower(a) == std::tolower(b); });
}

}
