//! Guild, base, and map-object deletion.

use super::*;
use crate::gamedata::GameData;

/// Delete a `MapObjectSaveData` element when `Model.RawData.group_id_belong_to` is
/// `guild_id`, OR `Model.RawData.build_player_uid` is one of `player_ids`, OR (ItemBooth
/// concrete models only) `private_lock_player_uid` or any `trade_infos[].seller_player_uid`.
///
/// A `ConcreteModel.ModuleMap` `PasswordLock` module recording a target player is
/// deliberately NOT a trigger: the game never treats a lock record as ownership.
pub(crate) fn should_delete_map_object(
    map_object: &StructValue,
    guild_id: Option<uuid::Uuid>,
    player_ids: &[uuid::Uuid],
) -> bool {
    let StructValue::Struct(object_props) = map_object else {
        return false;
    };
    let Some(model_props) = object_props
        .0
        .get(&PropertyKey::from("Model"))
        .and_then(props::struct_props)
    else {
        return false;
    };
    let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::MapModel(model)))) =
        model_props.0.get(&PropertyKey::from("RawData"))
    else {
        return false;
    };
    if let Some(target_guild) = guild_id {
        if props::guid_to_uuid(&model.group_id_belong_to) == target_guild {
            return true;
        }
    }
    if player_ids.contains(&props::guid_to_uuid(&model.build_player_uid)) {
        return true;
    }

    let Some(concrete_props) = object_props
        .0
        .get(&PropertyKey::from("ConcreteModel"))
        .and_then(props::struct_props)
    else {
        return false;
    };
    let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::MapConcreteModel(concrete)))) =
        concrete_props.0.get(&PropertyKey::from("RawData"))
    else {
        return false;
    };
    if let crate::ue::games::palworld::PalMapConcreteModelVariant::ItemBooth(booth) =
        &concrete.model_data
    {
        if player_ids.contains(&props::guid_to_uuid(&booth.private_lock_player_uid)) {
            return true;
        }
        if booth
            .trade_infos
            .iter()
            .any(|trade| player_ids.contains(&props::guid_to_uuid(&trade.seller_player_uid)))
        {
            return true;
        }
    }
    false
}

/// Deletes a guild, its bases, its map objects, and its loaded members.
///
/// `Err` when `guild_id` isn't loaded. The check reads `session.loaded_guilds` directly
/// rather than calling `get_guild_details`, which would lazily load an unloaded guild.
///
/// Only player and base storage containers are collected for deletion; the guild's own
/// chest container is intentionally left behind as an orphaned entry.
pub fn delete_guild_and_players(
    session: &mut SaveSession,
    game_data: &GameData,
    guild_id: uuid::Uuid,
    progress: &crate::progress::ProgressSink,
) -> Result<(), CoreError> {
    if !session.loaded_guilds.contains(&guild_id) {
        return Err(CoreError::Other(format!(
            "Guild {guild_id} not found in the save file."
        )));
    }
    let details = get_guild_details(session, game_data, guild_id)?
        .ok_or_else(|| CoreError::Other(format!("Guild {guild_id} not found in the save file.")))?;
    let guild_name = details.name.clone().unwrap_or_default();
    let guild_players = details.players.clone();
    progress(&format!(
        "Deleting guild {guild_name} with {} players",
        guild_players.len()
    ));

    if let Some(values) = world::map_object_values_mut(&mut session.level)? {
        values.retain(|map_object| {
            !should_delete_map_object(map_object, Some(guild_id), &guild_players)
        });
    }

    let mut item_container_ids: Vec<uuid::Uuid> = Vec::new();
    let mut character_container_ids: Vec<uuid::Uuid> = Vec::new();

    // An unloaded member is skipped entirely -- their containers and pals are only knowable from their own `.sav`.
    for player_uid in &guild_players {
        if !session.loaded_players.contains_key(player_uid) {
            continue;
        }
        let Some(player_details) =
            crate::domain::player::build_player_dto(session, game_data, *player_uid)?
        else {
            continue;
        };
        let (player_items, player_characters) =
            crate::domain::player::delete_player_and_pals_for_guild(
                session,
                game_data,
                *player_uid,
                &player_details,
                progress,
            )?;
        item_container_ids.extend(player_items);
        character_container_ids.extend(player_characters);
    }

    if let Some(entries) = world::guild_extra_map_mut(&mut session.level)? {
        entries.retain(|entry| props::as_uuid(&entry.key) != Some(guild_id));
    }

    if let Some(bases) = &details.bases {
        for (base_id, base) in bases.iter() {
            progress(&format!("Deleting base {base_id}"));
            item_container_ids.extend(base.storage_containers.iter().map(|(id, _)| *id));
            if let Some(worker_container) = base.container_id {
                character_container_ids.push(worker_container);
            }
            let base_pal_ids: Vec<uuid::Uuid> = base.pals.iter().map(|(id, _)| *id).collect();
            // `delete_guild_pals`, not a raw `delete_pal_entry` per id, so each base pal's
            // `individual_character_handle_ids` entry in the guild tail is removed too.
            crate::domain::pal::delete_guild_pals(session, guild_id, *base_id, &base_pal_ids)?;
            if let Some(entries) = world::base_camp_map_mut(&mut session.level)? {
                entries.retain(|entry| props::as_uuid(&entry.key) != Some(*base_id));
            }
        }
    }

    progress(&format!("Deleting item containers of guild {guild_name}"));
    crate::domain::containers::delete_item_containers(session, &item_container_ids)?;

    progress(&format!(
        "Deleting character containers of guild {guild_name}"
    ));
    crate::domain::containers::delete_character_containers(session, &character_container_ids)?;

    world::group_map_mut(&mut session.level)?
        .retain(|entry| props::as_uuid(&entry.key) != Some(guild_id));
    session.loaded_guilds.remove(&guild_id);
    session.invalidate_performance_caches();
    Ok(())
}

