use super::*;

/// The message text is part of the wire contract (handlers surface it verbatim), hence
/// `CoreError::Other` rather than `CoreError::PlayerNotFound`, whose `Display` differs.
pub(crate) fn require_loaded_player(
    session: &SaveSession,
    player_id: uuid::Uuid,
) -> Result<(), CoreError> {
    if session.loaded_players.contains_key(&player_id) {
        Ok(())
    } else {
        Err(CoreError::Other(format!(
            "Player {player_id} not found in the save file."
        )))
    }
}

/// The player's (pal box, party) container ids, read off the player's own `.sav`, not Level.sav.
pub(crate) fn player_container_ids(
    session: &SaveSession,
    player_id: uuid::Uuid,
) -> Result<(uuid::Uuid, uuid::Uuid), CoreError> {
    let loaded = session.loaded_players.get(&player_id).ok_or_else(|| {
        CoreError::Other(format!("Player {player_id} not found in the save file."))
    })?;
    let save_data = crate::domain::player::save_data_props(&loaded.sav)?;
    let pal_box_id = crate::domain::player::container_id_from(save_data, "PalStorageContainerId")
        .ok_or_else(|| CoreError::Parse("PalStorageContainerId missing".into()))?;
    let party_id = crate::domain::player::container_id_from(save_data, "OtomoCharacterContainerId")
        .ok_or_else(|| CoreError::Parse("OtomoCharacterContainerId missing".into()))?;
    Ok((pal_box_id, party_id))
}

/// `CharacterContainerSaveData` key.ID -> entry position. Built check-then-build rather
/// than via an entry closure, which would borrow `session.level` inside a `&mut` borrow.
pub(crate) fn container_entry_index(
    session: &mut SaveSession,
    container_id: uuid::Uuid,
) -> Result<Option<usize>, CoreError> {
    if session.caches.character_container_index.is_none() {
        session.caches.character_container_index =
            Some(world::build_character_container_index(&session.level));
    }
    Ok(session
        .caches
        .character_container_index
        .as_ref()
        .expect("just built")
        .get(&container_id)
        .copied())
}

/// Registers a pal with its guild. `individual_character_handle_ids` is a typed
/// `PalGroupData` field uesave decodes natively, not part of the tail's raw blob.
fn append_guild_handle(
    session: &mut SaveSession,
    guild_id: uuid::Uuid,
    instance_id: uuid::Uuid,
) -> Result<(), CoreError> {
    let Some(entry_index) = crate::domain::guild::guild_entry_index(session, guild_id)? else {
        return Ok(());
    };
    let entries = world::group_map_mut(&mut session.level)?;
    if let Some(group_data) =
        crate::domain::guild_tail::entry_group_data_mut(&mut entries[entry_index])
    {
        group_data.individual_character_handle_ids.push(
            crate::ue::games::palworld::PalInstanceId {
                guid: props::uuid_to_guid(props::EMPTY_UUID),
                instance_id: props::uuid_to_guid(instance_id),
            },
        );
    }
    Ok(())
}

/// Removes every guild handle matching `target_id` on EITHER id field -- a handle can carry it in `guid` rather than `instance_id`.
pub(crate) fn remove_guild_handle(
    session: &mut SaveSession,
    guild_id: uuid::Uuid,
    target_id: uuid::Uuid,
) -> Result<(), CoreError> {
    let Some(entry_index) = crate::domain::guild::guild_entry_index(session, guild_id)? else {
        return Ok(());
    };
    let entries = world::group_map_mut(&mut session.level)?;
    if let Some(group_data) =
        crate::domain::guild_tail::entry_group_data_mut(&mut entries[entry_index])
    {
        group_data.individual_character_handle_ids.retain(|handle| {
            props::guid_to_uuid(&handle.instance_id) != target_id
                && props::guid_to_uuid(&handle.guid) != target_id
        });
    }
    Ok(())
}

