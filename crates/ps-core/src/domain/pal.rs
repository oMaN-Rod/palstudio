//! Pal read/write side for Level.sav pals and DPS-array pals. Save data is untrusted: a
//! malformed pal entry (missing `SaveParameter`, wrong-typed `RawData`) is skipped.

use std::collections::HashSet;

use crate::ue::{MapEntry, Properties, Property, PropertyKey, StructValue};

use crate::dto::ordered_map::OrderedMap;
use crate::dto::pal::{format_character_key, PalDto, PalGender, WORK_SUITABILITIES};
use crate::dto::summary::PalSummary;
use crate::error::CoreError;
use crate::gamedata::GameData;
use crate::domain::world;
use crate::props;
use crate::session::SaveSession;

mod dps;
mod edit;
mod heal;
mod write;

pub use dps::{
    add_player_dps_pal, add_player_dps_pal_from_dto, clone_dps_pal, delete_player_dps_pals,
    update_dps_pals, update_pals,
};
pub use edit::{
    add_guild_pal, add_player_pal, add_player_pal_from_dto, clone_guild_pal, clone_pal,
    delete_pal_entry, move_pal,
};
pub use heal::{
    count_restorable, delete_guild_pals, delete_player_pals, heal_all_base_pals,
    heal_all_player_pals, heal_pals, restore_all,
};
pub use write::{
    apply_pal_dto, ensure_pal_property_schemas, ensure_save_parameter_schemas,
    ensure_slot_pal_schemas, heal_save_parameter, max_stomach_for, new_pal_entry, EX_STATUS_NAMES,
    LEVEL_SAVE_PARAMETER_PREFIX, SLOT_SAVE_PARAMETER_PREFIX, STATUS_NAMES,
};

pub(crate) use dps::reset_dps_save_parameter;
pub(crate) use edit::{
    container_entry_index, player_container_ids, remove_guild_handle, require_loaded_player,
};
#[cfg(test)]
pub(crate) use write::save_parameter_schemas;
pub(crate) use write::status_point_structs;

pub(crate) fn param<'a>(save_parameter: &'a Properties, name: &str) -> Option<&'a Property> {
    props::named(save_parameter, name)
}

/// Every key in `pals.json`, used by `format_character_key` to decide whether a
/// `BOSS_`-prefixed id names a pal that is its own catalog entry (keep the prefix) or an
/// ordinary pal spawned as a boss (strip it). Borrowed from `GameData`'s memoized lookup.
pub fn known_pal_keys(game_data: &GameData) -> &HashSet<String> {
    &game_data.pal_lookup().keys
}

/// The sickness markers `is_sick` checks for. `HungerType`/`SanityValue` are
/// deliberately excluded: they are normal state, not illness.
const SICK_MARKERS: [&str; 3] = ["PalReviveTimer", "PhysicalHealth", "WorkerSick"];

/// Resolves a pal's static `pals.json` entry, matching case-insensitively against the real key casing.
fn pal_data_for<'a>(character_key: &str, game_data: &'a GameData) -> Option<&'a serde_json::Value> {
    if character_key.is_empty() {
        return None;
    }
    let canonical = game_data
        .pal_lookup()
        .lower_to_canonical
        .get(character_key)?;
    game_data
        .get("pals")
        .and_then(|value| value.as_object())
        .and_then(|pals_json| pals_json.get(canonical))
}

/// A lucky pal carries the same `BOSS_` prefix as a boss but is never one —
/// mutually exclusive by construction in Palworld itself.
pub fn boss_and_lucky(save_parameter: &Properties, character_id: &str) -> (bool, bool) {
    let is_lucky = param(save_parameter, "IsRarePal")
        .and_then(props::as_bool)
        .unwrap_or(false);
    let is_boss = character_id.to_uppercase().starts_with("BOSS_") && !is_lucky;
    (is_boss, is_lucky)
}

