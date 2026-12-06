//! Player lazy load, full detail dump, write-back, and deletion.

use crate::dto::ordered_map::OrderedMap;
use crate::dto::summary;
use crate::error::CoreError;
use crate::gamedata::GameData;
use crate::props;
use crate::session::SaveSession;
use crate::ue::{Properties, Property, PropertyKey, StructValue, ValueVec};
use chrono::Timelike;

mod delete;
mod details;
mod relics;
mod write;

pub use delete::delete_player;
pub(crate) use delete::delete_player_and_pals_for_guild;
pub(crate) use details::relic_possess_counts;
pub use details::{build_player_dto, get_player_details};
pub(crate) use relics::{
    apply_relic_counters, apply_relic_possess_counts, ensure_relic_possess_map_keys,
};
// Only the unit tests below reach this through this module.
#[cfg(test)]
use write::apply_status_points;
pub use write::PLAYER_SAVE_DATA_PREFIX;
pub use write::{ensure_player_sav_schemas, update_player_technologies, update_players};
/// The save stores stat names as Japanese strings; this maps them to the
/// English keys the DTO exposes. The last 12 arrived with Palworld 1.0 and are
/// granted by relics; an older save simply has no row for them.
pub const STATUS_NAME_MAP: [(&str, &str); 18] = [
    ("最大HP", "max_hp"),
    ("最大SP", "max_sp"),
    ("攻撃力", "attack"),
    ("所持重量", "weight"),
    ("捕獲率", "capture_rate"),
    ("作業速度", "work_speed"),
    ("空腹率低減", "hunger_reduction"),
    ("泳ぎ速度", "swim_speed"),
    ("食料腐敗低減", "food_decay_reduction"),
    ("ジャンプ力", "jump_power"),
    ("滑空速度", "glider_speed"),
    ("崖登り速度", "climb_speed"),
    ("状態異常耐性", "status_ailment_resist"),
    ("経験値ボーナス", "exp_bonus"),
    ("虹パッシブ率", "rainbow_passive_rate"),
    ("移動速度アップ", "move_speed"),
    ("パルスフィアホーミング", "sphere_homing"),
    ("スタミナ消費軽減", "stamina_reduction"),
];
/// `STATUS_NAME_MAP` minus `capture_rate`, which the extended stat list has no entry for.
pub const EX_STATUS_NAME_MAP: [(&str, &str); 5] = [
    ("最大HP", "max_hp"),
    ("最大SP", "max_sp"),
    ("攻撃力", "attack"),
    ("所持重量", "weight"),
    ("作業速度", "work_speed"),
];

/// .NET/Palworld ticks -> an ISO-8601 string. Do not recompute the tick math as
/// `ticks as f64 / 10_000_000.0`: `f64` cannot hold a tick count precisely, which
/// silently corrupts any date past roughly year 1000.
pub fn ticks_to_isoformat(ticks: u64) -> String {
    let datetime = summary::ticks_to_datetime(ticks).unwrap_or_else(|| {
        chrono::NaiveDate::from_ymd_opt(1, 1, 1)
            .expect("year 1 is a valid NaiveDate")
            .and_hms_opt(0, 0, 0)
            .expect("midnight is a valid time")
    });
    let microseconds = datetime.time().nanosecond() / 1_000;
    if microseconds == 0 {
        datetime.format("%Y-%m-%dT%H:%M:%S").to_string()
    } else {
        format!("{}.{microseconds:06}", datetime.format("%Y-%m-%dT%H:%M:%S"))
    }
}

const COMPLETED_QUEST_ARRAY: &str = "CompletedQuestArray";
const ORDERED_QUEST_ARRAY: &str = "OrderedQuestArray";

/// Palworld 1.0 renamed both player quest arrays to `<Base>_FullRelease`, and no save
/// carries both namings: a 1.0 save has only the `_FullRelease` pair, a pre-1.0 save only
/// the bare pair. So the name is resolved from the save rather than hard-coded.
///
/// A save carrying NEITHER falls back to the bare name rather than guessing
/// `_FullRelease`. The two arrays resolve independently.
fn quest_array_name(save_data: &Properties, base: &str) -> String {
    let full_release = format!("{base}_FullRelease");
    if save_data
        .0
        .contains_key(&PropertyKey::from(full_release.as_str()))
    {
        full_release
    } else {
        base.to_string()
    }
}