/// Deletes one base -- its structures, item/character containers, pals, and work entries,
/// plus the `BaseCampSaveData` entry itself -- without touching the guild that owns it.
///
/// `Err` when `base_id` names no `BaseCampSaveData` entry. The owning guild is loaded via
/// [`get_guild_details`] so `guild.base_ids` and
/// `guild.map_object_instance_ids_base_camp_points` -- the two guild-tail lists
/// `place::register_with_guild` writes on founding a base -- can be pruned of this base's
/// ids. Skipping that leaves the guild pointing at a base camp and Pal Box that are gone.
pub fn delete_base(
    session: &mut SaveSession,
    game_data: &GameData,
    base_id: uuid::Uuid,
) -> Result<(), CoreError> {
    let not_found = || CoreError::Other(format!("Base {base_id} not found in the save file."));

    let (guild_id, pal_box_instance_id) = {
        let entries = world::base_camp_map(&session.level)?
            .map(|entries| entries.as_slice())
            .unwrap_or(&[]);
        let entry = entries
            .iter()
            .find(|entry| props::as_uuid(&entry.key) == Some(base_id))
            .ok_or_else(not_found)?;
        let (guild_id, _) = base_guild_and_container(entry).ok_or_else(not_found)?;
        let pal_box_instance_id = props::struct_props(&entry.value)
            .and_then(|value_props| value_props.0.get(&PropertyKey::from("RawData")))
            .and_then(|raw_data| match raw_data {
                Property::Struct(StructValue::Game(crate::ue::PalStruct::BaseCamp(base_camp))) => {
                    Some(props::guid_to_uuid(&base_camp.owner_map_object_instance_id))
                }
                _ => None,
            });
        (guild_id, pal_box_instance_id)
    };

    let dto = get_guild_details(session, game_data, guild_id)?
        .ok_or_else(|| CoreError::GuildNotFound(guild_id))?;
    let base = dto
        .bases
        .as_ref()
        .and_then(|bases| bases.get(&base_id))
        .ok_or_else(not_found)?;
    let item_container_ids: Vec<uuid::Uuid> =
        base.storage_containers.iter().map(|(id, _)| *id).collect();
    let character_container_ids: Vec<uuid::Uuid> = base.container_id.into_iter().collect();
    let base_pal_ids: Vec<uuid::Uuid> = base.pals.iter().map(|(id, _)| *id).collect();

    if let Some(values) = world::map_object_values_mut(&mut session.level)? {
        values.retain(|map_object| {
            let StructValue::Struct(object_props) = map_object else {
                return true;
            };
            match map_object_model(object_props) {
                Some(model) => props::guid_to_uuid(&model.base_camp_id_belong_to) != base_id,
                None => true,
            }
        });
    }

    if let Some(values) = world::work_values_mut(&mut session.level)? {
        values.retain(|value| {
            let StructValue::Struct(work_props) = value else {
                return true;
            };
            let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::Work(raw)))) =
                work_props.0.get(&PropertyKey::from("RawData"))
            else {
                return true;
            };
            match &raw.base_data {
                Some(base_data) => {
                    props::guid_to_uuid(&base_data.base_camp_id_belong_to) != base_id
                }
                None => true,
            }
        });
    }

    // `delete_guild_pals`, not a raw `delete_pal_entry` per id, so each base pal's
    // `individual_character_handle_ids` entry in the guild tail is removed too.
    crate::domain::pal::delete_guild_pals(session, guild_id, base_id, &base_pal_ids)?;

    if let Some(entries) = world::base_camp_map_mut(&mut session.level)? {
        entries.retain(|entry| props::as_uuid(&entry.key) != Some(base_id));
    }

    crate::domain::containers::delete_item_containers(session, &item_container_ids)?;
    crate::domain::containers::delete_character_containers(session, &character_container_ids)?;

    if let Some(entry_index) = guild_entry_index(session, guild_id)? {
        let entries = world::group_map_mut(&mut session.level)?;
        if let Some(group_data) = guild_tail::entry_group_data_mut(&mut entries[entry_index]) {
            if let Some(guild) = guild_tail::as_guild_mut(group_data) {
                guild
                    .base_ids
                    .retain(|id| props::guid_to_uuid(id) != base_id);
                if let Some(pal_box_id) = pal_box_instance_id.filter(|id| !id.is_nil()) {
                    guild
                        .map_object_instance_ids_base_camp_points
                        .retain(|id| props::guid_to_uuid(id) != pal_box_id);
                }
            }
        }
    }

    session.invalidate_performance_caches();
    Ok(())
}
