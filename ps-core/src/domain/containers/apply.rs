use super::*;
use crate::domain::world;
use crate::dto::container::ItemContainerDto;
use crate::dto::guild::BaseDto;
use crate::error::CoreError;
use crate::props;
use crate::session::SaveSession;
use crate::ue::{Property, PropertyKey, StructValue};

/// Resizes the paired common container (essential containers only), cleans up removed
/// dynamic items and `static_id == "None"` slots, then upserts every remaining slot.
/// `container_id` is the caller-resolved, session-trusted target; `dto.id` is never used
/// for routing.
pub fn apply_item_container_dto(
    session: &mut SaveSession,
    container_id: uuid::Uuid,
    dto: &ItemContainerDto,
    paired_common_container_id: Option<uuid::Uuid>,
) -> Result<(), CoreError> {
    if dto.r#type == "EssentialContainer" {
        if let Some(common_id) = paired_common_container_id {
            let additional_inventory_count = dto
                .slots
                .iter()
                .filter(|slot| {
                    slot.static_id
                        .as_deref()
                        .map(|id| id.starts_with("AdditionalInventory_"))
                        .unwrap_or(false)
                })
                .count() as i32;
            set_item_container_slot_count(
                session,
                common_id,
                42 + additional_inventory_count.min(4) * 3,
            )?;
        }
    }
    let Some(container_entry_index) = resolve_container_entry(session, container_id) else {
        return Ok(());
    };
    let removed_dynamic_items = apply_resolved_container_dto(session, container_entry_index, dto)?;
    remove_dynamic_items(session, &removed_dynamic_items)?;

    session.caches.dynamic_item_index = None;
    session.caches.item_container_index = None;
    Ok(())
}

pub fn apply_item_container_dtos(
    session: &mut SaveSession,
    batch: &[(uuid::Uuid, ItemContainerDto)],
) -> Result<(), CoreError> {
    let mut removed_dynamic_items = Vec::new();
    for (container_id, dto) in batch {
        let Some(container_entry_index) = resolve_container_entry(session, *container_id) else {
            continue;
        };
        removed_dynamic_items.extend(apply_resolved_container_dto(
            session,
            container_entry_index,
            dto,
        )?);
    }
    remove_dynamic_items(session, &removed_dynamic_items)?;
    session.caches.dynamic_item_index = None;
    session.caches.item_container_index = None;
    Ok(())
}

pub(crate) fn resolve_container_entry(
    session: &mut SaveSession,
    container_id: uuid::Uuid,
) -> Option<usize> {
    if session.caches.item_container_index.is_none() {
        session.caches.item_container_index =
            Some(world::build_item_container_index(&session.level));
    }
    session
        .caches
        .item_container_index
        .as_ref()
        .expect("just built")
        .get(&container_id)
        .copied()
}

fn apply_resolved_container_dto(
    session: &mut SaveSession,
    container_entry_index: usize,
    dto: &ItemContainerDto,
) -> Result<Vec<uuid::Uuid>, CoreError> {
    let mut removed_dynamic_items = Vec::new();

    for incoming_slot in &dto.slots {
        let existing_local_id = raw_slot_local_id(
            &session.level,
            container_entry_index,
            incoming_slot.slot_index,
        );
        if incoming_slot.dynamic_item.is_none() {
            if let Some(local_id) = existing_local_id {
                removed_dynamic_items.push(local_id);
                // The raw slot keeps pointing at the removed entry; a dangling reference is dropped on the next read.
            }
        }
        if incoming_slot.static_id.as_deref() == Some("None") {
            remove_raw_slot(
                &mut session.level,
                container_entry_index,
                incoming_slot.slot_index,
            );
        }
    }

    for incoming_slot in &dto.slots {
        if incoming_slot.static_id.is_none() || incoming_slot.static_id.as_deref() == Some("None") {
            continue;
        }
        upsert_raw_slot(&mut session.level, container_entry_index, incoming_slot);
        if let Some(dynamic_dto) = &incoming_slot.dynamic_item {
            let mut resolved = dynamic_dto.clone();
            if resolved.local_id == props::EMPTY_UUID {
                resolved.local_id = raw_slot_local_id(
                    &session.level,
                    container_entry_index,
                    incoming_slot.slot_index,
                )
                .unwrap_or_else(uuid::Uuid::new_v4);
            }
            let static_id = incoming_slot.static_id.clone().unwrap_or_default();
            upsert_dynamic_item(session, &resolved, &static_id)?;
            set_raw_slot_local_id(
                &mut session.level,
                container_entry_index,
                incoming_slot.slot_index,
                resolved.local_id,
            );
        }
    }
    Ok(removed_dynamic_items)
}

