use super::*;
use crate::domain::world;
use crate::dto::container::{DynamicItemDto, ItemContainerDto, ItemContainerSlotDto};
use crate::error::CoreError;
use crate::gamedata::GameData;
use crate::props;
use crate::session::{SaveSession, WorldCaches};
use crate::ue::{ByteArray, Properties, Property, PropertyKey, StructValue, ValueVec};

/// Reads a container's slots, resolving each slot's dynamic item. `game_data` is used only by the Egg branch.
pub fn read_item_container(
    level: &crate::ue::Save,
    session_caches: &mut WorldCaches,
    game_data: &GameData,
    container_id: uuid::Uuid,
    container_type: &str,
    key: Option<String>,
) -> Option<ItemContainerDto> {
    let container_index = session_caches
        .item_container_index
        .get_or_insert_with(|| world::build_item_container_index(level));
    let entry_index = *container_index.get(&container_id)?;
    let entries = world::item_container_map(level).ok()?;
    let entry = entries.get(entry_index)?;
    let value_props = props::struct_props(&entry.value)?;
    let slot_num = props::get(value_props, &["SlotNum"])
        .and_then(props::as_i32)
        .unwrap_or(0);

    let dynamic_index = session_caches
        .dynamic_item_index
        .get_or_insert_with(|| world::build_dynamic_item_index(level));

    let mut slots = Vec::new();
    if let Some(slot_values) = props::get(value_props, &["Slots"]).and_then(props::struct_values) {
        for slot_value in slot_values {
            let StructValue::Struct(slot_props) = slot_value else {
                continue;
            };
            let Some(Property::Struct(StructValue::Game(
                crate::ue::PalStruct::ItemContainerSlots(raw_slot),
            ))) = slot_props.0.get(&PropertyKey::from("RawData"))
            else {
                continue;
            };
            let slot_index = raw_slot.slot_index;
            let count = raw_slot.count;
            let static_id = Some(raw_slot.item.static_id.clone());
            let raw_local_id =
                props::guid_to_uuid(&raw_slot.item.dynamic_id.local_id_in_created_world);
            // A plain stackable item carries the nil GUID here; only a non-nil id backs a `DynamicItemSaveData` entry.
            let dynamic_local_id = (raw_local_id != props::EMPTY_UUID).then_some(raw_local_id);
            let dynamic_item = dynamic_local_id.and_then(|dynamic_local_id| {
                let dynamic_entry_index = *dynamic_index.get(&dynamic_local_id)?;
                read_dynamic_item(level, dynamic_entry_index, dynamic_local_id, game_data)
            });
            // A dangling dynamic-item reference drops the whole slot; a nil-id item slot is always kept.
            if dynamic_local_id.is_some() && dynamic_item.is_none() {
                continue;
            }
            slots.push(ItemContainerSlotDto {
                dynamic_item,
                slot_index,
                count,
                static_id,
                // Emitted raw: a plain item's nil UUID serializes as "00000000-...", never as `null`.
                local_id: Some(raw_local_id),
            });
        }
    }

    Some(ItemContainerDto {
        id: container_id,
        r#type: container_type.to_string(),
        slots,
        key,
        slot_num,
    })
}

