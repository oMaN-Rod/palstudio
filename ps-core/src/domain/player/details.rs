//! Player read side: lazy loading and the full-detail DTO dump.

use std::collections::BTreeMap;

use super::*;
use crate::domain::{containers, pal, relic, world};
use crate::dto::container::CharacterContainerDto;
use crate::dto::pal::PalDto;
use crate::dto::player::{PlayerDto, WorldMapPointDto};
use crate::dto::summary::IsoDateTime;
use crate::progress::ProgressSink;
use crate::session::{parse_palworld_save, LoadedPlayer, WorldCaches};

fn unlock_flag_keys(record_data: &Properties, flag_name: &str) -> Vec<String> {
    let Some(entries) = record_data
        .0
        .get(&PropertyKey::from(flag_name))
        .and_then(props::map_entries)
    else {
        return Vec::new();
    };
    entries
        .iter()
        .filter(|entry| props::as_bool(&entry.value).unwrap_or(false))
        .filter_map(|entry| props::as_str(&entry.key).map(str::to_string))
        .collect()
}

/// Collected relic instance-flag keys, by our bare relic-type key
/// (`relic::RELIC_TYPE_MAP`), read from `RelicObtainForInstanceFlagByType`. A save
/// without the property (pre-1.0) reads as an empty map, not an error.
fn collected_relics_by_type(record_data: &Properties) -> BTreeMap<String, Vec<String>> {
    let Some(entries) = record_data
        .0
        .get(&PropertyKey::from("RelicObtainForInstanceFlagByType"))
        .and_then(props::struct_values)
    else {
        return BTreeMap::new();
    };

    let mut out = BTreeMap::new();
    for entry in entries {
        let StructValue::Struct(entry_props) = entry else {
            continue;
        };
        let Some(key) = entry_props
            .0
            .get(&PropertyKey::from("Type"))
            .and_then(relic_type_name)
            .and_then(|type_name| {
                relic::RELIC_TYPE_MAP
                    .iter()
                    .find(|(enum_name, _)| *enum_name == type_name)
            })
            .map(|(_, key)| key.to_string())
        else {
            continue;
        };
        let flags: Vec<String> = entry_props
            .0
            .get(&PropertyKey::from("Flags"))
            .and_then(props::map_entries)
            .map(|flag_entries| {
                flag_entries
                    .iter()
                    .filter(|flag| props::as_bool(&flag.value).unwrap_or(false))
                    .filter_map(|flag| props::as_str(&flag.key).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        out.insert(key, flags);
    }
    out
}

/// Unspent relic counts per type (bare `relic::RELIC_TYPE_MAP` key), read from
/// `RecordData.RelicPossessNumMap`. `None` when the property is absent -- a
/// pre-1.0 save never gains one, and the Effigies editor treats that as
/// "unsupported" rather than all-zero. A type the map carries that
/// `RELIC_TYPE_MAP` does not know passes through under its raw enum name so
/// the UI can surface it instead of silently dropping it.
pub(crate) fn relic_possess_counts(record_data: &Properties) -> Option<BTreeMap<String, i64>> {
    let entries = record_data
        .0
        .get(&PropertyKey::from("RelicPossessNumMap"))
        .and_then(props::map_entries)?;

    let mut out = BTreeMap::new();
    for entry in entries {
        // One corrupt key hides only itself, not the whole map — a `None`
        // return here would read as "pre-1.0 save" in the UI.
        let Some(type_name) = relic_type_name(&entry.key) else {
            continue;
        };
        let key = relic::RELIC_TYPE_MAP
            .iter()
            .find(|(enum_name, _)| *enum_name == type_name)
            .map(|(_, key)| key.to_string())
            .unwrap_or_else(|| type_name.to_string());
        // A count that fails to read as an int is corrupt, not zero: keep the
        // entry visible to the UI rather than dropping it.
        out.insert(key, props::as_i64(&entry.value).unwrap_or(0));
    }
    Some(out)
}

/// One `english_name -> StatusPoint` entry per list element whose `StatusName` resolves.
/// A `"None"` or unrecognized row is skipped: save data is untrusted input.
fn status_points(
    save_parameter: &Properties,
    list_name: &str,
    name_map: &[(&str, &str)],
) -> OrderedMap<String, i64> {
    let mut points = OrderedMap::new();
    let Some(values) = save_parameter
        .0
        .get(&PropertyKey::from(list_name))
        .and_then(props::struct_values)
    else {
        return points;
    };
    for value in values {
        let StructValue::Struct(status_props) = value else {
            continue;
        };
        let Some(status_name) = status_props
            .0
            .get(&PropertyKey::from("StatusName"))
            .and_then(props::as_str)
        else {
            continue;
        };
        if status_name == "None" {
            continue;
        }
        let Some((_, english)) = name_map
            .iter()
            .find(|(japanese, _)| *japanese == status_name)
        else {
            continue;
        };
        let point = status_props
            .0
            .get(&PropertyKey::from("StatusPoint"))
            .and_then(props::as_i32)
            .unwrap_or(0) as i64;
        points.insert(english.to_string(), point);
    }
    points
}

/// Lazily loads a player's `.sav`/`.dps` on first access, then dumps their full DTO.
/// `None` when the player has no file reference or no matching character-map entry.
pub fn get_player_details(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    progress: &ProgressSink,
) -> Result<Option<PlayerDto>, CoreError> {
    if session.loaded_players.contains_key(&player_id) {
        return build_player_dto(session, game_data, player_id);
    }
    if !session.player_file_refs.contains_key(&player_id) {
        return Ok(None);
    }

    let display_name = session
        .player_summaries
        .get(&player_id)
        .map(|summary| summary.nickname.clone())
        .unwrap_or_else(|| player_id.to_string()[..8].to_string());
    progress(&format!("Loading player {display_name}..."));

    // Reuse the `.sav` summary extraction already parsed, if still cached, rather than parsing twice.
    let player_sav = match session.player_sav_cache.remove(&player_id) {
        Some(cached) => cached,
        None => {
            let Some(file_ref) = session.player_file_refs.get(&player_id) else {
                return Ok(None);
            };
            let Some(sav_bytes) = file_ref.sav_bytes()? else {
                return Ok(None);
            };
            parse_palworld_save(&sav_bytes)?
        }
    };
    let player_dps = {
        let Some(file_ref) = session.player_file_refs.get(&player_id) else {
            return Ok(None);
        };
        match file_ref.dps_bytes()? {
            Some(dps_bytes) => Some(parse_palworld_save(&dps_bytes)?),
            None => None,
        }
    };

    let has_entry = world::character_map(&session.level)?.iter().any(|entry| {
        world::entry_is_player(entry) && world::entry_player_uid(entry) == Some(player_id)
    });
    if !has_entry {
        return Ok(None);
    }

    progress("Loading pals...");
    session.loaded_players.insert(
        player_id,
        LoadedPlayer::new(player_id, player_sav, player_dps),
    );
    if let Some(summary) = session.player_summaries.get_mut(&player_id) {
        summary.loaded = true;
    }

    // Warms `caches.player_guild_map`, which `build_player_dto` reads but --
    // taking `&SaveSession` -- cannot populate itself.
    if let Some(guild_id) = crate::domain::guild::find_player_guild_id(session, player_id)? {
        session.loaded_guilds.insert(guild_id);
        if let Some(summary) = session.guild_summaries.get_mut(&guild_id) {
            summary.loaded = true;
        }
    }

    build_player_dto(session, game_data, player_id)
}

/// Rebuilds the `PlayerDto` for an already-loaded player, without re-running the lazy-load
/// machinery.
///
/// `guild_id` comes from `session.caches.player_guild_map`, which this function -- taking
/// `&SaveSession` -- cannot populate, so it relies on that cache already being warm.
pub fn build_player_dto(
    session: &SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
) -> Result<Option<PlayerDto>, CoreError> {
    let Some(loaded) = session.loaded_players.get(&player_id) else {
        return Ok(None);
    };

    let entries = world::character_map(&session.level)?;
    let Some(entry) = entries
        .iter()
        .find(|e| world::entry_is_player(e) && world::entry_player_uid(e) == Some(player_id))
    else {
        return Ok(None);
    };
    let instance_id = world::entry_instance_id(entry);
    let save_parameter = world::entry_save_parameter(entry)
        .ok_or_else(|| CoreError::Parse("player save parameter missing".into()))?;

    let nickname = pal::param(save_parameter, "NickName")
        .and_then(props::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            // A nameless player renders as this ninja-emoji placeholder. Deliberately NOT
            // the sheep placeholder `PlayerSummary::nickname` uses, and `apply_player_dto`
            // treats this exact string as "no nickname" on write-back.
            format!(
                "\u{1f977} ({})",
                player_id.to_string().split('-').next().unwrap_or("")
            )
        });
    let location =
        pal::param(save_parameter, "LastJumpedLocation").and_then(|property| match property {
            Property::Struct(StructValue::Vector(vector)) => Some(WorldMapPointDto {
                x: vector.x.0,
                y: vector.y.0,
                z: vector.z.0,
            }),
            _ => None,
        });

    let save_data = save_data_props(&loaded.sav)?;
    // Older saves spell this key `inventoryInfo`; newer ones `InventoryInfo`.
    let inventory_key = if save_data
        .0
        .contains_key(&PropertyKey::from("InventoryInfo"))
    {
        "InventoryInfo"
    } else {
        "inventoryInfo"
    };
    let inventory_info = save_data
        .0
        .get(&PropertyKey::from(inventory_key))
        .and_then(props::struct_props);

    let mut caches_scratch = WorldCaches::default();
    let mut read_inventory = |id_key: &str, type_name: &str| {
        inventory_info
            .and_then(|info| {
                info.0
                    .get(&PropertyKey::from(id_key))
                    .and_then(props::struct_props)
                    .and_then(|inner| inner.0.get(&PropertyKey::from("ID")))
                    .and_then(props::as_uuid)
            })
            .and_then(|container_id| {
                containers::read_item_container(
                    &session.level,
                    &mut caches_scratch,
                    game_data,
                    container_id,
                    type_name,
                    None,
                )
            })
    };
    let common_container = read_inventory("CommonContainerId", "CommonContainer");
    let essential_container = read_inventory("EssentialContainerId", "EssentialContainer");
    let weapon_load_out_container =
        read_inventory("WeaponLoadOutContainerId", "WeaponLoadOutContainer");
    let player_equipment_armor_container =
        read_inventory("PlayerEquipArmorContainerId", "PlayerEquipArmorContainer");
    let food_equip_container = read_inventory("FoodEquipContainerId", "FoodEquipContainer");

    let pal_box_id = container_id_from(save_data, "PalStorageContainerId");
    let otomo_container_id = container_id_from(save_data, "OtomoCharacterContainerId");

    // A player with no `RecordData` at all reads as empty lists and 0.
    let record_data = save_data
        .0
        .get(&PropertyKey::from("RecordData"))
        .and_then(props::struct_props);
    let unlocked_fast_travel_points = record_data
        .map(|record| unlock_flag_keys(record, "FastTravelPointUnlockFlag"))
        .unwrap_or_default();
    let collected_effigies = record_data
        .map(|record| unlock_flag_keys(record, "RelicObtainForInstanceFlag"))
        .unwrap_or_default();
    let collected_relics = record_data
        .map(collected_relics_by_type)
        .unwrap_or_default();
    // Read-only: `NormalBossDefeatFlag` is keyed by boss `spawner_id`;
    // `TowerBossDefeatFlag` uses a distinct `BOSS_BATTLE_NAME_*` key. Merged
    // since the UI only needs "is this boss defeated".
    let defeated_bosses = record_data
        .map(|record| {
            let mut keys = unlock_flag_keys(record, "NormalBossDefeatFlag");
            keys.extend(unlock_flag_keys(record, "TowerBossDefeatFlag"));
            keys
        })
        .unwrap_or_default();
    let effigy_possess_num = record_data
        .and_then(|record| record.0.get(&PropertyKey::from("RelicPossessNum")))
        .and_then(props::as_i32)
        .unwrap_or(0) as i64;
    let relic_possess_num_map = record_data.and_then(relic_possess_counts);

    let completed_missions = save_data
        .0
        .get(&PropertyKey::from(
            quest_array_name(save_data, COMPLETED_QUEST_ARRAY).as_str(),
        ))
        .and_then(props::name_values)
        .cloned()
        .unwrap_or_default();
    let current_missions = save_data
        .0
        .get(&PropertyKey::from(
            quest_array_name(save_data, ORDERED_QUEST_ARRAY).as_str(),
        ))
        .and_then(props::struct_values)
        .map(|quests| {
            quests
                .iter()
                .filter_map(|quest| match quest {
                    StructValue::Struct(quest_props) => quest_props
                        .0
                        .get(&PropertyKey::from("QuestName"))
                        .and_then(props::as_str)
                        .filter(|name| *name != "None")
                        .map(str::to_string),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

    let mut player_pals: OrderedMap<uuid::Uuid, PalDto> = OrderedMap::new();
    for pal_entry in entries {
        if world::entry_is_player(pal_entry) {
            continue;
        }
        // Ownership gate before the DTO build: `pal_dto_from_entry` decodes
        // every pal in the world, but only this player's pals survive, so the
        // single `OwnerPlayerUId` lookup (the same read `PalDto::owner_uid`
        // gets) skips that work for everyone else's pals.
        let owned_by_player = world::entry_save_parameter(pal_entry)
            .and_then(|parameters| props::get(parameters, &["OwnerPlayerUId"]))
            .and_then(props::as_uuid)
            == Some(player_id);
        if !owned_by_player {
            continue;
        }
        let Some(pal_dto) = pal::pal_dto_from_entry(pal_entry, game_data) else {
            continue;
        };
        player_pals.insert(pal_dto.instance_id, pal_dto);
    }

    // Populated only when a `_dps.sav` exists; `None` (JSON `null`) is a legitimate wire shape.
    let dps = loaded.dps.as_ref().map(|dps_sav| {
        let mut dps_pals: OrderedMap<i32, PalDto> = OrderedMap::new();
        if let Some(slots) = dps_sav
            .root
            .properties
            .0
            .get(&PropertyKey::from("SaveParameterArray"))
            .and_then(props::struct_values)
        {
            for (index, slot) in slots.iter().enumerate() {
                if let Some(dps_dto) = pal::pal_dto_from_dps_slot(slot, game_data) {
                    if dps_dto.character_id != "None" {
                        dps_pals.insert(index as i32, dps_dto);
                    }
                }
            }
        }
        dps_pals
    });

    let container_index = world::build_character_container_index(&session.level);
    let build_character_container = |container_id: Option<uuid::Uuid>, type_name: &str| {
        let id = container_id?;
        let entry_index = *container_index.get(&id)?;
        let view = containers::read_character_container(&session.level, entry_index)?;
        Some(CharacterContainerDto {
            id,
            player_uid: player_id,
            r#type: type_name.to_string(),
            size: view.size,
            slots: view.slots,
        })
    };
    let pal_box = build_character_container(pal_box_id, "PalBox");
    let party = build_character_container(otomo_container_id, "Party");

    // No zero-tick guard here (unlike `PlayerSummary::last_online_time`): 0
    // ticks legitimately serializes as the year-1 epoch. A missing or mistyped
    // `Timestamp` resolves to `None` rather than panicking.
    let last_online_time = props::get(&loaded.sav.root.properties, &["Timestamp"])
        .and_then(props::as_datetime_ticks)
        .and_then(summary::ticks_to_datetime)
        .map(IsoDateTime);

    let guild_id = session
        .caches
        .player_guild_map
        .as_ref()
        .and_then(|map| map.get(&player_id).copied());

    Ok(Some(PlayerDto {
        pals: player_pals,
        common_container,
        essential_container,
        weapon_load_out_container,
        player_equipment_armor_container,
        food_equip_container,
        pal_box,
        party,
        guild_id,
        uid: player_id,
        instance_id,
        nickname,
        level: pal::param(save_parameter, "Level")
            .and_then(props::as_byte_number)
            .unwrap_or(1) as i64,
        technologies: save_data
            .0
            .get(&PropertyKey::from("UnlockedRecipeTechnologyNames"))
            .and_then(props::name_values)
            .cloned()
            .unwrap_or_default(),
        technology_points: save_data
            .0
            .get(&PropertyKey::from("TechnologyPoint"))
            .and_then(props::as_i32)
            .unwrap_or(0) as i64,
        boss_technology_points: save_data
            .0
            .get(&PropertyKey::from("bossTechnologyPoint")) // lowercase b: the save's own spelling
            .and_then(props::as_i32)
            .unwrap_or(0) as i64,
        exp: pal::param(save_parameter, "Exp")
            .and_then(props::as_i64)
            .unwrap_or(0),
        hp: pal::param(save_parameter, "Hp")
            .or_else(|| pal::param(save_parameter, "HP"))
            .and_then(props::fixed_point64)
            .unwrap_or(0),
        stomach: pal::param(save_parameter, "FullStomach")
            .and_then(props::as_f32)
            .unwrap_or(150.0) as f64,
        sanity: pal::param(save_parameter, "SanityValue")
            .and_then(props::as_f32)
            .unwrap_or(100.0) as f64,
        status_point_list: status_points(save_parameter, "GotStatusPointList", &STATUS_NAME_MAP),
        ext_status_point_list: status_points(
            save_parameter,
            "GotExStatusPointList",
            &EX_STATUS_NAME_MAP,
        ),
        pal_box_id,
        otomo_container_id,
        completed_missions,
        current_missions,
        unlocked_fast_travel_points: Some(unlocked_fast_travel_points),
        collected_effigies: Some(collected_effigies),
        collected_relics: Some(collected_relics),
        defeated_bosses: Some(defeated_bosses),
        effigy_possess_num,
        relic_possess_num_map,
        location,
        last_online_time,
        dps,
    }))
}