pub(crate) fn save_data_props(player_sav: &crate::ue::Save) -> Result<&Properties, CoreError> {
    props::struct_props(
        player_sav
            .root
            .properties
            .0
            .get(&PropertyKey::from("SaveData"))
            .ok_or_else(|| CoreError::Parse("player SaveData missing".into()))?,
    )
    .ok_or_else(|| CoreError::Parse("player SaveData not a struct".into()))
}

pub(crate) fn container_id_from(save_data: &Properties, name: &str) -> Option<uuid::Uuid> {
    props::struct_props(save_data.0.get(&PropertyKey::from(name))?)
        .and_then(|inner| inner.0.get(&PropertyKey::from("ID")))
        .and_then(props::as_uuid)
}

pub(crate) fn save_data_props_mut(
    player_sav: &mut crate::ue::Save,
) -> Result<&mut Properties, CoreError> {
    props::struct_props_mut(
        player_sav
            .root
            .properties
            .0
            .get_mut(&PropertyKey::from("SaveData"))
            .ok_or_else(|| CoreError::Parse("player SaveData missing".into()))?,
    )
    .ok_or_else(|| CoreError::Parse("player SaveData not a struct".into()))
}

/// How a flag-map write changed the set of `true` keys. Both directions matter:
/// the worldmap UI un-collects an effigy on a single click, so a caller that only
/// counted additions would let an off/on toggle cycle ratchet a counter upward.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FlagDelta {
    added: usize,
    removed: usize,
}

