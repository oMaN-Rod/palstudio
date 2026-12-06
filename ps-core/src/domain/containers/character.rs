use super::*;
use crate::domain::world;
use crate::dto::container::CharacterContainerSlotDto;
use crate::error::CoreError;
use crate::props;
use crate::ue::{Properties, Property, PropertyKey, StructValue};

pub struct CharacterContainerView {
    pub container_id: uuid::Uuid,
    pub size: i32,
    pub slots: Vec<CharacterContainerSlotDto>,
}

fn container_value_props(level: &crate::ue::Save, entry_index: usize) -> Option<&Properties> {
    let entries = world::character_container_map(level).ok()?;
    props::struct_props(&entries.get(entry_index)?.value)
}

/// A slot's occupant is `RawData.instance_id`; the nil GUID means empty.
pub fn read_character_container(
    level: &crate::ue::Save,
    entry_index: usize,
) -> Option<CharacterContainerView> {
    let entries = world::character_container_map(level).ok()?;
    let entry = entries.get(entry_index)?;
    let key_props = props::struct_props(&entry.key)?;
    let container_id = props::get(key_props, &["ID"]).and_then(props::as_uuid)?;

    let value_props = container_value_props(level, entry_index)?;
    let size = props::get(value_props, &["SlotNum"])
        .and_then(props::as_i32)
        .unwrap_or(0);

    let mut slots = Vec::new();
    if let Some(slot_values) = props::get(value_props, &["Slots"]).and_then(props::struct_values) {
        for slot_value in slot_values {
            let StructValue::Struct(slot_props) = slot_value else {
                continue;
            };
            let slot_index = slot_props
                .0
                .get(&PropertyKey::from("SlotIndex"))
                .and_then(props::as_i32)
                .unwrap_or(0);
            let pal_id = match slot_props.0.get(&PropertyKey::from("RawData")) {
                Some(Property::Struct(StructValue::Game(
                    crate::ue::PalStruct::CharacterContainer(raw),
                ))) => {
                    let id = props::guid_to_uuid(&raw.instance_id);
                    (id != props::EMPTY_UUID).then_some(id)
                }
                _ => None,
            };
            slots.push(CharacterContainerSlotDto { slot_index, pal_id });
        }
    }
    Some(CharacterContainerView {
        container_id,
        size,
        slots,
    })
}

/// The assigned slot index, or `None` when full. Without a `requested_slot`, the first free index below `SlotNum`.
pub fn character_container_add_pal(
    level: &mut crate::ue::Save,
    entry_index: usize,
    pal_id: uuid::Uuid,
    requested_slot: Option<i32>,
) -> Result<Option<i32>, CoreError> {
    let view = read_character_container(level, entry_index)
        .ok_or_else(|| CoreError::Parse("character container unreadable".into()))?;
    if view.slots.len() as i32 >= view.size {
        return Ok(None);
    }
    let used: std::collections::HashSet<i32> =
        view.slots.iter().map(|slot| slot.slot_index).collect();
    let assigned = requested_slot.unwrap_or_else(|| {
        (0..view.size)
            .find(|candidate| !used.contains(candidate))
            .unwrap_or(0)
    });

    let entries = world::character_container_map_mut(level)?;
    let entry = entries
        .get_mut(entry_index)
        .ok_or_else(|| CoreError::Parse("container entry index out of range".into()))?;
    let value_props = props::struct_props_mut(&mut entry.value)
        .ok_or_else(|| CoreError::Parse("container value not a struct".into()))?;
    let slot_values = props::get_mut(value_props, &["Slots"])
        .and_then(props::struct_values_mut)
        .ok_or_else(|| CoreError::Parse("container Slots missing".into()))?;

    let mut slot_props = Properties::default();
    slot_props.insert("SlotIndex", props::int_property(assigned));
    slot_props.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterContainer(
            crate::ue::games::palworld::PalCharacterContainer {
                player_uid: props::uuid_to_guid(props::EMPTY_UUID),
                instance_id: props::uuid_to_guid(pal_id),
                permission_tribe_id: 0,
                trailing_bytes: None,
            },
        ))),
    );
    slot_values.push(StructValue::Struct(slot_props));
    Ok(Some(assigned))
}

pub fn character_container_remove_pal(
    level: &mut crate::ue::Save,
    entry_index: usize,
    pal_id: uuid::Uuid,
) -> Result<(), CoreError> {
    let entries = world::character_container_map_mut(level)?;
    let Some(entry) = entries.get_mut(entry_index) else {
        return Ok(());
    };
    let Some(value_props) = props::struct_props_mut(&mut entry.value) else {
        return Ok(());
    };
    let Some(slot_values) =
        props::get_mut(value_props, &["Slots"]).and_then(props::struct_values_mut)
    else {
        return Ok(());
    };

    if let Some(position) = slot_values.iter().position(|slot_value| {
        let StructValue::Struct(slot_props) = slot_value else {
            return false;
        };
        matches!(
            slot_props.0.get(&PropertyKey::from("RawData")),
            Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterContainer(raw))))
                if props::guid_to_uuid(&raw.instance_id) == pal_id
        )
    }) {
        slot_values.remove(position);
    }
    Ok(())
}