/// Decodes one `DynamicItemSaveData` entry. `Unknown` is the wire default for a payload
/// matching none of the egg/armor/weapon layouts; its DTO carries only `type`/`static_id`.
fn read_dynamic_item(
    level: &crate::ue::Save,
    dynamic_entry_index: usize,
    local_id: uuid::Uuid,
    game_data: &GameData,
) -> Option<DynamicItemDto> {
    let values = world::dynamic_item_values(level).ok()?;
    let StructValue::Struct(item_props) = values.get(dynamic_entry_index)? else {
        return None;
    };
    let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::DynamicItem(dynamic_item)))) =
        item_props.0.get(&PropertyKey::from("RawData"))
    else {
        return None;
    };

    let mut dto = DynamicItemDto {
        local_id,
        modified: false,
        character_id: None,
        character_key: None,
        durability: None,
        passive_skill_list: None,
        remaining_bullets: None,
        r#type: None,
        static_id: Some(dynamic_item.static_id.clone()),
        gender: None,
        talent_hp: None,
        talent_shot: None,
        talent_defense: None,
        learned_skills: None,
        active_skills: None,
        passive_skills: None,
    };

    match &dynamic_item.item_type {
        crate::ue::games::palworld::PalDynamicItemType::Unknown { .. } => {
            dto.r#type = Some("unknown".to_string());
        }
        crate::ue::games::palworld::PalDynamicItemType::Armor { durability, .. } => {
            dto.r#type = Some("armor".to_string());
            dto.durability = Some(*durability as f64);
        }
        crate::ue::games::palworld::PalDynamicItemType::Weapon {
            durability,
            remaining_bullets,
            passive_skill_list,
            ..
        } => {
            dto.r#type = Some("weapon".to_string());
            dto.durability = Some(*durability as f64);
            dto.remaining_bullets = Some(*remaining_bullets as i64);
            dto.passive_skill_list = Some(passive_skill_list.clone());
        }
        crate::ue::games::palworld::PalDynamicItemType::Egg {
            character_id,
            object,
            ..
        } => {
            dto.r#type = Some("egg".to_string());
            dto.character_id = Some(character_id.clone());
            dto.character_key = Some(crate::dto::pal::format_character_key(
                character_id,
                crate::domain::pal::known_pal_keys(game_data),
            ));
            // An egg's `object` bag carries a "SaveParameter" struct — the same
            // shape a Level.sav pal has — only once its pal data is populated.
            if let Some(save_parameter) = object
                .0
                .get(&PropertyKey::from("SaveParameter"))
                .and_then(props::struct_props)
            {
                let egg_dto = crate::domain::pal::read_save_parameter_dto(
                    save_parameter,
                    props::EMPTY_UUID,
                    false,
                    game_data,
                );
                dto.gender = Some(egg_dto.gender);
                dto.talent_hp = Some(egg_dto.talent_hp);
                dto.talent_shot = Some(egg_dto.talent_shot);
                dto.talent_defense = Some(egg_dto.talent_defense);
                dto.learned_skills = Some(egg_dto.learned_skills);
                dto.active_skills = Some(egg_dto.active_skills);
                dto.passive_skills = Some(egg_dto.passive_skills);
            }
        }
    }
    Some(dto)
}

/// `CustomVersionData` the game writes on a freshly created item-container slot.
const ITEM_CONTAINER_SLOT_CUSTOM_VERSION_DATA: [u8; 24] = [
    1, 0, 0, 0, 126, 180, 234, 18, 154, 27, 90, 255, 113, 170, 113, 188, 223, 51, 214, 14, 1, 0, 0,
    0,
];

pub(super) fn container_slots_mut(
    level: &mut crate::ue::Save,
    entry_index: usize,
) -> Option<&mut Vec<StructValue>> {
    let entries = world::item_container_map_mut(level).ok()?;
    let value_props = props::struct_props_mut(&mut entries.get_mut(entry_index)?.value)?;
    props::get_mut(value_props, &["Slots"]).and_then(props::struct_values_mut)
}

pub(super) fn raw_container_slot(
    slot: &StructValue,
    slot_index: i32,
) -> Option<&crate::ue::games::palworld::PalItemContainerSlot> {
    let StructValue::Struct(slot_props) = slot else {
        return None;
    };
    match slot_props.0.get(&PropertyKey::from("RawData")) {
        Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::ItemContainerSlots(
            raw,
        )))) if raw.slot_index == slot_index => Some(raw),
        _ => None,
    }
}

