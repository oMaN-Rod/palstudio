//! Guild lookup, detail loading, updates, and deletion.

use std::collections::HashMap;

use crate::dto::guild::BaseStructureDto;
use crate::error::CoreError;
use crate::props;
use crate::session::SaveSession;
use crate::ue::{Properties, Property, PropertyKey, StructValue};

use super::{guild_tail, pal, world};

mod delete;
mod details;
mod membership;
mod move_base;
mod write;

pub use delete::delete_base;
pub use delete::delete_guild_and_players;
pub(crate) use delete::should_delete_map_object;
pub use details::get_guild_details;
pub use move_base::{move_base_to_guild, MoveBaseOutcome};
pub use membership::{count_guild_membership_changes, rebuild_guild_membership};
pub(crate) use write::base_storage_container_ids;
pub use write::{apply_guild_dto, guild_chest_id, update_guilds, update_lab_research};

#[cfg(test)]
mod tests;

pub fn base_camp_location(entry: &crate::ue::MapEntry) -> Option<(f64, f64, f64)> {
    let value_properties = props::struct_props(&entry.value)?;
    let raw_data = props::get(value_properties, &["RawData"])?;
    let crate::ue::Property::Struct(crate::ue::StructValue::Game(crate::ue::PalStruct::BaseCamp(
        base_camp,
    ))) = raw_data
    else {
        return None;
    };
    let t = &base_camp.transform.translation;
    Some((t.x.0, t.y.0, t.z.0))
}

/// From a `BaseCampSaveData` entry: `(group_id_belong_to, WorkerDirector container_id)`.
///
/// `uesave` registers `BaseCampSaveData.WorkerDirector.RawData` with a `PalWorkerDirector`
/// type hint, so the property arrives as a typed struct rather than a raw byte array.
pub fn base_guild_and_container(entry: &crate::ue::MapEntry) -> Option<(uuid::Uuid, uuid::Uuid)> {
    let value_properties = props::struct_props(&entry.value)?;
    let raw_data = props::get(value_properties, &["RawData"])?;
    let crate::ue::Property::Struct(crate::ue::StructValue::Game(crate::ue::PalStruct::BaseCamp(
        base_camp,
    ))) = raw_data
    else {
        return None;
    };
    let guild_id = props::guid_to_uuid(&base_camp.group_id_belong_to);

    let raw = props::get(value_properties, &["WorkerDirector", "RawData"])?;
    let crate::ue::Property::Struct(crate::ue::StructValue::Game(
        crate::ue::PalStruct::WorkerDirector(director),
    )) = raw
    else {
        return None;
    };
    let container_id = props::guid_to_uuid(&director.container_id);

    Some((guild_id, container_id))
}

/// The guild whose member list contains `player_id`, via a cached `player uid -> guild id`
/// map built on first call. A guild group whose tail doesn't decode contributes no entries
/// rather than aborting the scan: save data is untrusted.
pub fn find_player_guild_id(
    session: &mut crate::session::SaveSession,
    player_id: uuid::Uuid,
) -> Result<Option<uuid::Uuid>, crate::error::CoreError> {
    if session.caches.player_guild_map.is_none() {
        let mut player_guild_map = std::collections::HashMap::new();
        for entry in super::world::group_map(&session.level)? {
            if super::guild_tail::entry_group_type(entry).as_deref() != Some("EPalGroupType::Guild")
            {
                continue;
            }
            let Some(guild_id) = crate::props::as_uuid(&entry.key) else {
                continue;
            };
            let Some(group_data) = super::guild_tail::entry_group_data(entry) else {
                continue;
            };
            let Some(guild) = super::guild_tail::as_guild(group_data) else {
                continue;
            };
            for player_uid in super::guild_tail::guild_player_uids(guild) {
                player_guild_map.insert(player_uid, guild_id);
            }
        }
        session.caches.player_guild_map = Some(player_guild_map);
    }
    Ok(session
        .caches
        .player_guild_map
        .as_ref()
        .and_then(|map| map.get(&player_id).copied()))
}

pub fn guild_entry_index(
    session: &SaveSession,
    guild_id: uuid::Uuid,
) -> Result<Option<usize>, CoreError> {
    Ok(world::group_map(&session.level)?
        .iter()
        .position(|entry| props::as_uuid(&entry.key) == Some(guild_id)))
}

/// `GuildExtraSaveDataMap` is optional in the save format, so `None` means either "no such map" or "no such guild in it".
pub fn guild_extra_entry_index(
    session: &SaveSession,
    guild_id: uuid::Uuid,
) -> Result<Option<usize>, CoreError> {
    let entries = world::guild_extra_map(&session.level)?;
    Ok(entries.and_then(|entries| {
        entries
            .iter()
            .position(|entry| props::as_uuid(&entry.key) == Some(guild_id))
    }))
}

/// `GuildExtraSaveDataMap[i].Lab.RawData`, typed as `PalGuildLab`.
fn guild_extra_lab(
    session: &SaveSession,
    extra_index: usize,
) -> Option<&crate::ue::games::palworld::PalGuildLab> {
    let entries = world::guild_extra_map(&session.level).ok().flatten()?;
    let value_props = props::struct_props(&entries.get(extra_index)?.value)?;
    let lab_props = props::struct_props(value_props.0.get(&PropertyKey::from("Lab"))?)?;
    match lab_props.0.get(&PropertyKey::from("RawData"))? {
        Property::Struct(StructValue::Game(crate::ue::PalStruct::GuildLab(lab))) => Some(lab),
        _ => None,
    }
}

