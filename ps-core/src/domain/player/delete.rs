//! Player deletion: guild membership, pal, and container cleanup.

use super::*;
use crate::domain::{containers, pal, world};
use crate::dto::player::PlayerDto;
use crate::gamedata::GameData;
use crate::progress::ProgressSink;

/// `Ok(false)` when the player is their guild's admin -- an admin cannot be deleted, and
/// nothing is touched. `Err` when `player_id` isn't loaded, before any mutation.
///
/// The guild lookup is scoped to already-LOADED guilds. A player whose guild was never
/// loaded this session is treated as guildless: no admin check, no guild-handle removal.
pub fn delete_player(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    progress: &ProgressSink,
) -> Result<bool, CoreError> {
    if !session.loaded_players.contains_key(&player_id) {
        return Err(CoreError::Other(format!(
            "Player {player_id} not found in the save file."
        )));
    }
    let details = build_player_dto(session, game_data, player_id)?.ok_or_else(|| {
        CoreError::Other(format!("Player {player_id} not found in the save file."))
    })?;
    let nickname = details.nickname.clone();

    let player_guild_id = crate::domain::guild::find_player_guild_id(session, player_id)?
        .filter(|guild_id| session.loaded_guilds.contains(guild_id));

    if let Some(guild_id) = player_guild_id {
        let entry_index = crate::domain::guild::guild_entry_index(session, guild_id)?
            .ok_or(CoreError::GuildNotFound(guild_id))?;
        let (guild_name, admin_uid) = {
            let entries = world::group_map(&session.level)?;
            let group_data = crate::domain::guild_tail::entry_group_data(&entries[entry_index])
                .ok_or_else(|| CoreError::Parse("guild group data untyped".into()))?;
            let guild = crate::domain::guild_tail::as_guild(group_data)
                .ok_or_else(|| CoreError::Parse("guild group data untyped".into()))?;
            (
                guild.guild_name.clone(),
                crate::domain::guild_tail::guild_player_uids(guild)
                    .first()
                    .copied(),
            )
        };
        if admin_uid == Some(player_id) {
            return Ok(false);
        }
        progress(&format!(
            "Deleting player {nickname} from guild {guild_name}"
        ));
        // Drop the player's own character handle and their member row. uesave re-serializes
        // the structured guild on save, so removing the row in place is the whole write.
        let entries = world::group_map_mut(&mut session.level)?;
        if let Some(group_data) =
            crate::domain::guild_tail::entry_group_data_mut(&mut entries[entry_index])
        {
            group_data.individual_character_handle_ids.retain(|handle| {
                props::guid_to_uuid(&handle.instance_id) != player_id
                    && props::guid_to_uuid(&handle.guid) != player_id
            });
            if let Some(guild) = crate::domain::guild_tail::as_guild_mut(group_data) {
                crate::domain::guild_tail::remove_player(guild, player_id);
            }
        }
    }

    let (item_container_ids, character_container_ids) =
        delete_player_and_pals_for_guild(session, game_data, player_id, &details, progress)?;

    progress(&format!("Deleting map objects of player {nickname}"));
    if let Some(values) = world::map_object_values_mut(&mut session.level)? {
        values.retain(|map_object| {
            !crate::domain::guild::should_delete_map_object(map_object, None, &[player_id])
        });
    }

    progress(&format!("Deleting item containers of player {nickname}"));
    crate::domain::containers::delete_item_containers(session, &item_container_ids)?;

    progress(&format!(
        "Deleting character containers of player {nickname}"
    ));
    crate::domain::containers::delete_character_containers(session, &character_container_ids)?;
    Ok(true)
}

/// Deletes every pal the player's own pal box and party reference, then the player's
/// character-map entry, file ref, and `LoadedPlayer`. Returns the five item-container ids
/// and two character-container ids the CALLER must still delete.
///
/// Does NOT remove the deleted pals' guild character handles, so their
/// `individual_character_handle_ids` entries are left dangling in the guild tail. (Base
/// pals, deleted via `pal::delete_guild_pals`, DO get theirs cleaned up -- intentional.)
pub(crate) fn delete_player_and_pals_for_guild(
    session: &mut SaveSession,
    _game_data: &GameData,
    player_id: uuid::Uuid,
    details: &PlayerDto,
    progress: &crate::progress::ProgressSink,
) -> Result<(Vec<uuid::Uuid>, Vec<uuid::Uuid>), CoreError> {
    let nickname = &details.nickname;
    progress(&format!(
        "Deleting player {nickname} with {} pals",
        details.pals.len()
    ));

    let item_container_ids: Vec<uuid::Uuid> = [
        &details.common_container,
        &details.essential_container,
        &details.weapon_load_out_container,
        &details.player_equipment_armor_container,
        &details.food_equip_container,
    ]
    .into_iter()
    .flatten()
    .map(|container| container.id)
    .collect();
    let character_container_ids: Vec<uuid::Uuid> = [details.otomo_container_id, details.pal_box_id]
        .into_iter()
        .flatten()
        .collect();

    let box_pal_ids: Vec<uuid::Uuid> = details
        .pal_box
        .as_ref()
        .map(|container| {
            container
                .slots
                .iter()
                .filter_map(|slot| slot.pal_id)
                .collect()
        })
        .unwrap_or_default();
    progress(&format!(
        "Deleting {} pals of player {nickname} from PalBox",
        box_pal_ids.len()
    ));
    for pal_id in box_pal_ids {
        crate::domain::pal::delete_pal_entry(session, pal_id);
    }

    let party_pal_ids: Vec<uuid::Uuid> = details
        .party
        .as_ref()
        .map(|container| {
            container
                .slots
                .iter()
                .filter_map(|slot| slot.pal_id)
                .collect()
        })
        .unwrap_or_default();
    progress(&format!(
        "Deleting {} pals of player {nickname} from Party",
        party_pal_ids.len()
    ));
    for pal_id in party_pal_ids {
        crate::domain::pal::delete_pal_entry(session, pal_id);
    }

    session.loaded_players.remove(&player_id);
    world::character_map_mut(&mut session.level)?.retain(|entry| {
        !(world::entry_is_player(entry) && world::entry_player_uid(entry) == Some(player_id))
    });
    session.invalidate_performance_caches();
    session.player_file_refs.remove(&player_id);
    session.dps_scans.remove(&player_id);
    Ok((item_container_ids, character_container_ids))
}