/// `None` when no slot at `slot_index` exists, or its dynamic id is the nil GUID (a plain item).
pub(crate) fn raw_slot_local_id(
    level: &crate::ue::Save,
    entry_index: usize,
    slot_index: i32,
) -> Option<uuid::Uuid> {
    let entries = world::item_container_map(level).ok()?;
    let value_props = props::struct_props(&entries.get(entry_index)?.value)?;
    let slots = props::get(value_props, &["Slots"]).and_then(props::struct_values)?;
    slots.iter().find_map(|slot| {
        let raw = raw_container_slot(slot, slot_index)?;
        let id = props::guid_to_uuid(&raw.item.dynamic_id.local_id_in_created_world);
        (id != props::EMPTY_UUID).then_some(id)
    })
}

pub(crate) fn set_raw_slot_local_id(
    level: &mut crate::ue::Save,
    entry_index: usize,
    slot_index: i32,
    local_id: uuid::Uuid,
) {
    let Some(slots) = container_slots_mut(level, entry_index) else {
        return;
    };
    for slot in slots.iter_mut() {
        let StructValue::Struct(slot_props) = slot else {
            continue;
        };
        if let Some(Property::Struct(StructValue::Game(
            crate::ue::PalStruct::ItemContainerSlots(raw),
        ))) = slot_props.0.get_mut(&PropertyKey::from("RawData"))
        {
            if raw.slot_index == slot_index {
                raw.item.dynamic_id.local_id_in_created_world = props::uuid_to_guid(local_id);
                return;
            }
        }
    }
}

pub(crate) fn remove_raw_slot(level: &mut crate::ue::Save, entry_index: usize, slot_index: i32) {
    let Some(slots) = container_slots_mut(level, entry_index) else {
        return;
    };
    if let Some(position) = slots
        .iter()
        .position(|slot| raw_container_slot(slot, slot_index).is_some())
    {
        slots.remove(position);
    }
}

/// Upserts an occupied slot and clears its dynamic ID for plain items.
pub(crate) fn upsert_raw_slot(
    level: &mut crate::ue::Save,
    entry_index: usize,
    slot: &ItemContainerSlotDto,
) {
    let Some(slots) = container_slots_mut(level, entry_index) else {
        return;
    };
    let existing = slots.iter_mut().find_map(|value| {
        let StructValue::Struct(slot_props) = value else {
            return None;
        };
        match slot_props.0.get_mut(&PropertyKey::from("RawData")) {
            Some(Property::Struct(StructValue::Game(
                crate::ue::PalStruct::ItemContainerSlots(raw),
            ))) if raw.slot_index == slot.slot_index => Some(raw),
            _ => None,
        }
    });
    let static_id = slot.static_id.clone().unwrap_or_default();
    match existing {
        Some(raw) => {
            raw.count = slot.count;
            raw.item.static_id = static_id;
            if slot.dynamic_item.is_none() {
                raw.item.dynamic_id = crate::ue::games::palworld::PalDynamicId {
                    created_world_id: crate::ue::FGuid::nil(),
                    local_id_in_created_world: crate::ue::FGuid::nil(),
                };
            }
        }
        None => {
            let mut slot_props = Properties::default();
            slot_props.insert(
                "RawData",
                Property::Struct(StructValue::Game(crate::ue::PalStruct::ItemContainerSlots(
                    crate::ue::games::palworld::PalItemContainerSlot {
                        slot_index: slot.slot_index,
                        count: slot.count,
                        item: crate::ue::games::palworld::PalItemId {
                            static_id,
                            dynamic_id: crate::ue::games::palworld::PalDynamicId {
                                created_world_id: crate::ue::FGuid::nil(),
                                local_id_in_created_world: props::uuid_to_guid(props::EMPTY_UUID),
                            },
                        },
                        trailing_bytes: vec![0u8; 16],
                    },
                ))),
            );
            slot_props.insert(
                "CustomVersionData",
                Property::Array(ValueVec::Byte(ByteArray::Byte(
                    ITEM_CONTAINER_SLOT_CUSTOM_VERSION_DATA.to_vec(),
                ))),
            );
            slots.push(StructValue::Struct(slot_props));
        }
    }
}