/// Removes the `CharacterSaveParameterMap` entry for `pal_id`. Caches are invalidated only
/// when an entry actually moved. Performs NO ownership check -- callers must scope.
pub fn delete_pal_entry(session: &mut SaveSession, pal_id: uuid::Uuid) {
    if let Ok(entries) = world::character_map_mut(&mut session.level) {
        if let Some(position) = entries
            .iter()
            .position(|entry| world::entry_instance_id(entry) == Some(pal_id))
        {
            entries.remove(position);
            session.invalidate_performance_caches();
        }
    }
}

/// Creates a pal in the player's pal box or party.
///
/// The mutated container is the pal box only when `container_id` names it, the party
/// otherwise -- but the caller's raw `container_id` is what gets written into the new
/// pal's `SlotID.ContainerId`, so an unrecognized id lands the pal in the party while
/// labelling it otherwise.
pub fn add_player_pal(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    character_id: &str,
    nickname: &str,
    container_id: uuid::Uuid,
    storage_slot: Option<i32>,
) -> Result<Option<PalDto>, CoreError> {
    require_loaded_player(session, player_id)?;
    let (pal_box_id, party_id) = player_container_ids(session, player_id)?;
    let target_container_id = if container_id == pal_box_id {
        pal_box_id
    } else {
        party_id
    };
    let Some(entry_index) = container_entry_index(session, target_container_id)? else {
        return Ok(None);
    };
    let new_pal_id = uuid::Uuid::new_v4();
    let Some(slot_index) = crate::domain::containers::character_container_add_pal(
        &mut session.level,
        entry_index,
        new_pal_id,
        storage_slot,
    )?
    else {
        return Ok(None); // container full
    };
    let guild_id = crate::domain::guild::find_player_guild_id(session, player_id)?;
    let entry = new_pal_entry(
        character_id,
        new_pal_id,
        player_id,
        container_id,
        slot_index,
        guild_id,
        nickname,
        game_data,
    );
    // A freshly added pal keeps `new_pal_entry`'s placeholder Hp; it is not recomputed here.
    ensure_pal_property_schemas(&mut session.level);
    world::character_map_mut(&mut session.level)?.push(entry);
    if let Some(guild) = guild_id {
        append_guild_handle(session, guild, new_pal_id)?;
    }
    session.invalidate_performance_caches();
    let entries = world::character_map(&session.level)?;
    Ok(entries
        .last()
        .and_then(|e| pal_dto_from_entry(e, game_data)))
}

/// Creates a pal in the player's box from a full DTO, preserving every stat/talent/skill
/// it carries. Container and slot placement follow `add_player_pal`. The new pal is owned
/// by `player_id`, but a `dto.owner_uid` of `Some` overwrites that, so an imported pal
/// keeps the owner it was stored with.
pub fn add_player_pal_from_dto(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    pal_dto: &PalDto,
    container_id: uuid::Uuid,
    storage_slot: Option<i32>,
) -> Result<Option<PalDto>, CoreError> {
    require_loaded_player(session, player_id)?;
    let (pal_box_id, party_id) = player_container_ids(session, player_id)?;
    let target_container_id = if container_id == pal_box_id {
        pal_box_id
    } else {
        party_id
    };
    let Some(entry_index) = container_entry_index(session, target_container_id)? else {
        return Ok(None);
    };
    let new_pal_id = uuid::Uuid::new_v4();
    let Some(slot_index) = crate::domain::containers::character_container_add_pal(
        &mut session.level,
        entry_index,
        new_pal_id,
        storage_slot,
    )?
    else {
        return Ok(None); // container full
    };
    let guild_id = crate::domain::guild::find_player_guild_id(session, player_id)?;
    let mut entry = new_pal_entry(
        &pal_dto.character_id,
        new_pal_id,
        player_id,
        container_id,
        slot_index,
        guild_id,
        pal_dto.nickname.as_deref().unwrap_or(&pal_dto.character_id),
        game_data,
    );
    let mut incoming = pal_dto.clone();
    incoming.instance_id = new_pal_id;
    incoming.storage_id = container_id; // inert: apply_pal_dto never moves ContainerId
    incoming.storage_slot = slot_index as i64;
    if let Some(save_parameter) = world::entry_save_parameter_mut(&mut entry) {
        apply_pal_dto(save_parameter, &incoming, false, game_data);
    }
    ensure_pal_property_schemas(&mut session.level);
    world::character_map_mut(&mut session.level)?.push(entry);
    if let Some(guild) = guild_id {
        append_guild_handle(session, guild, new_pal_id)?;
    }
    session.invalidate_performance_caches();
    let entries = world::character_map(&session.level)?;
    Ok(entries
        .last()
        .and_then(|e| pal_dto_from_entry(e, game_data)))
}