/// The guild chest's container id, from `GuildExtraSaveDataMap[i].GuildItemStorage.RawData.container_id`.
fn guild_chest_container_id(session: &SaveSession, extra_index: usize) -> Option<uuid::Uuid> {
    let entries = world::guild_extra_map(&session.level).ok().flatten()?;
    let value_props = props::struct_props(&entries.get(extra_index)?.value)?;
    let storage_props =
        props::struct_props(value_props.0.get(&PropertyKey::from("GuildItemStorage"))?)?;
    match storage_props.0.get(&PropertyKey::from("RawData"))? {
        Property::Struct(StructValue::Game(crate::ue::PalStruct::GuildItemStorage(storage))) => {
            Some(props::guid_to_uuid(&storage.container_id))
        }
        _ => None,
    }
}

/// The container a base pal sits in, via the pal's slot struct `ContainerId.ID`.
pub(crate) fn base_container_membership(save_parameter: &Properties) -> Option<uuid::Uuid> {
    let slot = pal::param(save_parameter, "SlotID")
        .or_else(|| pal::param(save_parameter, "SlotId"))
        .and_then(props::struct_props)?;
    slot.0
        .get(&PropertyKey::from("ContainerId"))
        .and_then(props::struct_props)
        .and_then(|container| container.0.get(&PropertyKey::from("ID")))
        .and_then(props::as_uuid)
}

/// Groups every `MapObjectSaveData` element by `Model.RawData.base_camp_id_belong_to`, so
/// a base's map objects resolve in O(1) instead of rescanning the array once per base.
fn map_object_properties_by_base_id(
    map_objects: &[StructValue],
) -> HashMap<uuid::Uuid, Vec<&Properties>> {
    let mut index: HashMap<uuid::Uuid, Vec<&Properties>> = HashMap::new();
    for map_object in map_objects {
        let StructValue::Struct(object_props) = map_object else {
            continue;
        };
        let Some(model) = map_object_model(object_props) else {
            continue;
        };
        let base_id = props::guid_to_uuid(&model.base_camp_id_belong_to);
        index.entry(base_id).or_default().push(object_props);
    }
    index
}

fn map_object_model(object_props: &Properties) -> Option<&crate::ue::games::palworld::PalMapModel> {
    let model_props = object_props
        .0
        .get(&PropertyKey::from("Model"))
        .and_then(props::struct_props)?;
    match model_props.0.get(&PropertyKey::from("RawData"))? {
        Property::Struct(StructValue::Game(crate::ue::PalStruct::MapModel(model))) => Some(model),
        _ => None,
    }
}

/// The placed structures of `base_id`. An element carrying no `MapObjectId` or no typed
/// `Model.RawData` is skipped: one malformed entry must not cost the rest of the base.
pub fn base_structures(session: &SaveSession, base_id: uuid::Uuid) -> Vec<BaseStructureDto> {
    let Ok(Some(map_objects)) = world::map_object_values(&session.level) else {
        return Vec::new();
    };
    let index = map_object_properties_by_base_id(map_objects);
    let Some(objects) = index.get(&base_id) else {
        return Vec::new();
    };
    objects
        .iter()
        .filter_map(|object_props| {
            let map_object_id = object_props
                .0
                .get(&PropertyKey::from("MapObjectId"))
                .and_then(props::as_str)?
                .to_string();
            let model = map_object_model(object_props)?;
            let transform = &model.initial_transform_cache;
            Some(BaseStructureDto {
                instance_id: props::guid_to_uuid(&model.instance_id).to_string(),
                map_object_id,
                x: transform.translation.x.0,
                y: transform.translation.y.0,
                z: transform.translation.z.0,
                yaw: yaw_from_quat(
                    transform.rotation.x.0,
                    transform.rotation.y.0,
                    transform.rotation.z.0,
                    transform.rotation.w.0,
                ),
                scale_x: transform.scale.x.0,
                scale_y: transform.scale.y.0,
                scale_z: transform.scale.z.0,
                hp_current: model.hp.current as i64,
                hp_max: model.hp.max as i64,
                build_player_uid: props::guid_to_uuid(&model.build_player_uid).to_string(),
            })
        })
        .collect()
}

/// Flattens a placed structure's rotation quaternion to its yaw about Z: placed structures
/// are yaw-only in practice, so the pitch/roll terms carry nothing the map can render.
fn yaw_from_quat(x: f64, y: f64, z: f64, w: f64) -> f64 {
    (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z))
}

/// `target_container_id` from an ItemContainer module's typed `RawData`.
fn module_target_container_id(raw_data: &Property) -> Option<uuid::Uuid> {
    let Property::Struct(StructValue::Game(crate::ue::PalStruct::MapConcreteModelModule(module))) =
        raw_data
    else {
        return None;
    };
    match &module.data {
        crate::ue::games::palworld::PalMapConcreteModelModuleData::ItemContainer {
            target_container_id,
            ..
        } => Some(props::guid_to_uuid(target_container_id)),
        _ => None,
    }
}
