use super::*;

// DPS ops read and write `SaveParameterArray` in the player's own `_dps.sav`, never
// `Level.sav`, so none of them invalidate `session.caches`: nothing there indexes DPS data.

fn dps_slots_mut(loaded: &mut crate::session::LoadedPlayer) -> Option<&mut Vec<StructValue>> {
    let dps_save = loaded.dps.as_mut()?;
    props::struct_values_mut(
        dps_save
            .root
            .properties
            .0
            .get_mut(&PropertyKey::from("SaveParameterArray"))?,
    )
}

/// The first slot whose `CharacterID` is absent or the literal `"None"` -- DPS slots are recycled in place, never removed.
fn first_empty_dps_slot(slots: &[StructValue]) -> Option<usize> {
    slots.iter().position(|slot| {
        let StructValue::Struct(slot_props) = slot else {
            return false;
        };
        let Some(save_parameter) = slot_props
            .0
            .get(&PropertyKey::from("SaveParameter"))
            .and_then(props::struct_props)
        else {
            return true;
        };
        match param(save_parameter, "CharacterID").and_then(props::as_str) {
            None => true,
            Some("None") => true,
            Some(_) => false,
        }
    })
}

/// Empties a DPS/GPS slot's `SaveParameter` bag in place. Shared with `domain::gps`.
/// - `IsRarePal` is deliberately left in place: a recycled slot keeps the previous
///   occupant's luck flag.
/// - The status-point lists are cleared in place rather than reinserted, so the arrays
///   keep the tag metadata they were parsed with.
pub(crate) fn reset_dps_save_parameter(save_parameter: &mut Properties) {
    save_parameter.insert("CharacterID", props::name_property("None"));
    save_parameter.insert("NickName", props::str_property(""));
    save_parameter.insert("FilteredNickName", props::str_property(""));
    save_parameter.insert("OwnerPlayerUId", props::guid_property(props::EMPTY_UUID));
    save_parameter.insert("Hp", props::fixed_point64_property(0));
    for name in [
        "Exp",
        "Level",
        "Rank",
        "Rank_HP",
        "Rank_Attack",
        "Rank_Defence",
        "Rank_CraftSpeed",
        "MasteredWaza",
        "GotWorkSuitabilityAddRankList",
    ] {
        save_parameter.0.shift_remove(&PropertyKey::from(name));
    }
    save_parameter.insert("Talent_HP", props::byte_property(0));
    save_parameter.insert("Talent_Shot", props::byte_property(0));
    save_parameter.insert("Talent_Defense", props::byte_property(0));
    save_parameter.insert("EquipWaza", props::enum_array_property(vec![]));
    save_parameter.insert("PassiveSkillList", props::name_array_property(vec![]));
    // SlotIndex -1 marks the slot vacant; ContainerId is left as it was.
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
        slot_struct.insert("SlotIndex", props::int_property(-1));
    }
    for list_name in ["GotStatusPointList", "GotExStatusPointList"] {
        if let Some(values) = save_parameter
            .0
            .get_mut(&PropertyKey::from(list_name))
            .and_then(props::struct_values_mut)
        {
            values.clear();
        }
    }
}