/// Creates a pal in a guild base's worker container. A base pal has no player owner, but
/// `OwnerPlayerUId` is still written -- as the nil guid, not removed. That is what the
/// save format carries for base pals.
pub fn add_guild_pal(
    session: &mut SaveSession,
    game_data: &GameData,
    guild_id: uuid::Uuid,
    base_id: uuid::Uuid,
    character_id: &str,
    nickname: &str,
    storage_slot: Option<i32>,
) -> Result<Option<PalDto>, CoreError> {
    if !session.loaded_guilds.contains(&guild_id) {
        return Err(CoreError::Other(format!(
            "Guild {guild_id} not found in the save file."
        )));
    }
    let base_camp_entries = world::base_camp_map(&session.level)?
        .map(|entries| entries.as_slice())
        .unwrap_or(&[]);
    let Some((base_guild, worker_container_id)) = base_camp_entries
        .iter()
        .find(|entry| props::as_uuid(&entry.key) == Some(base_id))
        .and_then(crate::domain::guild::base_guild_and_container)
    else {
        return Err(CoreError::Other(format!(
            "Base {base_id} not found in the guild {guild_id}."
        )));
    };
    let Some(entry_index) = container_entry_index(session, worker_container_id)? else {
        return Ok(None);
    };
    let new_pal_id = uuid::Uuid::new_v4();
    let Some(slot_index) = crate::domain::containers::character_container_add_pal(
        &mut session.level,
        entry_index,
        new_pal_id,
        storage_slot,
    )?
    else {
        return Ok(None);
    };
    let entry = new_pal_entry(
        character_id,
        new_pal_id,
        props::EMPTY_UUID,
        worker_container_id,
        slot_index,
        Some(base_guild),
        nickname,
        game_data,
    );
    ensure_pal_property_schemas(&mut session.level);
    world::character_map_mut(&mut session.level)?.push(entry);
    append_guild_handle(session, guild_id, new_pal_id)?;
    session.invalidate_performance_caches();
    let entries = world::character_map(&session.level)?;
    Ok(entries
        .last()
        .and_then(|e| pal_dto_from_entry(e, game_data)))
}

