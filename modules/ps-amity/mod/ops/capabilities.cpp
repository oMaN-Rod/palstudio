#include "ops/capabilities.hpp"

#include "checks/signature_check.hpp"
#include "ops/commands/commands.hpp"
#include "ops/common.hpp"
#include "unreal/game_call.hpp"
#include "unreal/reflect.hpp"
#include "unreal/values.hpp"

#include <DynamicOutput/DynamicOutput.hpp>
#include <Unreal/FField.hpp>

#include <map>
#include <optional>
#include <utility>

using namespace RC;
using namespace RC::Unreal;
using namespace amity_rt::snap;

namespace
{
constexpr const wchar_t* kItemResultEnum = STR("/Script/Pal.EPalItemOperationResult");

// Same blind spot for every TArray parameter: ArrayProperty(16) says nothing about the element
// the engine writes into the out-param. We read it back as 8-byte UObject*, so the inner has to
// be an object pointer of that stride whose declared class is a PlayerState.
bool out_player_states_holds_player_state_pointers(UFunction* fn)
{
    auto* array_prop = CastField<FArrayProperty>(amity_rt::find_struct_prop(fn, {STR("OutPlayerStates")}));
    if (!array_prop)
    {
        return false;
    }
    auto* inner = CastField<FObjectProperty>(array_prop->GetInner());
    if (!inner || inner->GetSize() != static_cast<int32_t>(sizeof(UObject*)))
    {
        return false;
    }
    UClass* element_class = inner->GetPropertyClass().Get();
    UClass* player_state_class = amity_rt::find_class(STR("/Script/Engine.PlayerState"));
    return element_class && player_state_class && element_class->IsChildOf(player_state_class);
}

std::vector<amity_sig::ObservedParam> describe_params(UFunction* fn)
{
    std::vector<amity_sig::ObservedParam> params{};
    for (FProperty* prop : TFieldRange<FProperty>(fn, EFieldIterationFlags::None))
    {
        if (!prop || !prop->HasAnyPropertyFlags(CPF_Parm))
        {
            continue;
        }
        amity_sig::ObservedParam observed{};
        observed.name = prop->GetName();
        observed.type = prop->GetClass().GetName();
        observed.size = prop->GetSize();
        params.push_back(std::move(observed));
    }
    return params;
}

struct SignatureVerdict
{
    bool terminal{false};
    bool ok{false};
    std::string reason{"not validated"};
};

std::map<std::string, SignatureVerdict>& signature_verdicts()
{
    static std::map<std::string, SignatureVerdict> verdicts{};
    return verdicts;
}

void refuse(SignatureVerdict& verdict, const char* display)
{
    Output::send<LogLevel::Warning>(STR("[PSAmity] param layout mismatch {}\n"), amity_rt::widen(display));
    verdict.terminal = true;
    verdict.ok = false;
    verdict.reason = std::string("signature mismatch: ") + display;
}

void validate_op(const amity_sig::OpSpec& spec, SignatureVerdict& verdict)
{
    std::map<std::string, UFunction*> resolved{};
    for (std::size_t i = 0; i < spec.function_count; ++i)
    {
        const amity_sig::FunctionSpec& fn_spec = spec.functions[i];
        UFunction* fn = amity_rt::find_function(fn_spec.path);
        if (!fn)
        {
            verdict.ok = false;
            verdict.reason = std::string("unresolved: ") + fn_spec.display;
            return;
        }
        std::wstring detail{};
        if (!amity_sig::params_match(fn_spec, describe_params(fn), detail))
        {
            Output::send<LogLevel::Warning>(STR("[PSAmity] signature mismatch {} ({})\n"), amity_rt::widen(fn_spec.display), detail);
            verdict.terminal = true;
            verdict.ok = false;
            verdict.reason = std::string("signature mismatch: ") + fn_spec.display;
            return;
        }
        resolved[fn_spec.display] = fn;
    }

    auto matched = [&resolved](const char* display) -> UFunction* {
        auto entry = resolved.find(display);
        return entry == resolved.end() ? nullptr : entry->second;
    };

    if (UFunction* all_player_states = matched("GetAllPlayerStates");
        all_player_states && !out_player_states_holds_player_state_pointers(all_player_states))
    {
        refuse(verdict, "GetAllPlayerStates");
        return;
    }

    if (std::string(spec.op) == amity_rt::kOpItemSetSlot)
    {
        if (!amity_rt::find_enum(kItemResultEnum))
        {
            verdict.ok = false;
            verdict.reason = "unresolved: EPalItemOperationResult";
            return;
        }
        if (!amity_rt::add_item_layout_matches(matched("AddItem_ServerInternal")))
        {
            refuse(verdict, "AddItem_ServerInternal");
            return;
        }
    }

    verdict.terminal = true;
    verdict.ok = true;
    verdict.reason.clear();
}

bool signature_ok_for(const amity_sig::OpSpec* spec, const std::string& op, std::string& reason)
{
    if (!spec)
    {
        reason = "unknown capability";
        return false;
    }
    SignatureVerdict& verdict = signature_verdicts()[op];
    if (!verdict.terminal)
    {
        validate_op(*spec, verdict);
    }
    reason = verdict.reason;
    return verdict.ok;
}
}

namespace amity_rt
{
bool is_write_op(const std::string& op)
{
    return amity_sig::find_op_spec(op) != nullptr;
}

bool op_signature_ok(const std::string& op, std::string& reason)
{
    return signature_ok_for(amity_sig::find_op_spec(op), op, reason);
}

bool read_op_signature_ok(const std::string& op, std::string& reason)
{
    return signature_ok_for(amity_sig::find_read_op_spec(op), op, reason);
}

void seed_capabilities(amity::CapabilityRegistry& registry)
{
    std::size_t count = 0;
    const amity_sig::OpSpec* specs = amity_sig::op_specs(count);
    for (std::size_t i = 0; i < count; ++i)
    {
        registry.set(specs[i].op, false, "not authoritative");
    }
}

void refresh_capabilities(amity::CapabilityRegistry& registry)
{
    static std::map<std::string, std::pair<bool, std::string>> logged{};

    std::string mode{};
    bool authoritative = false;
    resolve_mode(mode, authoritative);

    std::size_t count = 0;
    const amity_sig::OpSpec* specs = amity_sig::op_specs(count);
    for (std::size_t i = 0; i < count; ++i)
    {
        const std::string op = specs[i].op;
        std::string reason{};
        const bool signature_ok = op_signature_ok(op, reason);
        const bool available = authoritative && signature_ok;
        std::string effective_reason = available ? std::string() : (authoritative ? reason : std::string("not authoritative"));

        auto entry = logged.find(op);
        if (entry == logged.end() || entry->second.first != available || entry->second.second != effective_reason)
        {
            if (available)
            {
                Output::send<LogLevel::Verbose>(STR("[PSAmity] capability {} -> available\n"), widen(op));
            }
            else
            {
                Output::send<LogLevel::Verbose>(STR("[PSAmity] capability {} -> unavailable ({})\n"),
                                                 widen(op),
                                                 widen(effective_reason));
            }
            logged[op] = std::make_pair(available, effective_reason);
        }

        registry.set(op, available, effective_reason);
    }
}
}
