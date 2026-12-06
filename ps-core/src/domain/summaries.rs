//! Player/guild summary extraction.

use std::collections::{BTreeMap, HashMap};

use crate::dto::summary::{ticks_to_datetime, GuildSummary, IsoDateTime, PlayerSummary};
use crate::error::CoreError;
use crate::progress::ProgressSink;
use crate::props;
use crate::session::{parse_palworld_save, SaveSession};
use crate::ue::games::palworld::PalGuildGroup;
use uuid::Uuid;

use super::guild_tail;

const GROUP_TYPE_GUILD: &str = "EPalGroupType::Guild";

/// `entry.value.RawData(.PalCharacterData).object.SaveParameter` -- the property bag
/// every other accessor here reads from. A broken link anywhere yields `None`.
pub(crate) fn save_parameter(entry: &crate::ue::MapEntry) -> Option<&crate::ue::Properties> {
    let value_properties = props::struct_properties(&entry.value)?;
    let raw_data = props::get(value_properties, &["RawData"])?;
    let crate::ue::Property::Struct(crate::ue::StructValue::Game(crate::ue::PalStruct::CharacterData(character_data))) = raw_data
    else {
        return None;
    };
    props::get(&character_data.object, &["SaveParameter"]).and_then(props::struct_properties)
}

/// `IsPlayer`, defaulting to `false` when the property is absent.
pub(crate) fn is_player_entry(save_parameter: &crate::ue::Properties) -> bool {
    props::get(save_parameter, &["IsPlayer"])
        .and_then(props::as_bool)
        .unwrap_or(false)
}

fn player_uid_from_key(entry: &crate::ue::MapEntry) -> Option<Uuid> {
    props::get_in(&entry.key, &["PlayerUId"]).and_then(props::as_uuid)
}

/// A `GroupSaveDataMap` entry's decoded guild, when it is a Guild-type group. A nil
/// guild id is deliberately kept here; only `build_guild_summaries` filters it out.
fn guild_tail_entry(entry: &crate::ue::MapEntry) -> Option<(Uuid, &PalGuildGroup)> {
    let value_properties = props::struct_properties(&entry.value)?;
    let group_type = props::get(value_properties, &["GroupType"]).and_then(props::as_enum)?;
    if group_type != GROUP_TYPE_GUILD {
        return None;
    }
    let guild_id = props::as_uuid(&entry.key)?;
    let raw_data = props::get(value_properties, &["RawData"])?;
    let crate::ue::Property::Struct(crate::ue::StructValue::Game(crate::ue::PalStruct::GroupData(group_data))) = raw_data else {
        return None;
    };
    let guild = guild_tail::as_guild(group_data)?;
    Some((guild_id, guild))
}

pub(crate) fn build_player_guild_map(group_entries: &[crate::ue::MapEntry]) -> HashMap<Uuid, Uuid> {
    let mut player_guild_map = HashMap::new();
    for entry in group_entries {
        let Some((guild_id, guild)) = guild_tail_entry(entry) else {
            continue;
        };
        for player_uid in guild_tail::guild_player_uids(guild) {
            player_guild_map.insert(player_uid, guild_id);
        }
    }
    player_guild_map
}

/// Counts every non-player entry against its `OwnerPlayerUId`, nil included -- wild/unowned pals get their own bucket.
pub(crate) fn build_pal_owner_counts(character_entries: &[crate::ue::MapEntry]) -> HashMap<Uuid, i64> {
    let mut owner_counts = HashMap::new();
    for entry in character_entries {
        let Some(parameters) = save_parameter(entry) else {
            continue;
        };
        if is_player_entry(parameters) {
            continue;
        }
        if let Some(owner_uid) =
            props::get(parameters, &["OwnerPlayerUId"]).and_then(props::as_uuid)
        {
            *owner_counts.entry(owner_uid).or_insert(0) += 1;
        }
    }
    owner_counts
}

pub(crate) fn collect_player_entries(
    character_entries: &[crate::ue::MapEntry],
) -> Vec<(Uuid, &crate::ue::Properties)> {
    let mut players = Vec::new();
    for entry in character_entries {
        let Some(parameters) = save_parameter(entry) else {
            continue;
        };
        if !is_player_entry(parameters) {
            continue;
        }
        if let Some(uid) = player_uid_from_key(entry).filter(|uid| !uid.is_nil()) {
            players.push((uid, parameters));
        }
    }
    players
}

