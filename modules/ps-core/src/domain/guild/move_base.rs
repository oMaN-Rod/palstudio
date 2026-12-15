//! Re-parents one base onto another guild in place.
//!
//! PalworldSaveTools moves a base by exporting it and importing the copy into the target
//! guild; doing it in place keeps every id (structures, containers, worker pals, works)
//! stable and cannot lose or duplicate anything. Ownership is rewritten exactly where
//! blueprint placement writes it (`place::stage_identity`), plus the two guild-tail lists
//! that `place::register_with_guild` and `delete_base` maintain.

use std::collections::HashSet;

use uuid::Uuid;

use super::*;
use crate::domain::blueprint::{capture, place, validate};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveBaseOutcome {
    pub source_guild_id: Uuid,
    pub target_guild_id: Uuid,
    pub owner_player_uid: Uuid,
    pub structures_moved: usize,
    pub pals_moved: usize,
}

/// Moves `base_id` and everything in it to `target_guild_id`.
///
/// `owner_player_uid` becomes the builder of every structure and the owner of every
/// worker pal; `None` picks the target guild's admin. It must be a member of the target
/// guild. Refused, with nothing written, when the base or guild is unknown, the base
/// already belongs to the target, the owner is not a member, or the target guild is at
/// the world's `BaseCampMaxNumInGuild` limit.
pub fn move_base_to_guild(
    session: &mut SaveSession,
    base_id: Uuid,
    target_guild_id: Uuid,
    owner_player_uid: Option<Uuid>,
) -> Result<MoveBaseOutcome, CoreError> {
    let not_found = || CoreError::Other(format!("Base {base_id} not found in the save file."));

    // --- read-only preflight: nothing below may fail after the first write ---
    let (source_guild_id, worker_container_id, pal_box_id) = {
        let entries = world::base_camp_map(&session.level)?
            .map(|entries| entries.as_slice())
            .unwrap_or(&[]);
        let entry = entries
            .iter()
            .find(|entry| props::as_uuid(&entry.key) == Some(base_id))
            .ok_or_else(not_found)?;
        let (guild_id, container_id) = base_guild_and_container(entry).ok_or_else(not_found)?;
        (guild_id, container_id, base_pal_box_id(entry))
    };
    if source_guild_id == target_guild_id {
        return Err(CoreError::Other(
            "The base already belongs to that guild.".to_string(),
        ));
    }

    let target_index = guild_entry_index(session, target_guild_id)?
        .ok_or(CoreError::GuildNotFound(target_guild_id))?;
    let (admin_uid, members) = {
        let entries = world::group_map(&session.level)?;
        let guild = guild_tail::entry_group_data(&entries[target_index])
            .and_then(guild_tail::as_guild)
            .ok_or_else(|| CoreError::Other(format!("Group {target_guild_id} is not a guild.")))?;
        (
            guild_tail::guild_admin_uid(guild),
            guild_tail::guild_player_uids(guild),
        )
    };
    let owner = match owner_player_uid {
        Some(uid) if members.contains(&uid) => uid,
        Some(uid) => {
            return Err(CoreError::Other(format!(
                "Player {uid} is not a member of the target guild."
            )))
        }
        None if !admin_uid.is_nil() => admin_uid,
        None => *members
            .first()
            .ok_or_else(|| CoreError::Other("The target guild has no members.".to_string()))?,
    };

    if let Some(limit) = validate::world_option_int(session, "BaseCampMaxNumInGuild") {
        let count = world::base_camp_map(&session.level)?
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(base_guild_and_container)
                    .filter(|(guild_id, _)| *guild_id == target_guild_id)
                    .count()
            })
            .unwrap_or(0) as i64;
        if count >= limit {
            return Err(CoreError::Other(format!(
                "The target guild already has {count} base(s), at the BaseCampMaxNumInGuild \
                 limit of {limit}."
            )));
        }
    }

    let worker_ids: Vec<Uuid> = world::character_container_map(&session.level)?
        .iter()
        .find(|entry| capture::container_entry_id(entry) == Some(worker_container_id))
        .map(capture::character_container_slot_instance_ids)
        .unwrap_or_default();
    let worker_set: HashSet<Uuid> = worker_ids.iter().copied().collect();

    // --- writes ---
    if let Some(entries) = world::base_camp_map_mut(&mut session.level)? {
        if let Some(raw) = entries
            .iter_mut()
            .find(|entry| props::as_uuid(&entry.key) == Some(base_id))
            .and_then(|entry| props::struct_props_mut(&mut entry.value))
            .and_then(|value| value.0.get_mut(&PropertyKey::from("RawData")))
            .and_then(|raw| match raw {
                Property::Struct(StructValue::Game(crate::ue::PalStruct::BaseCamp(raw))) => {
                    Some(raw)
                }
                _ => None,
            })
        {
            raw.group_id_belong_to = props::uuid_to_guid(target_guild_id);
        }
    }

    let mut structures_moved = 0;
    let mut item_container_ids: HashSet<Uuid> = HashSet::new();
    if let Some(values) = world::map_object_values_mut(&mut session.level)? {
        for value in values.iter_mut() {
            let StructValue::Struct(object_props) = value else {
                continue;
            };
            let belongs = map_object_model(object_props)
                .is_some_and(|model| props::guid_to_uuid(&model.base_camp_id_belong_to) == base_id);
            if !belongs {
                continue;
            }
            item_container_ids.extend(capture::module_target_container_ids(object_props).0);
            if let Some(model) = capture::map_object_model_mut(object_props) {
                model.group_id_belong_to = props::uuid_to_guid(target_guild_id);
                if !props::guid_to_uuid(&model.build_player_uid).is_nil() {
                    model.build_player_uid = props::uuid_to_guid(owner);
                }
                structures_moved += 1;
            }
        }
    }

    for entry in world::item_container_map_mut(&mut session.level)?.iter_mut() {
        if capture::container_entry_id(entry).is_some_and(|id| item_container_ids.contains(&id)) {
            rebind_belong_info(entry, source_guild_id, target_guild_id);
        }
    }
    for entry in world::character_container_map_mut(&mut session.level)?.iter_mut() {
        if capture::container_entry_id(entry) == Some(worker_container_id) {
            place::set_container_slot_owners(entry, owner);
            rebind_belong_info(entry, source_guild_id, target_guild_id);
        }
    }

    let mut pals_moved = 0;
    for entry in world::character_map_mut(&mut session.level)?.iter_mut() {
        if !world::entry_instance_id(entry).is_some_and(|id| worker_set.contains(&id)) {
            continue;
        }
        if let Some(data) = world::entry_character_data_mut(entry) {
            data.group_id = props::uuid_to_guid(target_guild_id);
        }
        if let Some(save_parameter) = world::entry_save_parameter_mut(entry) {
            save_parameter.insert("OwnerPlayerUId", props::guid_property(owner));
        }
        pals_moved += 1;
    }

    let source_index = guild_entry_index(session, source_guild_id)?;
    let entries = world::group_map_mut(&mut session.level)?;
    if let Some(group_data) =
        source_index.and_then(|index| guild_tail::entry_group_data_mut(&mut entries[index]))
    {
        group_data.individual_character_handle_ids.retain(|handle| {
            !worker_set.contains(&props::guid_to_uuid(&handle.instance_id))
                && !worker_set.contains(&props::guid_to_uuid(&handle.guid))
        });
        if let Some(guild) = guild_tail::as_guild_mut(group_data) {
            guild
                .base_ids
                .retain(|id| props::guid_to_uuid(id) != base_id);
            if let Some(pal_box) = pal_box_id {
                guild
                    .map_object_instance_ids_base_camp_points
                    .retain(|id| props::guid_to_uuid(id) != pal_box);
            }
        }
    }
    if let Some(group_data) = guild_tail::entry_group_data_mut(&mut entries[target_index]) {
        for instance_id in &worker_ids {
            group_data.individual_character_handle_ids.push(
                crate::ue::games::palworld::PalInstanceId {
                    guid: props::uuid_to_guid(props::EMPTY_UUID),
                    instance_id: props::uuid_to_guid(*instance_id),
                },
            );
        }
        if let Some(guild) = guild_tail::as_guild_mut(group_data) {
            guild.base_ids.push(props::uuid_to_guid(base_id));
            if let Some(pal_box) = pal_box_id {
                guild
                    .map_object_instance_ids_base_camp_points
                    .push(props::uuid_to_guid(pal_box));
            }
        }
    }

    session.loaded_guilds.remove(&source_guild_id);
    session.loaded_guilds.remove(&target_guild_id);
    session.invalidate_performance_caches();

    Ok(MoveBaseOutcome {
        source_guild_id,
        target_guild_id,
        owner_player_uid: owner,
        structures_moved,
        pals_moved,
    })
}

fn base_pal_box_id(entry: &crate::ue::MapEntry) -> Option<Uuid> {
    let raw = props::struct_props(&entry.value)?
        .0
        .get(&PropertyKey::from("RawData"))?;
    match raw {
        Property::Struct(StructValue::Game(crate::ue::PalStruct::BaseCamp(base_camp))) => {
            Some(props::guid_to_uuid(&base_camp.owner_map_object_instance_id))
                .filter(|id| !id.is_nil())
        }
        _ => None,
    }
}

/// A container's `BelongInfo.GroupId` names the guild allowed to use it; only an id that
/// pointed at the source guild is rewritten, so a nil or foreign id is left alone.
fn rebind_belong_info(entry: &mut crate::ue::MapEntry, source: Uuid, target: Uuid) {
    let Some(value) = props::struct_props_mut(&mut entry.value) else {
        return;
    };
    let Some(group) = props::get_mut(value, &["BelongInfo", "GroupId"]) else {
        return;
    };
    if props::as_uuid(group) == Some(source) {
        *group = props::guid_property(target);
    }
}