pub fn read_save_parameter_dto(
    save_parameter: &Properties,
    instance_id: uuid::Uuid,
    is_dps: bool,
    game_data: &GameData,
) -> PalDto {
    // A character-map entry with no CharacterID is corrupt; "" keeps the downstream prefix checks total.
    let character_id = param(save_parameter, "CharacterID")
        .and_then(props::as_str)
        .unwrap_or("")
        .to_string();

    let (is_boss, is_lucky) = boss_and_lucky(save_parameter, &character_id);

    let is_awakened = param(save_parameter, "bIsAwakening")
        .and_then(props::as_bool)
        .unwrap_or(false);
    let is_imported = param(save_parameter, "bImportedCharacter")
        .and_then(props::as_bool)
        .unwrap_or(false);

    // Gender is absent for pals that never had one assigned; Female is the contract's default.
    let gender = param(save_parameter, "Gender")
        .and_then(props::as_str)
        .map(PalGender::from_prefixed)
        .unwrap_or(PalGender::Female);

    // Saves spell the slot key either "SlotID" or "SlotId"; the all-caps
    // spelling wins when both are present.
    let slot_property = param(save_parameter, "SlotID").or_else(|| param(save_parameter, "SlotId"));
    let (storage_id, storage_slot) = slot_property
        .and_then(props::struct_props)
        .map(|slot| {
            let container_id = slot
                .0
                .get(&PropertyKey::from("ContainerId"))
                .and_then(props::struct_props)
                .and_then(|container| container.0.get(&PropertyKey::from("ID")))
                .and_then(props::as_uuid)
                .unwrap_or(props::EMPTY_UUID);
            let index = slot
                .0
                .get(&PropertyKey::from("SlotIndex"))
                .and_then(props::as_i32)
                .unwrap_or(0) as i64;
            (container_id, index)
        })
        .unwrap_or((props::EMPTY_UUID, 0));

    let mut work_suitability: OrderedMap<String, i64> = OrderedMap::new();
    if let Some(rank_list) =
        param(save_parameter, "GotWorkSuitabilityAddRankList").and_then(props::struct_values)
    {
        for rank_entry in rank_list {
            let StructValue::Struct(rank_props) = rank_entry else {
                continue;
            };
            let Some(work_name) = rank_props
                .0
                .get(&PropertyKey::from("WorkSuitability"))
                .and_then(props::as_str)
            else {
                continue;
            };
            let bare = work_name.trim_start_matches("EPalWorkSuitability::");
            // An unrecognized work-suitability name is dropped: untrusted data must not fail the read.
            if !WORK_SUITABILITIES.contains(&bare) {
                continue;
            }
            let rank = rank_props
                .0
                .get(&PropertyKey::from("Rank"))
                .and_then(props::as_i32)
                .unwrap_or(0) as i64;
            work_suitability.insert(bare.to_string(), rank);
        }
    }

    // Saves spell the health key either "Hp" or the older "HP"; "Hp" wins.
    let hp = param(save_parameter, "Hp")
        .or_else(|| param(save_parameter, "HP"))
        .and_then(props::fixed_point64)
        .unwrap_or(0);

    let nickname = param(save_parameter, "NickName")
        .and_then(props::as_str)
        .map(str::to_string);
    // Only DPS pals carry a filtered nickname.
    let filtered_nickname = if is_dps {
        param(save_parameter, "FilteredNickName")
            .and_then(props::as_str)
            .map(str::to_string)
    } else {
        None
    };

    let character_key = format_character_key(&character_id, known_pal_keys(game_data));

    // Corrupted saves carry a non-finite FullStomach (NaN seen in the wild).
    // It must not reach the wire: `serde_json` has no NaN/Infinity literal
    // and would emit `null`. Fall back to the species' max, else 300.0. An
    // *absent* FullStomach is a different case and keeps the 150.0 default.
    let raw_stomach = param(save_parameter, "FullStomach")
        .and_then(props::as_f32)
        .unwrap_or(150.0) as f64;
    let stomach = if raw_stomach.is_finite() {
        raw_stomach
    } else {
        pal_data_for(&character_key, game_data)
            .and_then(|pal_data| pal_data.pointer("/max_full_stomach"))
            .and_then(|value| value.as_f64())
            .unwrap_or(300.0)
    };

    let mut dto = PalDto {
        instance_id,
        // A base worker's OwnerPlayerUId is written as a present nil guid, not omitted,
        // so nil must report as "no owner" and never as "owned by the nil player".
        owner_uid: param(save_parameter, "OwnerPlayerUId")
            .and_then(props::as_uuid)
            .filter(|uid| *uid != props::EMPTY_UUID),
        character_key,
        is_lucky: Some(is_lucky),
        is_boss: Some(is_boss),
        is_predator: character_id.starts_with("PREDATOR_"),
        is_awakened: Some(is_awakened),
        is_imported: Some(is_imported),
        gender,
        rank_hp: param(save_parameter, "Rank_HP")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        rank_attack: param(save_parameter, "Rank_Attack")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        rank_defense: param(save_parameter, "Rank_Defence")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        rank_craftspeed: param(save_parameter, "Rank_CraftSpeed")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        talent_hp: param(save_parameter, "Talent_HP")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        talent_shot: param(save_parameter, "Talent_Shot")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        talent_defense: param(save_parameter, "Talent_Defense")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        // The full dump defaults an absent Rank to 0; `pal_summaries` defaults
        // it to 1. Both are contract, not a typo.
        rank: param(save_parameter, "Rank")
            .and_then(props::as_byte_number)
            .unwrap_or(0) as i64,
        level: param(save_parameter, "Level")
            .and_then(props::as_byte_number)
            .unwrap_or(1) as i64,
        exp: param(save_parameter, "Exp")
            .and_then(props::as_i64)
            .unwrap_or(0),
        nickname,
        filtered_nickname,
        is_tower: character_id.starts_with("GYM_"),
        storage_id,
        stomach,
        storage_slot,
        learned_skills: param(save_parameter, "MasteredWaza")
            .and_then(props::enum_values)
            .cloned()
            .unwrap_or_default(),
        active_skills: param(save_parameter, "EquipWaza")
            .and_then(props::enum_values)
            .cloned()
            .unwrap_or_default(),
        passive_skills: param(save_parameter, "PassiveSkillList")
            .and_then(props::name_values)
            .cloned()
            .unwrap_or_default(),
        hp,
        max_hp: 0,      // filled below: max_hp_for reads other dto fields
        group_id: None, // filled by pal_dto_from_entry from PalCharacterData.group_id
        sanity: param(save_parameter, "SanityValue")
            .and_then(props::as_f32)
            .unwrap_or(100.0) as f64,
        work_suitability,
        // DPS pals are never sick.
        is_sick: !is_dps
            && SICK_MARKERS
                .iter()
                .any(|marker| param(save_parameter, marker).is_some()),
        friendship_point: param(save_parameter, "FriendshipPoint")
            .and_then(props::as_i32)
            .unwrap_or(0) as i64,
        character_id,
    };
    dto.max_hp = max_hp_for(&dto, is_boss || is_lucky, is_awakened, game_data);
    dto
}

