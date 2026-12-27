#pragma once

// Which ops may run right now: write ops need authority plus a live signature match
// (checks/signature_check.* holds the expected tables), read ops a signature match.

#include <amity/capability_registry.hpp>

#include <string>

namespace amity_rt
{
bool is_write_op(const std::string& op);

bool op_signature_ok(const std::string& op, std::string& reason);

bool read_op_signature_ok(const std::string& op, std::string& reason);

void seed_capabilities(amity::CapabilityRegistry& registry);
void refresh_capabilities(amity::CapabilityRegistry& registry);
}
