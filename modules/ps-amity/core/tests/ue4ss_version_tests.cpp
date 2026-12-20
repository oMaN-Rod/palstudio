#include <amity/ue4ss_version.hpp>
#include <doctest/doctest.h>

TEST_CASE("read the version and build SHA from a loaded module") {
    const auto version = amity::read_module_version(nullptr);
    REQUIRE(version);
    CHECK(version->version == "4.0.0");
    CHECK(version->build == "30afe5ff");
}

TEST_CASE("return no version for a module that was not loaded") {
    CHECK_FALSE(amity::read_module_version(L"UE4SS-Amity-test-not-loaded.dll"));
}

TEST_CASE("match UE4SS SHAs with different lengths and casing") {
    CHECK(amity::build_shas_match("30afe5ff", "30AFE5FF"));
    CHECK(amity::build_shas_match("30afe5f", "30afe5fff94a94c2313e220b2002059a080da9a0"));
    CHECK(amity::build_shas_match("30afe5fff94a94c2313e220b2002059a080da9a0", "30afe5ff"));
    CHECK_FALSE(amity::build_shas_match("30afe5ff", "30afe5fe"));
    CHECK_FALSE(amity::build_shas_match("30afe5ff", ""));
    CHECK_FALSE(amity::build_shas_match("unknown", "unknown"));
    CHECK_FALSE(amity::build_shas_match("30afe5ff", "30afe5"));
    CHECK_FALSE(amity::build_shas_match("30afe5ff", "30afe5ff-invalid"));
}