/// `PalGameSetting.AwakeningStatusMultiply`.
pub const AWAKENING_STATUS_MULTIPLY: f64 = 1.1;

/// Computed max HP, falling back to `dto.hp` for a pal with no `scaling.hp` entry.
///
/// `boosted` (boss or lucky, worth 1.2x) and `awakened` (worth `AWAKENING_STATUS_MULTIPLY`)
/// are parameters rather than read off `dto`: on the write path `dto.is_boss` may be stale
/// and `dto.is_lucky`/`dto.is_awakened` may be `None` ("leave the flag alone", not
/// "false"), so only the caller can resolve them against the save's current state.
pub fn max_hp_for(dto: &PalDto, boosted: bool, awakened: bool, game_data: &GameData) -> i64 {
    let keys = known_pal_keys(game_data);
    let pal_key = format_character_key(&dto.character_id, keys);
    let Some(pal_data) = pal_data_for(&pal_key, game_data) else {
        return dto.hp;
    };
    let Some(hp_scaling) = pal_data.pointer("/scaling/hp").and_then(|v| v.as_f64()) else {
        return dto.hp;
    };
    let condenser_bonus = (dto.rank as f64 - 1.0) * 0.05;
    let hp_iv = dto.talent_hp as f64 * 0.3 / 100.0;
    let hp_soul_bonus = dto.rank_hp as f64 * 0.03;
    let alpha_scaling = if boosted { 1.2 } else { 1.0 };
    let base = (500.0
        + 5.0 * dto.level as f64
        + hp_scaling * 0.5 * dto.level as f64 * (1.0 + hp_iv) * alpha_scaling)
        .floor();
    let awakening_multiplier = if awakened {
        AWAKENING_STATUS_MULTIPLY
    } else {
        1.0
    };
    ((base * (1.0 + condenser_bonus) * (1.0 + hp_soul_bonus) * awakening_multiplier).floor() as i64)
        * 1000
}