/// `Slots` is sparse — one entry per occupied slot, addressed by the entry's
/// own `slot_index` rather than by array position.
pub(crate) fn set_item_container_slot_count(
    session: &mut SaveSession,
    container_id: uuid::Uuid,
    slot_count: i32,
) -> Result<(), CoreError> {
    if session.caches.item_container_index.is_none() {
        session.caches.item_container_index =
            Some(world::build_item_container_index(&session.level));
    }
    let Some(entry_index) = session
        .caches
        .item_container_index
        .as_ref()
        .expect("just built")
        .get(&container_id)
        .copied()
    else {
        return Ok(());
    };
    let entries = world::item_container_map_mut(&mut session.level)?;
    let Some(entry) = entries.get_mut(entry_index) else {
        return Ok(());
    };
    let Some(value_props) = props::struct_props_mut(&mut entry.value) else {
        return Ok(());
    };
    if let Some(slot_num_property) = props::get_mut(value_props, &["SlotNum"]) {
        *slot_num_property = props::int_property(slot_count);
    }
    if let Some(slots) = props::get_mut(value_props, &["Slots"]).and_then(props::struct_values_mut)
    {
        slots.retain(|slot| {
            raw_item_slot_index_and_static_id(slot)
                .map(|(slot_index, _)| slot_index < slot_count)
                .unwrap_or(true)
        });
    }
    Ok(())
}

pub(super) fn raw_item_slot_index_and_static_id(slot: &StructValue) -> Option<(i32, &str)> {
    let StructValue::Struct(slot_props) = slot else {
        return None;
    };
    match slot_props.0.get(&PropertyKey::from("RawData")) {
        Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::ItemContainerSlots(
            raw,
        )))) => Some((raw.slot_index, raw.item.static_id.as_str())),
        _ => None,
    }
}

fn raw_item_slot_is_occupied(static_id: &str) -> bool {
    !static_id.is_empty() && static_id != "None"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotCountOutcome {
    Resized { from: i32, to: i32 },
    RefusedWouldDestroy { occupied_beyond: usize },
}

pub fn set_container_slot_count(
    session: &mut SaveSession,
    container_id: uuid::Uuid,
    slot_count: i32,
) -> Result<SlotCountOutcome, CoreError> {
    let not_found = || {
        CoreError::Other(format!(
            "Container {container_id} not found in the save file."
        ))
    };
    let Some(entry_index) = resolve_container_entry(session, container_id) else {
        return Err(not_found());
    };
    let entries = world::item_container_map_mut(&mut session.level)?;
    let entry = entries.get_mut(entry_index).ok_or_else(not_found)?;
    let value_props = props::struct_props_mut(&mut entry.value).ok_or_else(not_found)?;

    let current_slot_num = props::get(value_props, &["SlotNum"])
        .and_then(props::as_i32)
        .unwrap_or(0);

    let occupied_beyond = props::get(value_props, &["Slots"])
        .and_then(props::struct_values)
        .map(|slots| {
            slots
                .iter()
                .filter_map(raw_item_slot_index_and_static_id)
                .filter(|(slot_index, static_id)| {
                    *slot_index >= slot_count && raw_item_slot_is_occupied(static_id)
                })
                .count()
        })
        .unwrap_or(0);

    if occupied_beyond > 0 {
        return Ok(SlotCountOutcome::RefusedWouldDestroy { occupied_beyond });
    }

    if let Some(slot_num_property) = props::get_mut(value_props, &["SlotNum"]) {
        *slot_num_property = props::int_property(slot_count);
    }
    if let Some(slots) = props::get_mut(value_props, &["Slots"]).and_then(props::struct_values_mut)
    {
        slots.retain(|slot| {
            raw_item_slot_index_and_static_id(slot)
                .map(|(slot_index, _)| slot_index < slot_count)
                .unwrap_or(true)
        });
    }

    Ok(SlotCountOutcome::Resized {
        from: current_slot_num,
        to: slot_count,
    })
}