pub fn add_player_dps_pal(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    character_id: &str,
    nickname: &str,
    storage_slot: Option<i32>,
) -> Result<Option<(i32, PalDto)>, CoreError> {
    require_loaded_player(session, player_id)?;
    let loaded = session.loaded_players.get_mut(&player_id).expect("checked");
    let Some(slots) = dps_slots_mut(loaded) else {
        return Ok(None);
    };
    let slot_index = match storage_slot {
        Some(requested) if requested >= 0 && (requested as usize) < slots.len() => {
            requested as usize
        }
        Some(_) => return Ok(None),
        None => match first_empty_dps_slot(slots) {
            Some(found) => found,
            None => return Ok(None),
        },
    };
    let new_instance_id = uuid::Uuid::new_v4();
    {
        let StructValue::Struct(slot_props) = &mut slots[slot_index] else {
            return Ok(None);
        };
        if let Some(id_struct) = slot_props
            .0
            .get_mut(&PropertyKey::from("InstanceId"))
            .and_then(props::struct_props_mut)
        {
            id_struct.insert("InstanceId", props::guid_property(new_instance_id));
        }
        let Some(save_parameter) = slot_props
            .0
            .get_mut(&PropertyKey::from("SaveParameter"))
            .and_then(props::struct_props_mut)
        else {
            return Ok(None);
        };
        // FullStomach is sized from the slot's PREVIOUS occupant, not the new
        // species -- so a recycled slot can start off with the wrong species'
        // max. This is the contract; nothing rewrites it afterwards.
        let previous_character_id = param(save_parameter, "CharacterID")
            .and_then(props::as_str)
            .unwrap_or("")
            .to_string();
        reset_dps_save_parameter(save_parameter);
        save_parameter.insert(
            "FullStomach",
            props::float_property(max_stomach_for(&previous_character_id, game_data) as f32),
        );
        save_parameter.insert("OwnerPlayerUId", props::guid_property(player_id));
        save_parameter.insert("CharacterID", props::name_property(character_id));
        save_parameter.insert("NickName", props::str_property(nickname));
        save_parameter.insert("FilteredNickName", props::str_property(nickname));
        save_parameter.insert("Gender", props::enum_property("EPalGenderType::Female"));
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
            slot_struct.insert("SlotIndex", props::int_property(0));
        }
        save_parameter.insert("GotStatusPointList", status_point_structs(&STATUS_NAMES));
        save_parameter.insert(
            "GotExStatusPointList",
            status_point_structs(&EX_STATUS_NAMES),
        );
        let dto = read_save_parameter_dto(save_parameter, new_instance_id, true, game_data);
        let boosted = dto.is_boss.unwrap_or(false) || dto.is_lucky.unwrap_or(false);
        let awakened = dto.is_awakened.unwrap_or(false);
        save_parameter.insert(
            "Hp",
            props::fixed_point64_property(max_hp_for(&dto, boosted, awakened, game_data)),
        );
    }
    let loaded = session.loaded_players.get(&player_id).expect("checked");
    let dps_save = loaded.dps.as_ref().expect("checked");
    let slots = props::struct_values(
        dps_save
            .root
            .properties
            .0
            .get(&PropertyKey::from("SaveParameterArray"))
            .unwrap(),
    )
    .unwrap();
    Ok(pal_dto_from_dps_slot(&slots[slot_index], game_data).map(|dto| (slot_index as i32, dto)))
}