pub fn pal_dto_from_entry(entry: &MapEntry, game_data: &GameData) -> Option<PalDto> {
    let instance_id = world::entry_instance_id(entry)?;
    let save_parameter = world::entry_save_parameter(entry)?;
    let mut dto = read_save_parameter_dto(save_parameter, instance_id, false, game_data);
    let character_data = world::entry_character_data(entry)?;
    // A nil guid means "no guild", not guild zero.
    let group_id = props::guid_to_uuid(&character_data.group_id);
    dto.group_id = (group_id != props::EMPTY_UUID).then_some(group_id);
    Some(dto)
}

/// Reads a GPS/DPS `SaveParameterArray` element: a struct with a `SaveParameter` property
/// and an `InstanceId` struct holding an inner `InstanceId` guid -- no
/// `RawData`/`PalCharacterData` wrapper, unlike Level.sav pals.
pub fn pal_dto_from_dps_slot(slot: &StructValue, game_data: &GameData) -> Option<PalDto> {
    let StructValue::Struct(slot_props) = slot else {
        return None;
    };
    let save_parameter =
        props::struct_props(slot_props.0.get(&PropertyKey::from("SaveParameter"))?)?;
    let instance_id = slot_props
        .0
        .get(&PropertyKey::from("InstanceId"))
        .and_then(props::struct_props)
        .and_then(|inner| inner.0.get(&PropertyKey::from("InstanceId")))
        .and_then(props::as_uuid)?;
    Some(read_save_parameter_dto(
        save_parameter,
        instance_id,
        true,
        game_data,
    ))
}

