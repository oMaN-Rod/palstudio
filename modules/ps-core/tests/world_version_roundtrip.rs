use crate::common;

use ps_core::domain::{guild, pal, player, world};
use ps_core::progress::null_progress;
use ps_core::props;
use ps_core::session::{PlayerFileData, SaveKind, SaveSession};
use ps_core::ue::games::palworld::PalMapConcreteModelVariant;
use ps_core::ue::{MapEntry, PalStruct, Property, StructValue};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use uuid::Uuid;

fn load_world(dir: &Path) -> SaveSession {
    let level_path = dir.join("Level.sav");
    let level = fs::read(&level_path).expect("read Level.sav");
    let meta = fs::read(dir.join("LevelMeta.sav")).expect("read LevelMeta.sav");
    let option_path = dir.join("WorldOption.sav");
    let option = option_path
        .is_file()
        .then(|| fs::read(option_path).expect("read WorldOption.sav"));
    let mut players = BTreeMap::new();
    for entry in fs::read_dir(dir.join("Players")).expect("list Players") {
        let path = entry.expect("list player file").path();
        if path.extension().is_none_or(|ext| ext != "sav") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let (uid, is_dps) = stem
            .strip_suffix("_dps")
            .map_or((stem, false), |uid| (uid, true));
        let uid: Uuid = uid.parse().expect("player file UUID");
        let PlayerFileData::Paths { sav, dps } =
            players.entry(uid).or_insert(PlayerFileData::Paths {
                sav: None,
                dps: None,
            })
        else {
            unreachable!();
        };
        if is_dps {
            *dps = Some(path);
        } else {
            *sav = Some(path);
        }
    }
    SaveSession::load(
        SaveKind::Steam { level_path },
        dir.to_string_lossy().into_owned(),
        "steam",
        &level,
        Some(&meta),
        option.as_deref(),
        players,
        None,
        true,
        &null_progress(),
    )
    .expect("load world through SaveSession")
}

fn copy_world(source: &Path, dest: &Path) {
    for name in ["Level.sav", "LevelMeta.sav", "WorldOption.sav"] {
        let path = source.join(name);
        if name != "WorldOption.sav" || path.is_file() {
            fs::copy(path, dest.join(name)).expect("copy world file");
        }
    }
    let players_dir = dest.join("Players");
    fs::create_dir(&players_dir).expect("create Players directory");
    for entry in fs::read_dir(source.join("Players")).expect("list fixture Players") {
        let entry = entry.expect("list fixture player file");
        if entry.file_type().unwrap().is_file() {
            fs::copy(entry.path(), players_dir.join(entry.file_name())).expect("copy player file");
        }
    }
}

fn save_world(session: &SaveSession, dir: &Path) {
    fs::write(dir.join("Level.sav"), session.level_sav_bytes().unwrap()).unwrap();
    fs::write(
        dir.join("LevelMeta.sav"),
        session.level_meta_sav_bytes().unwrap().unwrap(),
    )
    .unwrap();
    for (uid, (sav_bytes, dps_bytes)) in session.player_sav_bytes().unwrap() {
        let PlayerFileData::Paths {
            sav: Some(sav),
            dps,
        } = &session.player_file_refs[&uid]
        else {
            panic!("loaded player must have a save file in the temporary world");
        };
        fs::write(sav, sav_bytes).unwrap();
        if let Some(bytes) = dps_bytes {
            fs::write(dps.as_ref().expect("loaded DPS path"), bytes).unwrap();
        }
    }
}

fn assert_entries_unchanged<T: PartialEq>(expected: &[T], actual: &[T], name: &str) {
    assert_eq!(expected.len(), actual.len(), "{name} length changed");
    for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        assert!(expected == actual, "{name}[{index}] changed");
    }
}

fn set_expected_slot_count(entry: &mut MapEntry, slot_index: i32, count: i32) {
    let slots = props::get_in_mut(&mut entry.value, &["Slots"])
        .and_then(props::struct_values_mut)
        .expect("item container slots");
    for slot in slots {
        let StructValue::Struct(properties) = slot else {
            continue;
        };
        let Some(Property::Struct(StructValue::Game(PalStruct::ItemContainerSlots(raw)))) =
            props::get_mut(properties, &["RawData"])
        else {
            continue;
        };
        if raw.slot_index == slot_index {
            raw.count = count;
            return;
        }
    }
    panic!("edited slot missing from original container");
}

