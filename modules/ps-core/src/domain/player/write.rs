//! Player write side: DTO application, status points, flag maps, and schema priming.

use super::*;
use crate::domain::{containers, pal, world};
use crate::dto::player::PlayerDto;

pub fn update_player_technologies(
    session: &mut SaveSession,
    player_id: uuid::Uuid,
    technologies: Option<&[String]>,
    technology_points: Option<i64>,
    boss_technology_points: Option<i64>,
) -> Result<(), CoreError> {
    let loaded = session.loaded_players.get_mut(&player_id).ok_or_else(|| {
        CoreError::Other(format!("Player {player_id} not found in the save file."))
    })?;
    let save_data = save_data_props_mut(&mut loaded.sav)?;
    if let Some(technology_names) = technologies {
        save_data.insert(
            "UnlockedRecipeTechnologyNames",
            props::name_array_property(technology_names.to_vec()),
        );
    }
    if let Some(points) = technology_points {
        save_data.insert(
            "TechnologyPoint",
            props::int_property(points.clamp(i32::MIN as i64, i32::MAX as i64) as i32),
        );
    }
    let wrote_boss_points = boss_technology_points.is_some();
    if let Some(boss_points) = boss_technology_points {
        save_data.insert(
            "bossTechnologyPoint",
            props::int_property(boss_points.clamp(i32::MIN as i64, i32::MAX as i64) as i32),
        );
    }
    // Not routed through `apply_player_dto`, so it primes itself. Idempotent.
    if wrote_boss_points {
        ensure_player_sav_schemas(&mut loaded.sav);
    }
    Ok(())
}

/// `game_data` supplies the per-type `cumulative_max` the Effigies count write
/// clamps to; the rest of the `update_*` family shares this uniform signature anyway.
pub fn update_players(
    session: &mut SaveSession,
    game_data: &GameData,
    modified_players: &OrderedMap<uuid::Uuid, PlayerDto>,
    progress: &crate::progress::ProgressSink,
) -> Result<(), CoreError> {
    for (player_id, dto) in modified_players.iter() {
        progress(&format!("Updating player {}", dto.nickname));
        apply_player_dto(session, game_data, *player_id, dto)?;
    }
    Ok(())
}

/// The five item containers live one level deeper, under `InventoryInfo`/`inventoryInfo`
/// (the older spelling), unlike `PalStorageContainerId`/`OtomoCharacterContainerId`,
/// which sit directly on `SaveData`.
fn player_inventory_container_id(save_data: &Properties, id_key: &str) -> Option<uuid::Uuid> {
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
        .and_then(props::struct_props)?;
    container_id_from(inventory_info, id_key)
}