/// `NickName` if present and non-empty, otherwise `"Player (<uid8>)"`.
fn player_nickname(uid: Uuid, save_parameter: &crate::ue::Properties) -> String {
    props::get(save_parameter, &["NickName"])
        .and_then(props::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Player ({})", &uid.to_string()[..8]))
}

/// The caller supplies `last_online_time`: it comes from the player's own `.sav`, unread here.
pub(crate) fn build_player_summary(
    uid: Uuid,
    save_parameter: &crate::ue::Properties,
    player_guild_map: &HashMap<Uuid, Uuid>,
    pal_owner_counts: &HashMap<Uuid, i64>,
    last_online_time: Option<chrono::NaiveDateTime>,
) -> PlayerSummary {
    let nickname = player_nickname(uid, save_parameter);

    let level = props::get(save_parameter, &["Level"])
        .and_then(props::as_byte)
        .map(i64::from);

    PlayerSummary {
        uid,
        nickname,
        level,
        guild_id: player_guild_map.get(&uid).copied(),
        pal_count: pal_owner_counts.get(&uid).copied().unwrap_or(0),
        last_online_time: last_online_time.map(IsoDateTime),
        loaded: false,
    }
}

/// A player save's `Timestamp` (.NET ticks) as a datetime. Zero ticks means "never
/// online", not year 1 -- a save that has never been played writes `0` rather than omitting it.
fn last_online_time_from_root(properties: &crate::ue::Properties) -> Option<chrono::NaiveDateTime> {
    props::get(properties, &["Timestamp"])
        .and_then(props::as_datetime_ticks)
        .filter(|&ticks| ticks != 0)
        .and_then(ticks_to_datetime)
}

/// Any parse failure collapses to `(None, None)`: one corrupt player file
/// must not fail the whole save load.
fn parse_player_save_and_timestamp(
    sav_bytes: &[u8],
) -> (Option<crate::ue::Save>, Option<chrono::NaiveDateTime>) {
    let Ok(save) = parse_palworld_save(sav_bytes) else {
        return (None, None);
    };
    let last_online_time = last_online_time_from_root(&save.root.properties);
    (Some(save), last_online_time)
}

/// Worker-container ids for every base belonging to `guild_id`. A base whose
/// `WorkerDirector` is not a typed struct contributes no id rather than aborting the count.
fn guild_worker_container_ids(base_camp_entries: &[crate::ue::MapEntry], guild_id: Uuid) -> Vec<Uuid> {
    let mut container_ids = Vec::new();
    for base_entry in base_camp_entries {
        let Some(value_properties) = props::struct_properties(&base_entry.value) else {
            continue;
        };
        let Some(crate::ue::Property::Struct(crate::ue::StructValue::Game(crate::ue::PalStruct::BaseCamp(camp)))) =
            props::get(value_properties, &["RawData"])
        else {
            continue;
        };
        if props::fguid_to_uuid(&camp.group_id_belong_to) != guild_id {
            continue;
        }
        let Some(raw) = props::get(value_properties, &["WorkerDirector", "RawData"]) else {
            continue;
        };
        if let crate::ue::Property::Struct(crate::ue::StructValue::Game(
            crate::ue::PalStruct::WorkerDirector(director),
        )) = raw
        {
            container_ids.push(props::guid_to_uuid(&director.container_id));
        }
    }
    container_ids
}

fn base_count_for_guild(base_camp_entries: &[crate::ue::MapEntry], guild_id: Uuid) -> i64 {
    base_camp_entries
        .iter()
        .filter(|base_entry| {
            props::struct_properties(&base_entry.value)
                .and_then(|value_properties| props::get(value_properties, &["RawData"]))
                .and_then(|raw_data| match raw_data {
                    crate::ue::Property::Struct(crate::ue::StructValue::Game(crate::ue::PalStruct::BaseCamp(camp))) => {
                        Some(props::fguid_to_uuid(&camp.group_id_belong_to))
                    }
                    _ => None,
                })
                == Some(guild_id)
        })
        .count() as i64
}

fn count_guild_base_pals(
    base_camp_entries: Option<&[crate::ue::MapEntry]>,
    character_entries: &[crate::ue::MapEntry],
    guild_id: Uuid,
) -> i64 {
    let Some(base_camp_entries) = base_camp_entries.filter(|entries| !entries.is_empty()) else {
        return 0;
    };
    if character_entries.is_empty() {
        return 0;
    }
    let container_ids = guild_worker_container_ids(base_camp_entries, guild_id);

    character_entries
        .iter()
        .filter(|entry| {
            let Some(parameters) = save_parameter(entry) else {
                return false;
            };
            if is_player_entry(parameters) {
                return false;
            }
            props::get(parameters, &["SlotID"])
                .or_else(|| props::get(parameters, &["SlotId"]))
                .and_then(|slot| props::get_in(slot, &["ContainerId", "ID"]))
                .and_then(props::as_uuid)
                .is_some_and(|pal_container_id| container_ids.contains(&pal_container_id))
        })
        .count() as i64
}

/// No summary is built for the nil guild UUID.
///
/// The returned `Vec<Uuid>` records save-file encounter order, which the wire `guilds`
/// array must preserve -- the `Uuid`-sorted `BTreeMap` cannot answer that question.
pub(crate) fn build_guild_summaries(
    group_entries: &[crate::ue::MapEntry],
    base_camp_entries: Option<&[crate::ue::MapEntry]>,
    character_entries: &[crate::ue::MapEntry],
) -> (BTreeMap<Uuid, GuildSummary>, Vec<Uuid>) {
    let mut summaries = BTreeMap::new();
    let mut order = Vec::new();
    for entry in group_entries {
        let Some((guild_id, guild)) = guild_tail_entry(entry) else {
            continue;
        };
        if guild_id.is_nil() {
            continue;
        }
        let base_count = base_camp_entries
            .map(|entries| base_count_for_guild(entries, guild_id))
            .unwrap_or(0);
        order.push(guild_id);
        summaries.insert(
            guild_id,
            GuildSummary {
                id: guild_id,
                name: guild.guild_name.clone(),
                admin_player_uid: Some(guild_tail::guild_admin_uid(guild)),
                player_count: guild_tail::guild_player_count(guild) as i64,
                base_count,
                level: Some(i64::from(guild.base_camp_level)),
                pal_count: count_guild_base_pals(base_camp_entries, character_entries, guild_id),
                loaded: false,
            },
        );
    }
    (summaries, order)
}

/// Output is deterministic: the `HashMap`s built along the way are pure lookup tables,
/// never iterated for output. Save-file walk order is captured into
/// `player_summary_order`/`guild_summary_order` before the sorted `BTreeMap`s lose it.
pub fn extract_summaries(
    session: &mut SaveSession,
    progress: &ProgressSink,
) -> Result<(), CoreError> {
    progress("Extracting player summaries...");

    // Both passes hold immutable borrows of `session`, so its fields are assigned together at the end.
    let character_entries = session.character_map()?;
    let group_entries = session.group_map()?;

    let pal_owner_counts = build_pal_owner_counts(character_entries);
    let player_guild_map = build_player_guild_map(group_entries);

    let mut player_summaries = BTreeMap::new();
    let mut player_summary_order = Vec::new();
    let mut parsed_player_saves = Vec::new();
    let mut filtered_without_sav_count: usize = 0;
    for (uid, parameters) in collect_player_entries(character_entries) {
        // A character entry with no `.sav` file behind it is a ghost the game cannot load.
        let Some(file_ref) = session.player_file_refs.get(&uid) else {
            filtered_without_sav_count += 1;
            tracing::warn!(
                player_id = %uid,
                nickname = player_nickname(uid, parameters),
                "filtering out player - no .sav file reference"
            );
            continue;
        };

        let mut last_online_time = None;
        if let Ok(Some(sav_bytes)) = file_ref.sav_bytes() {
            let (parsed_save, timestamp) = parse_player_save_and_timestamp(&sav_bytes);
            last_online_time = timestamp;
            if let Some(parsed_save) = parsed_save {
                parsed_player_saves.push((uid, parsed_save));
            }
        }

        player_summary_order.push(uid);
        player_summaries.insert(
            uid,
            build_player_summary(
                uid,
                parameters,
                &player_guild_map,
                &pal_owner_counts,
                last_online_time,
            ),
        );
    }
    if filtered_without_sav_count > 0 {
        tracing::info!(
            filtered_count = filtered_without_sav_count,
            valid_count = player_summaries.len(),
            "filtered players without .sav files"
        );
    }

    progress("Extracting guild summaries...");
    let (guild_summaries, guild_summary_order) =
        build_guild_summaries(group_entries, session.base_camp_map(), character_entries);

    session.player_summaries = player_summaries;
    session.guild_summaries = guild_summaries;
    session.player_summary_order = player_summary_order;
    session.guild_summary_order = guild_summary_order;
    for (uid, parsed_save) in parsed_player_saves {
        // First parse wins: never evict a save the session already holds.
        session.player_sav_cache.entry(uid).or_insert(parsed_save);
    }

    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod extraction_tests;