/// Creates a pal in a player's DPS slot from a full DTO (a pal import). The
/// pal is always reowned to the destination player, unlike the GPS variant,
/// which clears the owner. `apply_pal_dto` writes Hp, so none is written here.
pub fn add_player_dps_pal_from_dto(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    pal_dto: &PalDto,
    storage_slot: Option<i32>,
) -> Result<Option<(i32, PalDto)>, CoreError> {
    require_loaded_player(session, player_id)?;
    let (pal_box_id, _party_id) = player_container_ids(session, player_id)?;
    let loaded = session.loaded_players.get_mut(&player_id).expect("checked");
    let Some(slots) = dps_slots_mut(loaded) else {
        return Ok(None);
    };
    let slot_index = match storage_slot {
        Some(requested) if requested >= 0 && (requested as usize) < slots.len() => {
            requested as usize
        }
        Some(_) => return Ok(None),
        None => match first_empty_dps_slot(slots) {
            Some(found) => found,
            None => return Ok(None),
        },
    };
    let new_instance_id = uuid::Uuid::new_v4();
    let mut incoming = pal_dto.clone();
    incoming.owner_uid = Some(player_id);
    incoming.instance_id = new_instance_id;
    incoming.storage_id = pal_box_id; // inert: apply_pal_dto never moves ContainerId
    incoming.storage_slot = 0;
    {
        let StructValue::Struct(slot_props) = &mut slots[slot_index] else {
            return Ok(None);
        };
        if let Some(id_struct) = slot_props
            .0
            .get_mut(&PropertyKey::from("InstanceId"))
            .and_then(props::struct_props_mut)
        {
            id_struct.insert("InstanceId", props::guid_property(new_instance_id));
        }
        let Some(save_parameter) = slot_props
            .0
            .get_mut(&PropertyKey::from("SaveParameter"))
            .and_then(props::struct_props_mut)
        else {
            return Ok(None);
        };
        apply_pal_dto(save_parameter, &incoming, true, game_data);
        save_parameter.insert("GotStatusPointList", status_point_structs(&STATUS_NAMES));
        save_parameter.insert(
            "GotExStatusPointList",
            status_point_structs(&EX_STATUS_NAMES),
        );
    }
    let loaded = session.loaded_players.get(&player_id).expect("checked");
    let dps_save = loaded.dps.as_ref().expect("checked");
    let slots = props::struct_values(
        dps_save
            .root
            .properties
            .0
            .get(&PropertyKey::from("SaveParameterArray"))
            .unwrap(),
    )
    .unwrap();
    Ok(pal_dto_from_dps_slot(&slots[slot_index], game_data).map(|dto| (slot_index as i32, dto)))
}

pub fn clone_dps_pal(
    session: &mut SaveSession,
    game_data: &GameData,
    dto: &PalDto,
) -> Result<Option<(i32, PalDto)>, CoreError> {
    let owner_id = match dto.owner_uid {
        Some(id) => id,
        None => {
            return Err(CoreError::Other(
                "Player None not found in the save file.".to_string(),
            ))
        }
    };
    require_loaded_player(session, owner_id)?;
    let loaded = session.loaded_players.get_mut(&owner_id).expect("checked");
    let Some(slots) = dps_slots_mut(loaded) else {
        return Ok(None);
    };
    let Some(slot_index) = first_empty_dps_slot(slots) else {
        return Ok(None);
    };
    let new_instance_id = uuid::Uuid::new_v4();
    {
        let StructValue::Struct(slot_props) = &mut slots[slot_index] else {
            return Ok(None);
        };
        if let Some(id_struct) = slot_props
            .0
            .get_mut(&PropertyKey::from("InstanceId"))
            .and_then(props::struct_props_mut)
        {
            id_struct.insert("InstanceId", props::guid_property(new_instance_id));
        }
        let Some(save_parameter) = slot_props
            .0
            .get_mut(&PropertyKey::from("SaveParameter"))
            .and_then(props::struct_props_mut)
        else {
            return Ok(None);
        };
        apply_pal_dto(save_parameter, dto, true, game_data);
        save_parameter.insert("GotStatusPointList", status_point_structs(&STATUS_NAMES));
        save_parameter.insert(
            "GotExStatusPointList",
            status_point_structs(&EX_STATUS_NAMES),
        );
        let reread = read_save_parameter_dto(save_parameter, new_instance_id, true, game_data);
        let boosted = reread.is_boss.unwrap_or(false) || reread.is_lucky.unwrap_or(false);
        let awakened = reread.is_awakened.unwrap_or(false);
        save_parameter.insert(
            "Hp",
            props::fixed_point64_property(max_hp_for(&reread, boosted, awakened, game_data)),
        );
    }
    let loaded = session.loaded_players.get(&owner_id).expect("checked");
    let dps_save = loaded.dps.as_ref().expect("checked");
    let slots = props::struct_values(
        dps_save
            .root
            .properties
            .0
            .get(&PropertyKey::from("SaveParameterArray"))
            .unwrap(),
    )
    .unwrap();
    Ok(pal_dto_from_dps_slot(&slots[slot_index], game_data).map(|dto| (slot_index as i32, dto)))
}

