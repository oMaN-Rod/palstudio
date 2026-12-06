//! Guild detail loading and the full guild DTO build.

use super::*;
use crate::domain::containers;
use crate::dto::container::{CharacterContainerDto, ItemContainerDto};
use crate::dto::guild::{BaseDto, GuildDto, GuildLabResearchInfo};
use crate::dto::ordered_map::OrderedMap;
use crate::dto::pal::PalDto;
use crate::dto::player::WorldMapPointDto;
use crate::gamedata::GameData;

/// Loads a guild's full detail DTO. `None` when the guild id doesn't resolve, or when it
/// has no `GuildExtraSaveDataMap` entry -- a guild without one cannot be loaded at all.
pub fn get_guild_details(
    session: &mut SaveSession,
    game_data: &GameData,
    guild_id: uuid::Uuid,
) -> Result<Option<GuildDto>, CoreError> {
    let Some(entry_index) = guild_entry_index(session, guild_id)? else {
        return Ok(None);
    };
    let Some(extra_index) = guild_extra_entry_index(session, guild_id)? else {
        return Ok(None);
    };

    let Some(dto) = build_guild_dto(session, game_data, guild_id, entry_index, extra_index)? else {
        return Ok(None);
    };

    session.loaded_guilds.insert(guild_id);
    if let Some(summary) = session.guild_summaries.get_mut(&guild_id) {
        summary.loaded = true;
    }

    Ok(Some(dto))
}

fn build_guild_dto(
    session: &SaveSession,
    game_data: &GameData,
    guild_id: uuid::Uuid,
    entry_index: usize,
    extra_index: usize,
) -> Result<Option<GuildDto>, CoreError> {
    let (guild_name, base_camp_level, players, admin_player_uid) = {
        let entries = world::group_map(&session.level)?;
        let Some(group_data) = guild_tail::entry_group_data(&entries[entry_index]) else {
            return Ok(None);
        };
        let Some(guild) = guild_tail::as_guild(group_data) else {
            return Ok(None);
        };
        let players: Vec<uuid::Uuid> = guild_tail::guild_player_uids(guild);
        // The admin is the first member row in the guild tail; an empty member list is a normal "no admin".
        let admin = players.first().copied();
        (
            guild.guild_name.clone(),
            guild.base_camp_level,
            players,
            admin,
        )
    };

    let lab_research: Vec<GuildLabResearchInfo> = guild_extra_lab(session, extra_index)
        .map(|lab| {
            lab.research_info
                .iter()
                .map(|info| GuildLabResearchInfo {
                    research_id: info.research_id.clone(),
                    work_amount: info.work_amount as f64,
                })
                .collect()
        })
        .unwrap_or_default();

    let mut caches_scratch = crate::session::WorldCaches::default();
    let container_id = guild_chest_container_id(session, extra_index);
    let guild_chest = container_id.and_then(|chest_id| {
        containers::read_item_container(
            &session.level,
            &mut caches_scratch,
            game_data,
            chest_id,
            "GuildChest",
            Some("GuildChest".to_string()),
        )
    });

    let map_object_index = world::map_object_values(&session.level)?
        .map(|values| map_object_properties_by_base_id(values))
        .unwrap_or_default();
    let empty_map_objects: Vec<&Properties> = Vec::new();
    let character_container_index = world::build_character_container_index(&session.level);
    let base_camp_entries: &[crate::ue::MapEntry] = world::base_camp_map(&session.level)?
        .map(|entries| entries.as_slice())
        .unwrap_or(&[]);

    let base_entries_info: Vec<(uuid::Uuid, uuid::Uuid)> = base_camp_entries
        .iter()
        .filter_map(|base_entry| {
            let base_id = props::as_uuid(&base_entry.key)?;
            let (owner_guild, worker_container_id) = base_guild_and_container(base_entry)?;
            (owner_guild == guild_id).then_some((base_id, worker_container_id))
        })
        .collect();

    let mut bases: OrderedMap<uuid::Uuid, BaseDto> = OrderedMap::new();
    for (base_id, worker_container_id) in base_entries_info {
        let Some(container_entry_index) = character_container_index.get(&worker_container_id)
        else {
            continue;
        };
        let Some(container_view) =
            containers::read_character_container(&session.level, *container_entry_index)
        else {
            continue;
        };

        let mut base_pals: OrderedMap<uuid::Uuid, PalDto> = OrderedMap::new();
        for pal_entry in world::character_map(&session.level)? {
            if world::entry_is_player(pal_entry) {
                continue;
            }
            let Some(save_parameter) = world::entry_save_parameter(pal_entry) else {
                continue;
            };
            if base_container_membership(save_parameter) != Some(worker_container_id) {
                continue;
            }
            let Some(pal_dto) = pal::pal_dto_from_entry(pal_entry, game_data) else {
                continue;
            };
            base_pals.insert(pal_dto.instance_id, pal_dto);
        }

        let base_entry = base_camp_entries
            .iter()
            .find(|entry| props::as_uuid(&entry.key) == Some(base_id));
        let (base_name, area_range, location) = base_entry
            .and_then(|entry| props::struct_props(&entry.value))
            .and_then(|value_props| value_props.0.get(&PropertyKey::from("RawData")))
            .map(|raw_data| match raw_data {
                Property::Struct(StructValue::Game(crate::ue::PalStruct::BaseCamp(base_camp))) => (
                    Some(base_camp.name.clone()),
                    Some(base_camp.area_range as f64),
                    Some(WorldMapPointDto {
                        x: base_camp.transform.translation.x.0,
                        y: base_camp.transform.translation.y.0,
                        z: base_camp.transform.translation.z.0,
                    }),
                ),
                _ => (None, None, None),
            })
            .unwrap_or((None, None, None));

        // A base's storage containers are its map objects that carry an ItemContainer module.
        let mut storage_containers: OrderedMap<uuid::Uuid, ItemContainerDto> = OrderedMap::new();
        let base_map_objects = map_object_index.get(&base_id).unwrap_or(&empty_map_objects);
        for object_props in base_map_objects.iter().copied() {
            let map_object_id = object_props
                .0
                .get(&PropertyKey::from("MapObjectId"))
                .and_then(props::as_str)
                .map(str::to_string);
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
                let Some(target_container_id) = module_props
                    .0
                    .get(&PropertyKey::from("RawData"))
                    .and_then(module_target_container_id)
                else {
                    continue;
                };
                if let Some(container_dto) = containers::read_item_container(
                    &session.level,
                    &mut caches_scratch,
                    game_data,
                    target_container_id,
                    "BaseContainer",
                    map_object_id.clone(),
                ) {
                    storage_containers.insert(target_container_id, container_dto);
                }
            }
        }

        bases.insert(
            base_id,
            BaseDto {
                pals: base_pals,
                container_id: Some(worker_container_id),
                slot_count: Some(container_view.size),
                storage_containers,
                pal_container: Some(CharacterContainerDto {
                    id: worker_container_id,
                    player_uid: props::EMPTY_UUID,
                    r#type: "Base".to_string(),
                    size: container_view.size,
                    slots: container_view.slots,
                }),
                id: base_id,
                name: base_name,
                location,
                area_range,
            },
        );
    }

    Ok(Some(GuildDto {
        bases: Some(bases),
        guild_chest,
        lab_research: Some(lab_research.clone()),
        name: Some(guild_name),
        base_camp_level: Some(base_camp_level),
        id: Some(guild_id),
        admin_player_uid,
        players,
        container_id,
        lab_research_data: lab_research,
    }))
}