/// Applies every writable field from `dto` onto the player's character-map `SaveParameter`
/// bag and their own `.sav`'s `SaveData`/`RecordData`.
///
/// Container edits are routed by the ids resolved from the player's OWN `InventoryInfo`,
/// never by `dto.<container>.id`: a forged id would otherwise redirect the write onto an
/// arbitrary container anywhere in the save.
fn apply_player_dto(
    session: &mut SaveSession,
    game_data: &GameData,
    player_id: uuid::Uuid,
    dto: &PlayerDto,
) -> Result<(), CoreError> {
    if !session.loaded_players.contains_key(&player_id) {
        return Err(CoreError::Other(format!(
            "Player {player_id} not found in the save file."
        )));
    }
    // Player edits write `SanityValue`, but a player's raw SaveParameter may carry no
    // schema for that path, and uesave refuses to serialize an unschema'd property --
    // `level_sav_bytes()` would then fail on every player edit.
    pal::ensure_pal_property_schemas(&mut session.level);
    {
        let entries = world::character_map_mut(&mut session.level)?;
        let Some(entry) = entries
            .iter_mut()
            .find(|e| world::entry_is_player(e) && world::entry_player_uid(e) == Some(player_id))
        else {
            return Err(CoreError::Other(format!(
                "Player {player_id} not found in the save file."
            )));
        };
        let Some(save_parameter) = world::entry_save_parameter_mut(entry) else {
            return Err(CoreError::Parse("player save parameter missing".into()));
        };
        save_parameter.insert("Level", props::byte_property(dto.level.clamp(0, 255) as u8));
        save_parameter.insert("Exp", props::int64_property(dto.exp));
        save_parameter.insert("Hp", props::fixed_point64_property(dto.hp));
        // Some saves spell HP as "HP"; only "Hp" is written, so drop the stale
        // key rather than leave two disagreeing values in the entry.
        save_parameter.0.shift_remove(&PropertyKey::from("HP"));
        save_parameter.insert("FullStomach", props::float_property(dto.stomach as f32));
        save_parameter.insert("SanityValue", props::float_property(dto.sanity as f32));
        // The default placeholder nickname removes the property entirely rather than persisting it.
        let default_pattern = format!(
            "\u{1f977} ({})",
            player_id.to_string().split('-').next().unwrap_or("")
        );
        if dto.nickname == default_pattern {
            save_parameter
                .0
                .shift_remove(&PropertyKey::from("NickName"));
        } else {
            save_parameter.insert("NickName", props::str_property(&dto.nickname));
        }
        apply_status_points(
            save_parameter,
            "GotStatusPointList",
            &dto.status_point_list,
            &STATUS_NAME_MAP,
            true,
        );
        apply_status_points(
            save_parameter,
            "GotExStatusPointList",
            &dto.ext_status_point_list,
            &EX_STATUS_NAME_MAP,
            false,
        );
    }
    {
        // Snapshot the possess map as it stands BEFORE the flag-delta counters
        // run: the Effigies count write below reconciles against it to tell an
        // edited count from an unedited round-trip echo.
        let pre_relic_counts = {
            let loaded = session.loaded_players.get(&player_id).expect("checked");
            save_data_props(&loaded.sav)
                .ok()
                .and_then(|save_data| save_data.0.get(&PropertyKey::from("RecordData")))
                .and_then(props::struct_props)
                .and_then(relic_possess_counts)
                .unwrap_or_default()
        };
        let loaded = session.loaded_players.get_mut(&player_id).expect("checked");
        // Both quest arrays are written under the name this save actually uses. Writing the
        // bare name onto a 1.0 save would invent a property the game never reads and leave
        // the real data stale.
        let (completed_quest_array, ordered_quest_array) = {
            let save_data = save_data_props_mut(&mut loaded.sav)?;
            let completed_quest_array = quest_array_name(save_data, COMPLETED_QUEST_ARRAY);
            let ordered_quest_array = quest_array_name(save_data, ORDERED_QUEST_ARRAY);
            save_data.insert(
                "UnlockedRecipeTechnologyNames",
                props::name_array_property(dto.technologies.clone()),
            );
            save_data.insert(
                "TechnologyPoint",
                props::int_property(
                    dto.technology_points
                        .clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                ),
            );
            save_data.insert(
                "bossTechnologyPoint",
                props::int_property(
                    dto.boss_technology_points
                        .clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                ),
            );
            save_data.insert(
                completed_quest_array.as_str(),
                props::name_array_property(dto.completed_missions.clone()),
            );
            // One {QuestName, BlockIndex: 0, IntegerMap: {}, StringMap: {}} struct per current mission.
            let mut quest_structs = Vec::new();
            for quest_name in &dto.current_missions {
                let mut quest_props = Properties::default();
                quest_props.insert("QuestName", props::name_property(quest_name));
                quest_props.insert("BlockIndex", props::int_property(0));
                quest_props.insert("IntegerMap", Property::Map(vec![]));
                quest_props.insert("StringMap", Property::Map(vec![]));
                quest_structs.push(StructValue::Struct(quest_props));
            }
            save_data.insert(
                ordered_quest_array.as_str(),
                Property::Array(ValueVec::Struct(quest_structs)),
            );
            (completed_quest_array, ordered_quest_array)
        };
        // The three writes above can each land on a property the save carries no schema
        // for; each needs `&mut loaded.sav`, so the `save_data` borrow must already have ended.
        ensure_player_sav_schemas(&mut loaded.sav);
        ensure_player_quest_array_schemas(
            &mut loaded.sav,
            &completed_quest_array,
            &ordered_quest_array,
        );
        if let Some(points) = &dto.unlocked_fast_travel_points {
            // Fast travel has no relic counter of any kind; the delta is deliberately dropped.
            apply_unlock_flags(&mut loaded.sav, "FastTravelPointUnlockFlag", points);
        }
        // Gated on `collected_effigies`, not `collected_relics`: the flat map is written
        // from the former, and CapturePower's by-type entry must keep mirroring it. The
        // frontend round-trips the whole DTO, so both arrive together or neither does.
        if let Some(effigies) = &dto.collected_effigies {
            let delta = apply_unlock_flags(&mut loaded.sav, "RelicObtainForInstanceFlag", effigies);
            apply_relic_counters(
                &mut loaded.sav,
                effigies,
                delta,
                dto.collected_relics.as_ref(),
            );
        } else if dto.collected_relics.is_some() {
            // A malformed payload: the frontend always sends both together, so
            // `collected_relics` without `collected_effigies` drops every typed relic.
            tracing::warn!(
                %player_id,
                "collected_relics present without collected_effigies; dropping typed relic write"
            );
        }
        // Must follow the relic counters, which own every type's possess-map entry;
        // the Effigies editor's absolute counts then land last, so an explicit
        // edit wins over the flag-delta nudges above.
        if let Some(counts) = &dto.relic_possess_num_map {
            apply_relic_possess_counts(&mut loaded.sav, game_data, counts, &pre_relic_counts);
        }
        ensure_relic_possess_map_keys(&mut loaded.sav, &dto.status_point_list);
    }
    // Resolve every container id from the player's own save data first, then
    // apply. Common MUST be applied before essential: essential's
    // `AdditionalInventory_` resize targets the already-applied common container.
    let (common_id, essential_id, weapon_id, armor_id, food_id) = {
        let loaded = session.loaded_players.get(&player_id).expect("checked");
        let save_data = save_data_props(&loaded.sav)?;
        (
            player_inventory_container_id(save_data, "CommonContainerId"),
            player_inventory_container_id(save_data, "EssentialContainerId"),
            player_inventory_container_id(save_data, "WeaponLoadOutContainerId"),
            player_inventory_container_id(save_data, "PlayerEquipArmorContainerId"),
            player_inventory_container_id(save_data, "FoodEquipContainerId"),
        )
    };
    if let (Some(container_id), Some(container)) = (common_id, &dto.common_container) {
        containers::apply_item_container_dto(session, container_id, container, None)?;
    }
    if let (Some(container_id), Some(container)) = (essential_id, &dto.essential_container) {
        containers::apply_item_container_dto(session, container_id, container, common_id)?;
    }
    if let (Some(container_id), Some(container)) = (weapon_id, &dto.weapon_load_out_container) {
        containers::apply_item_container_dto(session, container_id, container, None)?;
    }
    if let (Some(container_id), Some(container)) = (armor_id, &dto.player_equipment_armor_container)
    {
        containers::apply_item_container_dto(session, container_id, container, None)?;
    }
    if let (Some(container_id), Some(container)) = (food_id, &dto.food_equip_container) {
        containers::apply_item_container_dto(session, container_id, container, None)?;
    }
    Ok(())
}

