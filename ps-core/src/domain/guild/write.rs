//! Guild write-back: lab research, chest, and DTO application.

use super::*;
use crate::dto::guild::{GuildDto, GuildLabResearchInfo};
use crate::gamedata::GameData;

/// Fully replaces the guild's lab `research_info`, leaving `current_research_id` and
/// `trailing_bytes` alone. Writes only into `GuildExtraSaveDataMap`'s `Lab.RawData`, never
/// the guild tail. `Err(GuildNotFound)` only when the guild id itself is not loaded; once
/// it resolves, every other failure is a silent no-op. `work_amount` narrows to `f32`
/// because the save persists it as IEEE-754 single precision.
pub fn update_lab_research(
    session: &mut SaveSession,
    guild_id: uuid::Uuid,
    research_updates: &[GuildLabResearchInfo],
) -> Result<(), CoreError> {
    if !session.loaded_guilds.contains(&guild_id) {
        return Err(CoreError::GuildNotFound(guild_id));
    }
    let Some(extra_index) = guild_extra_entry_index(session, guild_id)? else {
        return Err(CoreError::GuildNotFound(guild_id));
    };
    let Some(entries) = world::guild_extra_map_mut(&mut session.level)? else {
        return Err(CoreError::GuildNotFound(guild_id));
    };
    let Some(entry) = entries.get_mut(extra_index) else {
        return Err(CoreError::GuildNotFound(guild_id));
    };
    let Some(value_props) = props::struct_props_mut(&mut entry.value) else {
        return Ok(());
    };
    let Some(lab_props) = value_props
        .0
        .get_mut(&PropertyKey::from("Lab"))
        .and_then(props::struct_props_mut)
    else {
        return Ok(());
    };
    let Some(Property::Struct(StructValue::Game(crate::ue::PalStruct::GuildLab(lab)))) =
        lab_props.0.get_mut(&PropertyKey::from("RawData"))
    else {
        return Ok(());
    };
    lab.research_info = research_updates
        .iter()
        .map(|info| crate::ue::games::palworld::PalLabResearchInfo {
            research_id: info.research_id.clone(),
            work_amount: info.work_amount as f32,
        })
        .collect();
    Ok(())
}

/// The item-container ids that genuinely belong to `base_id`'s own storage.
/// `containers::apply_base_dto` uses this to reject a client-supplied `storage_containers`
/// key that doesn't belong to this base.
pub(crate) fn base_storage_container_ids(
    session: &SaveSession,
    base_id: uuid::Uuid,
) -> std::collections::HashSet<uuid::Uuid> {
    let mut ids = std::collections::HashSet::new();
    let Ok(Some(map_objects)) = world::map_object_values(&session.level) else {
        return ids;
    };
    let index = map_object_properties_by_base_id(map_objects);
    let Some(objects) = index.get(&base_id) else {
        return ids;
    };
    for object_props in objects {
        let Some(concrete_props) = object_props
            .0
            .get(&PropertyKey::from("ConcreteModel"))
            .and_then(props::struct_props)
        else {
            continue;
        };
        let Some(module_entries) = concrete_props
            .0
            .get(&PropertyKey::from("ModuleMap"))
            .and_then(props::map_entries)
        else {
            continue;
        };
        for module in module_entries {
            if props::as_str(&module.key)
                != Some("EPalMapObjectConcreteModelModuleType::ItemContainer")
            {
                continue;
            }
            let Some(module_props) = props::struct_props(&module.value) else {
                continue;
            };
            if let Some(target_id) = module_props
                .0
                .get(&PropertyKey::from("RawData"))
                .and_then(module_target_container_id)
            {
                ids.insert(target_id);
            }
        }
    }
    ids
}

/// The guild chest's container id as resolved from the save itself. Guild-chest
/// edits route through this, never through the client-supplied
/// `GuildDto::guild_chest.id`, so a forged id cannot redirect the write.
pub fn guild_chest_id(session: &SaveSession, guild_id: uuid::Uuid) -> Option<uuid::Uuid> {
    let extra_index = guild_extra_entry_index(session, guild_id).ok().flatten()?;
    guild_chest_container_id(session, extra_index)
}

/// `_game_data` is unused here; the whole `update_*` family shares one uniform signature.
pub fn update_guilds(
    session: &mut SaveSession,
    _game_data: &GameData,
    modified_guilds: &crate::dto::ordered_map::OrderedMap<uuid::Uuid, GuildDto>,
    progress: &crate::progress::ProgressSink,
) -> Result<(), CoreError> {
    for (guild_id, dto) in modified_guilds.iter() {
        progress(&format!("Updating guild {guild_id}"));
        apply_guild_dto(session, *guild_id, dto)?;
    }
    Ok(())
}

pub fn apply_guild_dto(
    session: &mut SaveSession,
    guild_id: uuid::Uuid,
    dto: &GuildDto,
) -> Result<(), CoreError> {
    let Some(entry_index) = guild_entry_index(session, guild_id)? else {
        return Err(CoreError::GuildNotFound(guild_id));
    };
    {
        let entries = world::group_map_mut(&mut session.level)?;
        let Some(group_data) = guild_tail::entry_group_data_mut(&mut entries[entry_index]) else {
            return Err(CoreError::Parse("guild group data untyped".into()));
        };
        let Some(guild) = guild_tail::as_guild_mut(group_data) else {
            return Err(CoreError::Parse("guild group data untyped".into()));
        };
        // An absent OR empty name means "leave it alone", per this API's contract.
        if let Some(name) = &dto.name {
            if !name.is_empty() {
                guild.guild_name = name.clone();
            }
        }
        // Likewise level 0 means "leave it alone". uesave re-serializes the structured
        // guild on save, so mutating the field in place is the whole write.
        if let Some(level) = dto.base_camp_level {
            if level != 0 {
                guild.base_camp_level = level;
            }
        }
    }
    if let Some(bases) = &dto.bases {
        for (base_id, base_dto) in bases.iter() {
            crate::domain::containers::apply_base_dto(session, *base_id, base_dto)?;
        }
    }
    if dto.guild_chest.is_some() {
        if let Some(chest_id) = guild_chest_id(session, guild_id) {
            if let Some(chest_dto) = &dto.guild_chest {
                crate::domain::containers::apply_item_container_dto(
                    session, chest_id, chest_dto, None,
                )?;
            }
        }
    }
    Ok(())
}