/// Applies a base's storage-container edits and its name/area-range.
///
/// The membership check is load-bearing: a `storage_containers` key this base does not own
/// is skipped, so a forged container id cannot redirect the edit onto another container.
pub fn apply_base_dto(
    session: &mut SaveSession,
    base_id: uuid::Uuid,
    dto: &BaseDto,
) -> Result<(), CoreError> {
    let real_container_ids = crate::domain::guild::base_storage_container_ids(session, base_id);
    for (container_id, container_dto) in dto.storage_containers.iter() {
        if !real_container_ids.contains(container_id) {
            continue;
        }
        apply_item_container_dto(session, *container_id, container_dto, None)?;
    }

    let Some(entries) = world::base_camp_map_mut(&mut session.level)? else {
        return Ok(());
    };
    let Some(entry) = entries
        .iter_mut()
        .find(|entry| props::as_uuid(&entry.key) == Some(base_id))
    else {
        return Ok(());
    };
    let Some(value_props) = props::struct_props_mut(&mut entry.value) else {
        return Ok(());
    };
    if let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::BaseCamp(base_camp)))) =
        value_props.0.get_mut(&PropertyKey::from("RawData"))
    {
        if let Some(name) = &dto.name {
            if !name.is_empty() {
                base_camp.name = name.clone();
            }
        }
        if let Some(area_range) = dto.area_range {
            base_camp.area_range = area_range as f32;
        }
    }
    Ok(())
}

/// For each container id, removes its slots' dynamic items, then the `ItemContainerSaveData` entry itself.
pub fn delete_item_containers(
    session: &mut SaveSession,
    container_ids: &[uuid::Uuid],
) -> Result<(), CoreError> {
    for &container_id in container_ids {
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
            continue;
        };

        let local_ids: Vec<uuid::Uuid> = {
            let entries = world::item_container_map(&session.level)?;
            let mut ids = Vec::new();
            if let Some(value_props) = entries
                .get(entry_index)
                .and_then(|entry| props::struct_props(&entry.value))
            {
                if let Some(slot_values) =
                    props::get(value_props, &["Slots"]).and_then(props::struct_values)
                {
                    for slot_value in slot_values {
                        let StructValue::Struct(slot_props) = slot_value else {
                            continue;
                        };
                        if let Some(Property::Struct(StructValue::Game(
                            crate::ue::PalStruct::ItemContainerSlots(raw),
                        ))) = slot_props.0.get(&PropertyKey::from("RawData"))
                        {
                            let local_id =
                                props::guid_to_uuid(&raw.item.dynamic_id.local_id_in_created_world);
                            if local_id != props::EMPTY_UUID {
                                ids.push(local_id);
                            }
                        }
                    }
                }
            }
            ids
        };
        for local_id in local_ids {
            remove_dynamic_item(session, local_id)?;
        }

        let entries = world::item_container_map_mut(&mut session.level)?;
        if entry_index < entries.len() {
            entries.remove(entry_index);
        }
        // The removal above shifts every later entry's position; the next iteration must rebuild the index.
        session.caches.item_container_index = None;
    }
    Ok(())
}

pub fn delete_character_containers(
    session: &mut SaveSession,
    container_ids: &[uuid::Uuid],
) -> Result<(), CoreError> {
    let targets: std::collections::HashSet<uuid::Uuid> = container_ids.iter().copied().collect();
    let entries = world::character_container_map_mut(&mut session.level)?;
    entries.retain(|entry| {
        props::struct_props(&entry.key)
            .and_then(|key| key.0.get(&PropertyKey::from("ID")))
            .and_then(props::as_uuid)
            .map(|id| !targets.contains(&id))
            .unwrap_or(true)
    });
    session.caches.character_container_index = None;
    Ok(())
}