/// A relic type key. The save stores these as `EnumProperty`, but read `Name`/`Str`
/// too rather than silently skipping an entry we would then duplicate.
fn relic_type_name(property: &Property) -> Option<&str> {
    props::as_enum(property).or_else(|| props::as_str(property))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loads a committed fixture save from `tests/fixtures/saves/<name>/`.
    fn load_fixture_session(name: &str) -> SaveSession {
        let save_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/saves")
            .join(name);
        let level_sav_bytes =
            std::fs::read(save_dir.join("Level.sav")).expect("read fixture Level.sav");
        let level_meta_bytes = std::fs::read(save_dir.join("LevelMeta.sav")).ok();

        let mut player_file_refs: std::collections::BTreeMap<
            uuid::Uuid,
            crate::session::PlayerFileData,
        > = std::collections::BTreeMap::new();
        if let Ok(entries) = std::fs::read_dir(save_dir.join("Players")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|ext| ext != "sav") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let (uid_part, is_dps) = match stem.strip_suffix("_dps") {
                    Some(base) => (base, true),
                    None => (stem, false),
                };
                let Ok(uid) = uid_part.parse::<uuid::Uuid>() else {
                    continue;
                };
                let file_ref =
                    player_file_refs
                        .entry(uid)
                        .or_insert(crate::session::PlayerFileData::Paths {
                            sav: None,
                            dps: None,
                        });
                if let crate::session::PlayerFileData::Paths { sav, dps } = file_ref {
                    if is_dps {
                        *dps = Some(path);
                    } else {
                        *sav = Some(path);
                    }
                }
            }
        }

        SaveSession::load(
            crate::session::SaveKind::Steam {
                level_path: save_dir.join("Level.sav"),
            },
            save_dir.to_string_lossy().into_owned(),
            "steam",
            &level_sav_bytes,
            level_meta_bytes.as_deref(),
            None,
            player_file_refs,
            None,
            true,
            &crate::progress::null_progress(),
        )
        .expect("load fixture session")
    }

    fn game_data() -> GameData {
        let json_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/json");
        GameData::load(&json_dir).expect("data dir")
    }

    /// The documented invariant: the legacy flat flags equal the CapturePower by-type flag
    /// set. Checked here against a real 1.0 save, not synthetic data.
    #[test]
    fn collected_relics_capture_power_matches_collected_effigies_on_real_save() {
        let data = game_data();
        let mut session = load_fixture_session("v1_relics");
        let ids: Vec<uuid::Uuid> = session.player_file_refs.keys().copied().collect();
        let mut checked = 0;
        for id in ids {
            let Some(dto) =
                get_player_details(&mut session, &data, id, &crate::progress::null_progress())
                    .unwrap()
            else {
                continue;
            };
            let effigies = dto.collected_effigies.clone().unwrap_or_default();
            let relics = dto.collected_relics.clone().unwrap_or_default();
            let capture_power = relics.get("capture_power").cloned().unwrap_or_default();
            let mut effigies_sorted = effigies.clone();
            effigies_sorted.sort();
            let mut capture_power_sorted = capture_power.clone();
            capture_power_sorted.sort();
            assert_eq!(
                effigies_sorted, capture_power_sorted,
                "{id}: collected_relics[capture_power] must equal collected_effigies"
            );
            if !effigies.is_empty() {
                checked += 1;
            }
        }
        assert!(
            checked > 0,
            "no fixture player had any collected effigies -- the invariant was checked vacuously"
        );
    }

    /// A pre-1.0 save carries no `RelicObtainForInstanceFlagByType` and must read as an empty map.
    #[test]
    fn collected_relics_is_empty_map_on_pre_1_0_save() {
        let data = game_data();
        let mut session = load_fixture_session("world1");
        let ids: Vec<uuid::Uuid> = session.player_file_refs.keys().copied().collect();
        let mut checked = 0;
        for id in ids {
            let Some(dto) =
                get_player_details(&mut session, &data, id, &crate::progress::null_progress())
                    .unwrap()
            else {
                continue;
            };
            assert_eq!(
                dto.collected_relics,
                Some(std::collections::BTreeMap::new()),
                "{id}: pre-1.0 save must read collected_relics as an empty map"
            );
            checked += 1;
        }
        assert!(checked > 0, "no fixture player was loaded from world1");
    }

    fn status_point_struct(name: &str, point: i32) -> StructValue {
        let mut status_props = Properties::default();
        status_props.insert("StatusName", props::name_property(name));
        status_props.insert("StatusPoint", props::int_property(point));
        StructValue::Struct(status_props)
    }

    fn names_of(save_parameter: &Properties, list_name: &str) -> Vec<String> {
        props::struct_values(save_parameter.0.get(&PropertyKey::from(list_name)).unwrap())
            .unwrap()
            .iter()
            .map(|value| {
                let StructValue::Struct(status_props) = value else {
                    panic!("expected a struct row");
                };
                status_props
                    .0
                    .get(&PropertyKey::from("StatusName"))
                    .and_then(props::as_str)
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    /// Among a run of CONSECUTIVE "None" rows, only every other one is dropped:
    /// the prune pass advances its index even after a removal. Pinned because a
    /// `Vec::retain` "fix" would drop all of them and change the written save.
    #[test]
    fn apply_status_points_skips_every_other_consecutive_none_row() {
        let mut save_parameter = Properties::default();
        save_parameter.insert(
            "GotStatusPointList",
            Property::Array(ValueVec::Struct(vec![
                status_point_struct("最大HP", 0),
                status_point_struct("None", 0),
                status_point_struct("None", 0),
                status_point_struct("攻撃力", 0),
            ])),
        );

        apply_status_points(
            &mut save_parameter,
            "GotStatusPointList",
            &OrderedMap::new(),
            &STATUS_NAME_MAP,
            true,
        );

        assert_eq!(
            names_of(&save_parameter, "GotStatusPointList"),
            vec![
                "最大HP".to_string(),
                "None".to_string(),
                "攻撃力".to_string(),
            ],
            "of two CONSECUTIVE \"None\" rows, only the first is removed -- \
             the prune pass skips the row that shifts into the vacated slot"
        );
    }

    /// Contrast case: non-consecutive "None" rows are both removed -- no shift to hide
    /// behind. Bounds the skip to exactly the consecutive case.
    #[test]
    fn apply_status_points_removes_non_consecutive_none_rows_normally() {
        let mut save_parameter = Properties::default();
        save_parameter.insert(
            "GotStatusPointList",
            Property::Array(ValueVec::Struct(vec![
                status_point_struct("最大HP", 0),
                status_point_struct("None", 0),
                status_point_struct("攻撃力", 0),
                status_point_struct("None", 0),
                status_point_struct("所持重量", 0),
            ])),
        );

        apply_status_points(
            &mut save_parameter,
            "GotStatusPointList",
            &OrderedMap::new(),
            &STATUS_NAME_MAP,
            true,
        );

        assert_eq!(
            names_of(&save_parameter, "GotStatusPointList"),
            vec![
                "最大HP".to_string(),
                "攻撃力".to_string(),
                "所持重量".to_string(),
            ]
        );
    }
}
