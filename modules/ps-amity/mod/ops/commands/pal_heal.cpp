// pal.heal: revive a party pal, restore its HP and sanity, and clear sickness and hunger.

#include "ops/commands/commands.hpp"

#include "ops/common.hpp"
#include "unreal/game_call.hpp"
#include "unreal/reflect.hpp"
#include "unreal/values.hpp"

using namespace RC;
using namespace RC::Unreal;
using namespace amity_rt::snap;

namespace
{
struct FloatReturn
{
    float ReturnValue{};
};

struct BoolReturn
{
    bool ReturnValue{};
};
}

namespace amity_rt
{
amity::GameResponse command_pal_heal(const std::string& command_id, const nlohmann::json& args)
{
    FGuid player_uid{};
    std::string error{};
    if (!parse_player_uid(args, player_uid, error))
    {
        return amity::GameResponse::fail("validation_failed", error);
    }
    int64_t slot_index = 0;
    if (!parse_bounded_int(args, "slotIndex", 0, 65535, slot_index, error))
    {
        return amity::GameResponse::fail("validation_failed", error);
    }

    UObject* world_context = any_player_controller();
    if (!world_context)
    {
        return amity::GameResponse::fail("capability_unavailable", "no live world context");
    }

    std::string error_code{}, error_message{};
    UObject* parameter = individual_parameter_by_slot_index(world_context,
                                                             player_uid,
                                                             static_cast<int32_t>(slot_index),
                                                             error_code,
                                                             error_message);
    if (!parameter)
    {
        return amity::GameResponse::fail(error_code, error_message);
    }

    const SaveParameterView save = save_parameter_of(parameter);

    nlohmann::json steps = revive_parameter(parameter);
    bool any_step_ran = false;
    for (const auto& [name, state] : steps.items())
    {
        any_step_ran = any_step_ran || state == kStepOk;
    }

    bool verified = false;
    if (steps["hp"] == kStepOk)
    {
        UFunction* is_recovered_fn = find_function(STR("/Script/Pal.PalIndividualCharacterParameter:IsHPFullRecovered"));
        if (is_recovered_fn)
        {
            BoolReturn recovered{};
            parameter->ProcessEvent(is_recovered_fn, &recovered);
            verified = recovered.ReturnValue;
            if (!verified)
            {
                steps["hp"] = kStepFailed;
            }
        }
    }

    UFunction* get_max_sanity_fn = find_function(STR("/Script/Pal.PalIndividualCharacterParameter:GetMaxSanityValue"));
    FProperty* sanity_prop = find_struct_prop(save.type, {STR("SanityValue")});
    if (get_max_sanity_fn && sanity_prop && save.ptr)
    {
        FloatReturn max_sanity{};
        parameter->ProcessEvent(get_max_sanity_fn, &max_sanity);
        const bool written = write_float(sanity_prop, save.ptr, max_sanity.ReturnValue);
        steps["sanity"] = written ? kStepOk : kStepFailed;
        any_step_ran = any_step_ran || written;
    }
    else
    {
        steps["sanity"] = kStepUnresolved;
    }

    FProperty* worker_sick_prop = find_struct_prop(save.type, {STR("WorkerSick")});
    FProperty* hunger_prop = find_struct_prop(save.type, {STR("HungerType")});
    if ((worker_sick_prop || hunger_prop) && save.ptr)
    {
        const bool worker_written = write_integral(worker_sick_prop, save.ptr, 0);
        const bool hunger_written = write_integral(hunger_prop, save.ptr, 0);
        steps["workerSick"] = (worker_written && hunger_written) ? kStepOk : kStepFailed;
        any_step_ran = any_step_ran || worker_written || hunger_written;
    }
    else
    {
        steps["workerSick"] = kStepUnresolved;
    }

    return command_result(command_id, kOpPalHeal, any_step_ran, verified, true, nlohmann::json{{"steps", steps}});
}
}