/// Writes `points` back onto a `StatusPoint` list.
///
/// A key with no row is APPENDED when its value is positive: the game creates a row
/// lazily, only once a rank is bought, so an absent row means rank 0 and setting such a
/// stat would otherwise silently do nothing. A key with no row and a value of 0 appends
/// nothing.
///
/// `drop_none_rows` first prunes `"None"`/unrecognized rows -- set for
/// `GotStatusPointList`, deliberately NOT for `GotExStatusPointList`. A `points` key
/// matching no `name_map` entry is skipped: the DTO is untrusted input.
///
/// The prune pass advances its index even on a removal, so among a run of consecutive
/// removable rows only every other one is dropped. That quirk is load-bearing for
/// byte-compatible saves -- `Vec::retain` would remove all of them and write a different
/// save.
pub(crate) fn apply_status_points(
    save_parameter: &mut Properties,
    list_name: &str,
    points: &OrderedMap<String, i64>,
    name_map: &[(&str, &str)],
    drop_none_rows: bool,
) {
    let Some(values) = save_parameter
        .0
        .get_mut(&PropertyKey::from(list_name))
        .and_then(props::struct_values_mut)
    else {
        return;
    };
    if drop_none_rows {
        // `index` advances on every step, INCLUDING after a removal -- the row that shifts
        // into the vacated slot is skipped. Intentional.
        let mut index = 0;
        while index < values.len() {
            let should_remove = match &values[index] {
                StructValue::Struct(status_props) => status_props
                    .0
                    .get(&PropertyKey::from("StatusName"))
                    .and_then(props::as_str)
                    .map(|name| name == "None")
                    .unwrap_or(true), // "StatusName" not in item
                _ => false,
            };
            if should_remove {
                values.remove(index);
            }
            index += 1;
        }
    }
    for (english_name, point_value) in points.iter() {
        let Some((japanese_name, _)) = name_map
            .iter()
            .find(|(_, english)| *english == english_name.as_str())
        else {
            continue;
        };
        let clamped = (*point_value).clamp(i32::MIN as i64, i32::MAX as i64) as i32;

        let existing = values.iter_mut().find(|value| match value {
            StructValue::Struct(status_props) => {
                status_props
                    .0
                    .get(&PropertyKey::from("StatusName"))
                    .and_then(props::as_str)
                    == Some(*japanese_name)
            }
            _ => false,
        });

        match existing {
            Some(StructValue::Struct(status_props)) => {
                status_props.insert("StatusPoint", props::int_property(clamped));
            }
            _ => {
                // No row. The game creates one lazily, only once a rank is bought, so an
                // absent row means rank 0 -- and a rank-0 stat must NOT create one. The UI
                // sends every relic key on save, so appending zeros would touch every file.
                if clamped > 0 {
                    let mut status_props = Properties::default();
                    status_props.insert("StatusName", props::name_property(japanese_name));
                    status_props.insert("StatusPoint", props::int_property(clamped));
                    values.push(StructValue::Struct(status_props));
                }
            }
        }
    }
}
/// Replaces the flag map's entries, every key set to `true`, and reports how the `true`
/// set changed (see `FlagDelta`).
///
/// This function does not touch any relic counter. `RelicPossessNum` is an effigy-only
/// concern handled by `apply_relic_counters`; folding it in here is what made fast-travel
/// unlocks increment a relic count.
///
/// A real save can legitimately carry a `RecordData` with no `flag_name` key. It is
/// created here, preceded by an `ensure_schema` at `SaveData.RecordData.<name>`, because
/// uesave's writer refuses to serialize a property with no registered schema.
fn apply_unlock_flags(
    player_sav: &mut crate::ue::Save,
    flag_name: &str,
    keys: &[String],
) -> FlagDelta {
    let record_data_key = PropertyKey::from("RecordData");
    let flag_key = PropertyKey::from(flag_name);

    let has_record_data = save_data_props(player_sav)
        .ok()
        .and_then(|save_data| save_data.0.get(&record_data_key))
        .and_then(props::struct_props)
        .is_some();
    if !has_record_data {
        return FlagDelta::default();
    }

    let flag_already_present = save_data_props(player_sav)
        .ok()
        .and_then(|save_data| save_data.0.get(&record_data_key))
        .and_then(props::struct_props)
        .map(|record_data| record_data.0.contains_key(&flag_key))
        .unwrap_or(false);

    if !flag_already_present {
        if let Some(prefix) = props::schema_prefix_ending_with(player_sav, "RecordData") {
            props::ensure_schema(
                player_sav,
                format!("{prefix}RecordData.{flag_name}"),
                crate::ue::PropertyTagPartial {
                    id: None,
                    data: crate::ue::PropertyTagDataPartial::Map {
                        key_type: Box::new(crate::ue::PropertyTagDataPartial::Other(
                            crate::ue::PropertyType::NameProperty,
                        )),
                        value_type: Box::new(crate::ue::PropertyTagDataPartial::Other(
                            crate::ue::PropertyType::BoolProperty,
                        )),
                    },
                },
            );
        }
    }

    let Ok(save_data) = save_data_props_mut(player_sav) else {
        return FlagDelta::default();
    };
    let Some(record_data) = save_data
        .0
        .get_mut(&record_data_key)
        .and_then(props::struct_props_mut)
    else {
        return FlagDelta::default();
    };

    // Anything else in `keys` is newly unlocked; any of these missing from `keys` is being un-set.
    let previously_true: std::collections::BTreeSet<String> = record_data
        .0
        .get(&flag_key)
        .and_then(props::map_entries)
        .map(|entries| {
            entries
                .iter()
                .filter(|entry| props::as_bool(&entry.value).unwrap_or(false))
                .filter_map(|entry| props::as_str(&entry.key).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    // `keys` is untrusted input and may repeat a key; dedupe here so a duplicate cannot be
    // counted as two additions. The map write below does NOT dedupe -- a repeated key lands
    // in `RelicObtainForInstanceFlag` as two `MapEntry`s. That differs from
    // `relic_flag_write`'s `Flags` map, whose duplicates would inflate `RelicBonusExpTableIndex`.
    let now_true: std::collections::BTreeSet<&str> = keys.iter().map(String::as_str).collect();

    let delta = FlagDelta {
        added: now_true
            .iter()
            .filter(|key| !previously_true.contains(**key))
            .count(),
        removed: previously_true
            .iter()
            .filter(|key| !now_true.contains(key.as_str()))
            .count(),
    };

    let entries: Vec<crate::ue::MapEntry> = keys
        .iter()
        .map(|key| crate::ue::MapEntry {
            key: props::name_property(key),
            value: props::bool_property(true),
        })
        .collect();
    record_data.insert(flag_name, Property::Map(entries));

    delta
}

pub const PLAYER_SAVE_DATA_PREFIX: &str = "SaveData";

/// A `.sav` from a character who never opened the tech tree carries no
/// `TechnologyPoint`, which used to be the anchor these paths were derived from --
/// so its absence both broke the write and disabled the primer meant to fix it.
pub fn ensure_player_sav_schemas(player_sav: &mut crate::ue::Save) {
    use crate::ue::{PropertyTagDataPartial as Data, PropertyTagPartial, PropertyType};

    let entries = [
        ("TechnologyPoint", Data::Other(PropertyType::IntProperty)),
        (
            "bossTechnologyPoint",
            Data::Other(PropertyType::IntProperty),
        ),
        (
            "UnlockedRecipeTechnologyNames",
            Data::Array(Box::new(Data::Other(PropertyType::NameProperty))),
        ),
    ];
    for (name, data) in entries {
        props::ensure_schema(
            player_sav,
            format!("{PLAYER_SAVE_DATA_PREFIX}.{name}"),
            PropertyTagPartial { id: None, data },
        );
    }
}

/// A player who has never started or completed a quest carries no schema for either array.
/// Element fields are looked up at a flat `<ArrayPath>.<FieldName>` path, so the ordered
/// array's four need entries of their own. The names are the ones `apply_player_dto`
/// resolved from the save, so the schema must follow the name that was actually written.
fn ensure_player_quest_array_schemas(
    player_sav: &mut crate::ue::Save,
    completed_quest_array: &str,
    ordered_quest_array: &str,
) {
    use crate::ue::{PropertyTagDataPartial, PropertyTagPartial, PropertyType, StructType};

    let tag = |data: PropertyTagDataPartial| PropertyTagPartial { id: None, data };
    let path = |name: &str| format!("{PLAYER_SAVE_DATA_PREFIX}.{name}");

    props::ensure_schema(
        player_sav,
        path(completed_quest_array),
        tag(PropertyTagDataPartial::Array(Box::new(
            PropertyTagDataPartial::Other(PropertyType::NameProperty),
        ))),
    );

    props::ensure_schema(
        player_sav,
        path(ordered_quest_array),
        tag(PropertyTagDataPartial::Array(Box::new(
            PropertyTagDataPartial::Struct {
                struct_type: StructType::Struct(Some("PalOrderedQuestSaveData".to_string())),
                id: crate::ue::FGuid::nil(),
            },
        ))),
    );
    props::ensure_schema(
        player_sav,
        path(&format!("{ordered_quest_array}.QuestName")),
        tag(PropertyTagDataPartial::Other(PropertyType::NameProperty)),
    );
    props::ensure_schema(
        player_sav,
        path(&format!("{ordered_quest_array}.BlockIndex")),
        tag(PropertyTagDataPartial::Other(PropertyType::IntProperty)),
    );
    props::ensure_schema(
        player_sav,
        path(&format!("{ordered_quest_array}.IntegerMap")),
        tag(PropertyTagDataPartial::Map {
            key_type: Box::new(PropertyTagDataPartial::Other(PropertyType::NameProperty)),
            value_type: Box::new(PropertyTagDataPartial::Other(PropertyType::IntProperty)),
        }),
    );
    props::ensure_schema(
        player_sav,
        path(&format!("{ordered_quest_array}.StringMap")),
        tag(PropertyTagDataPartial::Map {
            key_type: Box::new(PropertyTagDataPartial::Other(PropertyType::NameProperty)),
            value_type: Box::new(PropertyTagDataPartial::Other(PropertyType::StrProperty)),
        }),
    );
}
