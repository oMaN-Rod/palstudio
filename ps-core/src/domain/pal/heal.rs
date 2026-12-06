use super::*;
use std::collections::HashSet;

fn pal_owned_by_player(
    session: &SaveSession,
    pal_id: uuid::Uuid,
    player_id: uuid::Uuid,
) -> Result<bool, CoreError> {
    Ok(world::character_map(&session.level)?.iter().any(|entry| {
        !world::entry_is_player(entry)
            && world::entry_instance_id(entry) == Some(pal_id)
            && world::entry_save_parameter(entry)
                .and_then(|params| param(params, "OwnerPlayerUId").and_then(props::as_uuid))
                == Some(player_id)
    }))
}

/// Whether `pal_id` occupies a slot in the container at `container_index`, per the
/// container's own `Slots` array. Membership is checked against the container rather than
/// the pal's own `SlotId` property: a pal created this session spells that key "SlotID"
/// and would not be recognized, wrongly forbidding a delete right after an add. The
/// `Slots` array still correctly rejects a pal belonging to a different base.
fn pal_in_character_container(
    level: &crate::ue::Save,
    container_index: usize,
    pal_id: uuid::Uuid,
) -> bool {
    crate::domain::containers::read_character_container(level, container_index)
        .map(|view| view.slots.iter().any(|slot| slot.pal_id == Some(pal_id)))
        .unwrap_or(false)
}

/// Deletes pals owned by `player_id`: from both containers, from the guild handles, then
/// the `CharacterSaveParameterMap` entry itself.
///
/// Ownership is checked BEFORE any mutation and a pal this player does not own is a hard
/// `PalNotFound`: `delete_pal_entry` matches on instance id alone, so without this guard
/// one player could delete another's pal.
pub fn delete_player_pals(
    session: &mut SaveSession,
    player_id: uuid::Uuid,
    pal_ids: &[uuid::Uuid],
) -> Result<(), CoreError> {
    require_loaded_player(session, player_id)?;
    let (pal_box_id, party_id) = player_container_ids(session, player_id)?;
    let guild_id = crate::domain::guild::find_player_guild_id(session, player_id)?;
    for pal_id in pal_ids {
        if !pal_owned_by_player(session, *pal_id, player_id)? {
            return Err(CoreError::PalNotFound(*pal_id));
        }
        for container_id in [pal_box_id, party_id] {
            if let Some(container_index) = container_entry_index(session, container_id)? {
                crate::domain::containers::character_container_remove_pal(
                    &mut session.level,
                    container_index,
                    *pal_id,
                )?;
            }
        }
        if let Some(guild) = guild_id {
            remove_guild_handle(session, guild, *pal_id)?;
        }
        delete_pal_entry(session, *pal_id);
    }
    Ok(())
}

/// Deletes pals from a guild base's worker container.
///
/// The "Base ... not found in the guild ..." error fires when the GUILD doesn't resolve;
/// an unresolvable `base_id` within a loaded guild is tolerated. Base membership is
/// checked BEFORE any mutation, a non-member pal being a hard `PalNotFound`.
pub fn delete_guild_pals(
    session: &mut SaveSession,
    guild_id: uuid::Uuid,
    base_id: uuid::Uuid,
    pal_ids: &[uuid::Uuid],
) -> Result<(), CoreError> {
    if !session.loaded_guilds.contains(&guild_id) {
        return Err(CoreError::Other(format!(
            "Base {base_id} not found in the guild {guild_id}."
        )));
    }
    let worker_container_id = world::base_camp_map(&session.level)?
        .map(|entries| entries.as_slice())
        .unwrap_or(&[])
        .iter()
        .find(|entry| props::as_uuid(&entry.key) == Some(base_id))
        .and_then(crate::domain::guild::base_guild_and_container)
        .map(|(_, container)| container);
    for pal_id in pal_ids {
        if let Some(container_id) = worker_container_id {
            if let Some(container_index) = container_entry_index(session, container_id)? {
                if !pal_in_character_container(&session.level, container_index, *pal_id) {
                    return Err(CoreError::PalNotFound(*pal_id));
                }
                crate::domain::containers::character_container_remove_pal(
                    &mut session.level,
                    container_index,
                    *pal_id,
                )?;
            }
        }
        remove_guild_handle(session, guild_id, *pal_id)?;
        delete_pal_entry(session, *pal_id);
    }
    Ok(())
}