/// Clones one of a player's own pals into their pal box. Two deliberate quirks:
/// - Slot index 0 is treated as "no free slot" and the clone is refused.
/// - A refused clone (slot 0, or a source pal this player does not own) leaves the
///   reserved slot behind in the pal box, referencing a pal id that never gets created.
///   Callers depend on that state; do not clean it.
pub fn clone_pal(
    session: &mut SaveSession,
    game_data: &GameData,
    dto: &PalDto,
) -> Result<Option<PalDto>, CoreError> {
    // The literal "None" in this message is part of the wire contract.
    let owner_id = match dto.owner_uid {
        Some(id) => id,
        None => {
            return Err(CoreError::Other(
                "Player None not found in the save file.".to_string(),
            ))
        }
    };
    require_loaded_player(session, owner_id)?;
    let (pal_box_id, _) = player_container_ids(session, owner_id)?;
    let Some(container_index) = container_entry_index(session, pal_box_id)? else {
        return Ok(None);
    };
    let new_pal_id = uuid::Uuid::new_v4();
    let Some(slot_index) = crate::domain::containers::character_container_add_pal(
        &mut session.level,
        container_index,
        new_pal_id,
        None,
    )?
    else {
        return Ok(None); // pal box has no free slot at all
    };
    if slot_index == 0 {
        return Ok(None); // slot 0 is refused -- see this function's doc comment
    }
    let source_entry = {
        let entries = world::character_map(&session.level)?;
        entries
            .iter()
            .find(|entry| {
                world::entry_instance_id(entry) == Some(dto.instance_id)
                    && world::entry_save_parameter(entry)
                        .and_then(|params| param(params, "OwnerPlayerUId").and_then(props::as_uuid))
                        == Some(owner_id)
            })
            .cloned()
    };
    let Some(mut cloned_entry) = source_entry else {
        return Ok(None);
    };
    // A clone gets a fresh instance id and a nil key PlayerUId.
    if let Some(key_props) = props::struct_props_mut(&mut cloned_entry.key) {
        key_props.insert("InstanceId", props::guid_property(new_pal_id));
        key_props.insert("PlayerUId", props::guid_property(props::EMPTY_UUID));
    }
    let nickname = dto
        .nickname
        .clone()
        .unwrap_or_else(|| dto.character_id.clone());
    if let Some(save_parameter) = world::entry_save_parameter_mut(&mut cloned_entry) {
        save_parameter.insert("NickName", props::str_property(&nickname));
        // SlotIndex only; the clone inherits the source pal's ContainerId.
        let slot_key = if save_parameter.0.contains_key(&PropertyKey::from("SlotID")) {
            "SlotID"
        } else {
            "SlotId"
        };
        if let Some(slot_struct) = save_parameter
            .0
            .get_mut(&PropertyKey::from(slot_key))
            .and_then(props::struct_props_mut)
        {
            slot_struct.insert("SlotIndex", props::int_property(slot_index));
        }
    }
    world::character_map_mut(&mut session.level)?.push(cloned_entry);
    if let Some(guild_id) = crate::domain::guild::find_player_guild_id(session, owner_id)? {
        append_guild_handle(session, guild_id, new_pal_id)?;
    }
    session.invalidate_performance_caches();
    let entries = world::character_map(&session.level)?;
    Ok(entries
        .last()
        .and_then(|e| pal_dto_from_entry(e, game_data)))
}

/// Clones a pal within a guild base's worker container. Unlike `clone_pal`, slot index 0
/// is a valid destination here; the source pal must already be in this base's container.
pub fn clone_guild_pal(
    session: &mut SaveSession,
    game_data: &GameData,
    guild_id: uuid::Uuid,
    base_id: uuid::Uuid,
    dto: &PalDto,
) -> Result<Option<PalDto>, CoreError> {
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
    let Some(container_index) = container_entry_index(session, worker_container_id)? else {
        return Ok(None);
    };
    let new_pal_id = uuid::Uuid::new_v4();
    let Some(slot_index) = crate::domain::containers::character_container_add_pal(
        &mut session.level,
        container_index,
        new_pal_id,
        None,
    )?
    else {
        return Ok(None);
    };
    let source_entry = {
        let entries = world::character_map(&session.level)?;
        entries
            .iter()
            .find(|entry| {
                world::entry_instance_id(entry) == Some(dto.instance_id)
                    && world::entry_save_parameter(entry)
                        .map(crate::domain::guild::base_container_membership)
                        == Some(Some(worker_container_id))
            })
            .cloned()
    };
    let Some(mut cloned_entry) = source_entry else {
        return Ok(None);
    };
    if let Some(key_props) = props::struct_props_mut(&mut cloned_entry.key) {
        key_props.insert("InstanceId", props::guid_property(new_pal_id));
        key_props.insert("PlayerUId", props::guid_property(props::EMPTY_UUID));
    }
    let nickname = dto
        .nickname
        .clone()
        .unwrap_or_else(|| dto.character_id.clone());
    if let Some(save_parameter) = world::entry_save_parameter_mut(&mut cloned_entry) {
        save_parameter.insert("NickName", props::str_property(&nickname));
        // `OwnerPlayerUId` is left on the clone, as `add_guild_pal` leaves it.
        let slot_key = if save_parameter.0.contains_key(&PropertyKey::from("SlotID")) {
            "SlotID"
        } else {
            "SlotId"
        };
        if let Some(slot_struct) = save_parameter
            .0
            .get_mut(&PropertyKey::from(slot_key))
            .and_then(props::struct_props_mut)
        {
            slot_struct.insert("SlotIndex", props::int_property(slot_index));
        }
    }
    world::character_map_mut(&mut session.level)?.push(cloned_entry);
    append_guild_handle(session, guild_id, new_pal_id)?;
    session.invalidate_performance_caches();
    let entries = world::character_map(&session.level)?;
    Ok(entries
        .last()
        .and_then(|e| pal_dto_from_entry(e, game_data)))
}