/// Lightweight summaries of every non-player pal in Level.sav. Summary defaults differ
/// from the full dump in one place: an absent `Rank` is reported as 1 here, 0 there.
pub fn pal_summaries(
    session: &SaveSession,
    game_data: &GameData,
) -> Result<Vec<PalSummary>, CoreError> {
    // container_id -> (guild_id, base_id), from BaseCampSaveData's WorkerDirector. Empty with no bases.
    let mut base_container_map = std::collections::HashMap::new();
    if let Some(base_entries) = session.base_camp_map() {
        for base_entry in base_entries {
            let Some(base_id) = props::as_uuid(&base_entry.key) else {
                continue;
            };
            let Some((guild_id, container_id)) = super::guild::base_guild_and_container(base_entry)
            else {
                continue;
            };
            base_container_map.insert(container_id, (guild_id, base_id));
        }
    }

    let keys = known_pal_keys(game_data);
    let mut summaries = Vec::new();
    for entry in world::character_map(&session.level)? {
        if world::entry_is_player(entry) {
            continue;
        }
        let Some(save_parameter) = world::entry_save_parameter(entry) else {
            continue;
        };
        let Some(instance_id) = world::entry_instance_id(entry) else {
            continue;
        };
        let character_id = param(save_parameter, "CharacterID")
            .and_then(props::as_str)
            .unwrap_or("")
            .to_string();
        let owner_uid = param(save_parameter, "OwnerPlayerUId")
            .and_then(props::as_uuid)
            .filter(|uid| *uid != props::EMPTY_UUID);
        let owner_name = owner_uid
            .and_then(|uid| session.player_summaries.get(&uid))
            .map(|summary| summary.nickname.clone());

        // The save format spells this key both ways across game versions.
        let (guild_id, base_id) = param(save_parameter, "SlotID")
            .or_else(|| param(save_parameter, "SlotId"))
            .and_then(props::struct_props)
            .and_then(|slot| {
                slot.0
                    .get(&PropertyKey::from("ContainerId"))
                    .and_then(props::struct_props)
                    .and_then(|container| container.0.get(&PropertyKey::from("ID")))
                    .and_then(props::as_uuid)
            })
            .and_then(|container_id| base_container_map.get(&container_id).copied())
            .map(|(guild, base)| (Some(guild), Some(base)))
            .unwrap_or((None, None));

        // Summaries report gender as `None` for both an absent and an empty
        // Gender value; the full dump defaults either to Female.
        let gender = param(save_parameter, "Gender")
            .and_then(props::as_str)
            .filter(|raw| !raw.is_empty())
            .map(|raw| match PalGender::from_prefixed(raw) {
                PalGender::None => "None".to_string(),
                PalGender::Male => "Male".to_string(),
                PalGender::Female => "Female".to_string(),
            });

        let hp = param(save_parameter, "Hp")
            .or_else(|| param(save_parameter, "HP"))
            .and_then(props::fixed_point64)
            .unwrap_or(0);

        summaries.push(PalSummary {
            instance_id,
            character_key: format_character_key(&character_id, keys),
            character_id,
            nickname: param(save_parameter, "NickName")
                .and_then(props::as_str)
                .map(str::to_string),
            owner_uid,
            owner_name,
            guild_id,
            base_id,
            gender,
            level: param(save_parameter, "Level")
                .and_then(props::as_byte_number)
                .unwrap_or(1) as i64,
            hp,
            stomach: param(save_parameter, "FullStomach")
                .and_then(props::as_f32)
                .unwrap_or(150.0) as f64,
            rank: param(save_parameter, "Rank")
                .and_then(props::as_byte_number)
                .unwrap_or(1) as i64,
            exp: param(save_parameter, "Exp")
                .and_then(props::as_i64)
                .unwrap_or(0),
            talent_hp: param(save_parameter, "Talent_HP")
                .and_then(props::as_byte_number)
                .unwrap_or(0) as i64,
            talent_shot: param(save_parameter, "Talent_Shot")
                .and_then(props::as_byte_number)
                .unwrap_or(0) as i64,
            talent_defense: param(save_parameter, "Talent_Defense")
                .and_then(props::as_byte_number)
                .unwrap_or(0) as i64,
            rank_hp: param(save_parameter, "Rank_HP")
                .and_then(props::as_byte_number)
                .unwrap_or(0) as i64,
            rank_attack: param(save_parameter, "Rank_Attack")
                .and_then(props::as_byte_number)
                .unwrap_or(0) as i64,
            rank_defense: param(save_parameter, "Rank_Defence")
                .and_then(props::as_byte_number)
                .unwrap_or(0) as i64,
            rank_craftspeed: param(save_parameter, "Rank_CraftSpeed")
                .and_then(props::as_byte_number)
                .unwrap_or(0) as i64,
        });
    }
    Ok(summaries)
}

#[cfg(test)]
mod tests;