/// Heals each pal in `pal_ids`. An unresolved id is skipped. Player entries are never touched.
pub fn heal_pals(
    session: &mut SaveSession,
    game_data: &GameData,
    pal_ids: &[uuid::Uuid],
) -> Result<(), CoreError> {
    let target_ids: HashSet<uuid::Uuid> = pal_ids.iter().copied().collect();
    let entries = world::character_map_mut(&mut session.level)?;
    for entry in entries.iter_mut() {
        if world::entry_is_player(entry) {
            continue;
        }
        let Some(instance_id) = world::entry_instance_id(entry) else {
            continue;
        };
        if !target_ids.contains(&instance_id) {
            continue;
        }
        let character_id = world::entry_save_parameter(entry)
            .and_then(|params| param(params, "CharacterID").and_then(props::as_str))
            .unwrap_or("")
            .to_string();
        if let Some(save_parameter) = world::entry_save_parameter_mut(entry) {
            heal_save_parameter(save_parameter, &character_id, game_data);
        }
    }
    Ok(())
}

pub fn heal_all_player_pals(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
) -> Result<(), CoreError> {
    require_loaded_player(session, player_id)?;
    let owned_ids: Vec<uuid::Uuid> = world::character_map(&session.level)?
        .iter()
        .filter(|entry| !world::entry_is_player(entry))
        .filter(|entry| {
            world::entry_save_parameter(entry)
                .and_then(|params| param(params, "OwnerPlayerUId").and_then(props::as_uuid))
                == Some(player_id)
        })
        .filter_map(world::entry_instance_id)
        .collect();
    heal_pals(session, game_data, &owned_ids)
}

/// Heals every pal in a base's worker container.
pub fn heal_all_base_pals(
    session: &mut SaveSession,
    game_data: &GameData,
    guild_id: uuid::Uuid,
    base_id: uuid::Uuid,
) -> Result<(), CoreError> {
    if !session.loaded_guilds.contains(&guild_id) {
        return Err(CoreError::Other(format!(
            "Base {base_id} not found in the guild {guild_id}."
        )));
    }
    let base_camp_entries = world::base_camp_map(&session.level)?
        .map(|entries| entries.as_slice())
        .unwrap_or(&[]);
    let Some((_, worker_container_id)) = base_camp_entries
        .iter()
        .find(|entry| props::as_uuid(&entry.key) == Some(base_id))
        .and_then(crate::domain::guild::base_guild_and_container)
    else {
        return Err(CoreError::Other(format!(
            "Base {base_id} not found in the guild {guild_id}."
        )));
    };
    let base_pal_ids: Vec<uuid::Uuid> = world::character_map(&session.level)?
        .iter()
        .filter(|entry| !world::entry_is_player(entry))
        .filter_map(|entry| {
            let save_parameter = world::entry_save_parameter(entry)?;
            if crate::domain::guild::base_container_membership(save_parameter)
                == Some(worker_container_id)
            {
                world::entry_instance_id(entry)
            } else {
                None
            }
        })
        .collect();
    heal_pals(session, game_data, &base_pal_ids)
}

/// Every player container id in the save mapped to its owning player. A player whose
/// own `.sav` cannot be read contributes nothing rather than aborting the restore:
/// a save can hold player entries whose file was never opened, and failing wholesale
/// over one of them is the opposite of what a repair is for.
fn player_container_owners(
    session: &mut SaveSession,
) -> std::collections::HashMap<uuid::Uuid, uuid::Uuid> {
    let player_ids: Vec<uuid::Uuid> = session.player_summaries.keys().copied().collect();
    let mut owners = std::collections::HashMap::new();
    for player_id in player_ids {
        if crate::transfer::ensure_player_gvas_loaded(session, player_id).is_err() {
            continue;
        }
        let Ok((pal_box_id, party_id)) = player_container_ids(session, player_id) else {
            continue;
        };
        owners.insert(pal_box_id, player_id);
        owners.insert(party_id, player_id);
    }
    owners
}

/// The pal's container, under either spelling of the slot key: a single-spelling read
/// would find no container for every pal written the other way and silently assign it
/// no owner.
fn slot_container_id(save_parameter: &Properties) -> Option<uuid::Uuid> {
    param(save_parameter, "SlotID")
        .or_else(|| param(save_parameter, "SlotId"))
        .and_then(props::struct_props)
        .and_then(|slot| slot.0.get(&PropertyKey::from("ContainerId")))
        .and_then(props::struct_props)
        .and_then(|container| container.0.get(&PropertyKey::from("ID")))
        .and_then(props::as_uuid)
}