/// Empties the given DPS slots in place: the outer `InstanceId` is nilled and the `SaveParameter` bag reset.
pub fn delete_player_dps_pals(
    session: &mut SaveSession,
    _game_data: &GameData,
    player_id: uuid::Uuid,
    pal_indexes: &[i32],
) -> Result<(), CoreError> {
    require_loaded_player(session, player_id)?;
    let loaded = session.loaded_players.get_mut(&player_id).expect("checked");
    let Some(slots) = dps_slots_mut(loaded) else {
        return Ok(());
    };
    let mut sorted_indexes: Vec<i32> = pal_indexes.to_vec();
    sorted_indexes.sort_unstable_by(|a, b| b.cmp(a));
    for index in sorted_indexes {
        if index < 0 {
            continue;
        }
        let Some(StructValue::Struct(slot_props)) = slots.get_mut(index as usize) else {
            continue;
        };
        if let Some(id_struct) = slot_props
            .0
            .get_mut(&PropertyKey::from("InstanceId"))
            .and_then(props::struct_props_mut)
        {
            id_struct.insert("InstanceId", props::guid_property(props::EMPTY_UUID));
        }
        if let Some(save_parameter) = slot_props
            .0
            .get_mut(&PropertyKey::from("SaveParameter"))
            .and_then(props::struct_props_mut)
        {
            reset_dps_save_parameter(save_parameter);
        }
    }
    Ok(())
}

/// Applies each DTO in `modified_pals` onto its `CharacterSaveParameterMap` entry.
/// Deliberately NOT ownership-scoped: an edit addresses a pal by id regardless of owner.
/// Never invalidates `session.caches`: entries are mutated in place, never inserted or
/// removed, so every cached position still resolves.
pub fn update_pals(
    session: &mut SaveSession,
    game_data: &GameData,
    modified_pals: &OrderedMap<uuid::Uuid, PalDto>,
    progress: &crate::progress::ProgressSink,
) -> Result<(), CoreError> {
    for (pal_id, dto) in modified_pals.iter() {
        let display_name = dto
            .nickname
            .clone()
            .unwrap_or_else(|| dto.character_id.clone());
        progress(&format!("Updating pal {display_name}"));
        let entries = world::character_map_mut(&mut session.level)?;
        let Some(entry) = entries
            .iter_mut()
            .find(|entry| world::entry_instance_id(entry) == Some(*pal_id))
        else {
            return Err(CoreError::PalNotFound(*pal_id));
        };
        if let Some(save_parameter) = world::entry_save_parameter_mut(entry) {
            apply_pal_dto(save_parameter, dto, false, game_data);
        }
    }
    ensure_pal_property_schemas(&mut session.level);
    progress("Saving changes to file");
    Ok(())
}

pub fn update_dps_pals(
    session: &mut SaveSession,
    game_data: &GameData,
    modified_dps_pals: &OrderedMap<i32, PalDto>,
    progress: &crate::progress::ProgressSink,
) -> Result<(), CoreError> {
    for (slot_index, dto) in modified_dps_pals.iter() {
        let display_name = dto
            .nickname
            .clone()
            .unwrap_or_else(|| dto.character_id.clone());
        progress(&format!("Updating DPS pal {display_name}"));
        let Some(owner_id) = dto.owner_uid else {
            continue;
        };
        if !session.loaded_players.contains_key(&owner_id) {
            continue;
        }
        let loaded = session.loaded_players.get_mut(&owner_id).expect("checked");
        let Some(slots) = dps_slots_mut(loaded) else {
            continue;
        };
        let Some(StructValue::Struct(slot_props)) = slots.get_mut(*slot_index as usize) else {
            continue;
        };
        if let Some(save_parameter) = slot_props
            .0
            .get_mut(&PropertyKey::from("SaveParameter"))
            .and_then(props::struct_props_mut)
        {
            apply_pal_dto(save_parameter, dto, true, game_data);
        }
    }
    progress("Saving changes to file");
    Ok(())
}