fn edit_and_reload(version: &str) {
    let root = std::env::var_os("PALSTUDIO_V11_TEST_SAVES")
        .expect("set PALSTUDIO_V11_TEST_SAVES to the parent directory of v11 and pre11");
    let temp = tempfile::tempdir().expect("temporary world directory");
    copy_world(&Path::new(&root).join(version), temp.path());

    let data = common::game_data();
    let progress = null_progress();
    let mut session = load_world(temp.path());
    let header = session.level.header.clone();
    let meta_header = session.level_meta.as_ref().unwrap().header.clone();
    let groups = session.group_map().unwrap().to_vec();
    let characters = session.character_map().unwrap().to_vec();
    let map_objects = world::map_object_values(&session.level)
        .unwrap()
        .unwrap()
        .to_vec();
    let character_containers = session.character_container_map().unwrap().to_vec();
    let mut item_containers = session.item_container_map().unwrap().to_vec();
    assert!(!map_objects.is_empty());
    let has_v11_convert_item = map_objects.iter().any(|object| {
        let StructValue::Struct(properties) = object else {
            return false;
        };
        let Some(Property::Struct(StructValue::Game(PalStruct::MapConcreteModel(model)))) =
            props::get(properties, &["ConcreteModel", "RawData"])
        else {
            return false;
        };
        matches!(&model.model_data, PalMapConcreteModelVariant::ConvertItem(raw) if raw.extra_bytes.len() == 42)
    });
    assert_eq!(has_v11_convert_item, version == "v11");

    let player_id = session.player_summary_order[0];
    let mut details = player::get_player_details(&mut session, &data, player_id, &progress)
        .unwrap()
        .expect("open player");
    let loaded = &session.loaded_players[&player_id];
    let player_header = loaded.sav.header.clone();
    let dps_header = loaded
        .dps
        .as_ref()
        .expect("fixture player DPS")
        .header
        .clone();
    let guild_id = details.guild_id.expect("player guild");
    let guild_details = guild::get_guild_details(&mut session, &data, guild_id)
        .unwrap()
        .expect("open guild");
    assert!(guild_details.players.contains(&player_id));

    let (&pal_id, pal_details) = details.pals.iter().next().expect("player has a pal");
    let mut pal_details = pal_details.clone();
    let nickname = "Roundtrip Pal".to_string();
    assert_ne!(pal_details.nickname.as_ref(), Some(&nickname));
    pal_details.nickname = Some(nickname.clone());

    let mut container = details.common_container.take().expect("common inventory");
    let slot = container
        .slots
        .iter()
        .find(|slot| {
            slot.local_id == Some(Uuid::nil())
                && slot
                    .static_id
                    .as_deref()
                    .is_some_and(|id| !id.is_empty() && id != "None")
                && slot.count > 0
        })
        .expect("inventory has a stackable item");
    let mut slot = slot.clone();
    slot.count = if slot.count > 1 { slot.count - 1 } else { 2 };
    let (slot_index, count) = (slot.slot_index, slot.count);
    let container_id = container.id;
    container.slots = vec![slot];
    set_expected_slot_count(
        &mut item_containers[session.item_container_index[&container_id]],
        slot_index,
        count,
    );

    details.common_container = Some(container);
    details.essential_container = None;
    details.weapon_load_out_container = None;
    details.player_equipment_armor_container = None;
    details.food_equip_container = None;
    details.level = if details.level > 1 {
        details.level - 1
    } else {
        2
    };
    let level = details.level;
    player::update_players(
        &mut session,
        &data,
        &[(player_id, details)].into_iter().collect(),
        &progress,
    )
    .unwrap();
    pal::update_pals(
        &mut session,
        &data,
        &[(pal_id, pal_details)].into_iter().collect(),
        &progress,
    )
    .unwrap();
    save_world(&session, temp.path());

    let mut reloaded = load_world(temp.path());
    let details = player::get_player_details(&mut reloaded, &data, player_id, &progress)
        .unwrap()
        .expect("reopen player");
    let guild_details = guild::get_guild_details(&mut reloaded, &data, guild_id)
        .unwrap()
        .expect("reopen guild");
    assert!(guild_details.players.contains(&player_id));
    assert_eq!(details.guild_id, Some(guild_id));
    assert_eq!(details.level, level);
    assert_eq!(details.pals.get(&pal_id).unwrap().nickname, Some(nickname));
    let container = details.common_container.expect("reopen common inventory");
    assert_eq!(container.id, container_id);
    assert_eq!(
        container
            .slots
            .iter()
            .find(|slot| slot.slot_index == slot_index)
            .unwrap()
            .count,
        count
    );
    assert_eq!(reloaded.level.header, header);
    assert_eq!(reloaded.level_meta.as_ref().unwrap().header, meta_header);
    let loaded = &reloaded.loaded_players[&player_id];
    assert_eq!(loaded.sav.header, player_header);
    assert_eq!(
        loaded.dps.as_ref().expect("reopen player DPS").header,
        dps_header
    );
    assert_entries_unchanged(&groups, reloaded.group_map().unwrap(), "GroupSaveDataMap");

    let reloaded_characters = reloaded.character_map().unwrap();
    assert_eq!(characters.len(), reloaded_characters.len());
    let mut edited = 0;
    for (index, (expected, actual)) in characters.iter().zip(reloaded_characters).enumerate() {
        assert!(
            expected.key == actual.key,
            "CharacterSaveParameterMap[{index}] key changed"
        );
        if (world::entry_is_player(expected) && world::entry_player_uid(expected) == Some(player_id))
            || world::entry_instance_id(expected) == Some(pal_id)
        {
            edited += 1;
        } else {
            assert!(
                expected == actual,
                "CharacterSaveParameterMap[{index}] changed"
            );
        }
    }
    assert_eq!(edited, 2, "exactly the edited player and pal are excluded");

    assert_entries_unchanged(
        &map_objects,
        world::map_object_values(&reloaded.level).unwrap().unwrap(),
        "MapObjectSaveData",
    );
    assert_entries_unchanged(
        &character_containers,
        reloaded.character_container_map().unwrap(),
        "CharacterContainerSaveData",
    );
    assert_entries_unchanged(
        &item_containers,
        reloaded.item_container_map().unwrap(),
        "ItemContainerSaveData",
    );
}

#[test]
#[ignore = "needs PALSTUDIO_V11_TEST_SAVES"]
fn palworld_v11_edit_round_trip() {
    edit_and_reload("v11");
}

#[test]
#[ignore = "needs PALSTUDIO_V11_TEST_SAVES"]
fn palworld_pre11_edit_round_trip() {
    edit_and_reload("pre11");
}