/// Moves one of a player's own pals between their pal box and party. Ownership is checked
/// BEFORE any container is touched: a bogus `pal_id` must not leave a phantom slot.
pub fn move_pal(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    pal_id: uuid::Uuid,
    container_id: uuid::Uuid,
) -> Result<Option<PalDto>, CoreError> {
    require_loaded_player(session, player_id)?;
    let owns_pal = world::character_map(&session.level)?.iter().any(|entry| {
        !world::entry_is_player(entry)
            && world::entry_instance_id(entry) == Some(pal_id)
            && world::entry_save_parameter(entry)
                .and_then(|params| param(params, "OwnerPlayerUId").and_then(props::as_uuid))
                == Some(player_id)
    });
    if !owns_pal {
        return Err(CoreError::PalNotFound(pal_id));
    }
    let (pal_box_id, party_id) = player_container_ids(session, player_id)?;
    let (source_id, target_id) = if container_id == pal_box_id {
        (party_id, pal_box_id)
    } else if container_id == party_id {
        (pal_box_id, party_id)
    } else {
        return Ok(None); // container id belongs to neither the box nor the party
    };
    let Some(target_index) = container_entry_index(session, target_id)? else {
        return Ok(None);
    };
    let Some(source_index) = container_entry_index(session, source_id)? else {
        return Ok(None);
    };
    let Some(slot_index) = crate::domain::containers::character_container_add_pal(
        &mut session.level,
        target_index,
        pal_id,
        None,
    )?
    else {
        return Ok(None); // target full -> handler warning "Pal container is full"
    };
    crate::domain::containers::character_container_remove_pal(
        &mut session.level,
        source_index,
        pal_id,
    )?;
    // The pal's own ContainerId is left as-is; only SlotIndex is rewritten.
    let entries = world::character_map_mut(&mut session.level)?;
    if let Some(entry) = entries
        .iter_mut()
        .find(|entry| world::entry_instance_id(entry) == Some(pal_id))
    {
        if let Some(save_parameter) = world::entry_save_parameter_mut(entry) {
            let slot_key = if save_parameter.0.contains_key(&PropertyKey::from("SlotID")) {
                "SlotID"
            } else {
                "SlotId"
            };
            if let Some(slot_struct) = save_parameter
                .0
                .get_mut(&PropertyKey::from(slot_key))
                .and_then(props::struct_props_mut)
            {
                slot_struct.insert("SlotIndex", props::int_property(slot_index));
            }
        }
    }
    let entries = world::character_map(&session.level)?;
    Ok(entries
        .iter()
        .find(|entry| world::entry_instance_id(entry) == Some(pal_id))
        .and_then(|entry| pal_dto_from_entry(entry, game_data)))
}