/// Absent or nil is ownerless. A key that is present but not readable as a guid is
/// NOT judged ownerless: nothing established what it holds, so nothing may overwrite it.
fn is_ownerless(save_parameter: &Properties) -> bool {
    match param(save_parameter, "OwnerPlayerUId") {
        None => true,
        Some(property) => match props::as_uuid(property) {
            Some(uid) => uid == props::EMPTY_UUID,
            None => false,
        },
    }
}

/// The read half `restore_all` and `count_restorable` share, so a dry run can never
/// predict a different pair from the one the real run produces.
fn restore_targets(
    session: &mut SaveSession,
) -> Result<
    (
        Vec<uuid::Uuid>,
        std::collections::HashMap<uuid::Uuid, uuid::Uuid>,
    ),
    CoreError,
> {
    let container_owner = player_container_owners(session);
    let mut restorable = Vec::new();
    let mut owner_for = std::collections::HashMap::new();
    for entry in world::character_map(&session.level)? {
        if world::entry_is_player(entry) {
            continue;
        }
        let Some(instance_id) = world::entry_instance_id(entry) else {
            continue;
        };
        let Some(save_parameter) = world::entry_save_parameter(entry) else {
            continue;
        };
        restorable.push(instance_id);
        if !is_ownerless(save_parameter) {
            continue;
        }
        let Some(container_id) = slot_container_id(save_parameter) else {
            continue;
        };
        if let Some(owner_uid) = container_owner.get(&container_id) {
            owner_for.insert(instance_id, *owner_uid);
        }
    }
    Ok((restorable, owner_for))
}

/// What `restore_all` would return, without writing. See the note on `restore_targets`.
pub fn count_restorable(session: &mut SaveSession) -> Result<(usize, usize), CoreError> {
    let (restorable, owner_for) = restore_targets(session)?;
    Ok((restorable.len(), owner_for.len()))
}

/// Heals and recomputes HP for every non-player pal in `CharacterSaveParameterMap`, and
/// gives an ownerless pal the owner of the player container holding it. Returns
/// (restored, owners_assigned). Dimensional storage is not covered.
pub fn restore_all(
    session: &mut SaveSession,
    game_data: &GameData,
) -> Result<(usize, usize), CoreError> {
    let (restorable, owner_for) = restore_targets(session)?;
    heal_pals(session, game_data, &restorable)?;

    let mut owners_assigned = 0usize;
    let entries = world::character_map_mut(&mut session.level)?;
    for entry in entries.iter_mut() {
        if world::entry_is_player(entry) {
            continue;
        }
        let Some(instance_id) = world::entry_instance_id(entry) else {
            continue;
        };
        let owner_uid = owner_for.get(&instance_id).copied();
        let Some(save_parameter) = world::entry_save_parameter_mut(entry) else {
            continue;
        };
        // `read_save_parameter_dto`, not `pal_dto_from_entry`: the two differ only in
        // `group_id`, which `max_hp_for` never reads, and this one cannot fail, so the
        // count returned here is exactly the one the read pass above predicted.
        let dto = read_save_parameter_dto(save_parameter, instance_id, false, game_data);
        let current_is_lucky = param(save_parameter, "IsRarePal")
            .and_then(props::as_bool)
            .unwrap_or(false);
        let current_is_awakened = param(save_parameter, "bIsAwakening")
            .and_then(props::as_bool)
            .unwrap_or(false);
        let boosted = dto.character_id.to_uppercase().starts_with("BOSS_") || current_is_lucky;
        let max_hp = max_hp_for(&dto, boosted, current_is_awakened, game_data);
        save_parameter.insert("Hp", props::fixed_point64_property(max_hp));
        save_parameter.0.shift_remove(&PropertyKey::from("HP"));

        if let Some(owner_uid) = owner_uid {
            save_parameter.insert("OwnerPlayerUId", props::guid_property(owner_uid));
            owners_assigned += 1;
        }
    }

    // Entries are written in place, so every position-keyed cache stays correct. This
    // one is not: a newly owned pal raises that player's count. Dropping it makes the
    // next `extract_summaries` recount; the summaries already built keep the old number
    // until then, which is what a plugin run's `player.pal_count` goes on reading.
    if owners_assigned > 0 {
        session.caches.pal_owner_counts = None;
    }
    Ok((restorable.len(), owners_assigned))
}
