use super::*;
use std::sync::{Arc, Mutex};
use crate::ue::{MapEntry, Properties, Property, StructValue};

const PLAYER_ONE: &str = "11111111-1111-1111-1111-111111111111";

fn fguid(text: &str) -> crate::ue::FGuid {
    serde_json::from_value(serde_json::Value::String(text.to_string())).unwrap()
}

fn guid_property(text: &str) -> Property {
    Property::Struct(StructValue::Guid(fguid(text)))
}

fn well_formed_pal_entry(owner_uid: &str, instance_id: &str) -> MapEntry {
    let mut save_parameter = Properties::default();
    save_parameter.insert("OwnerPlayerUId", guid_property(owner_uid));
    let mut object = Properties::default();
    object.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );
    let character_data = crate::ue::games::palworld::PalCharacterData {
        object,
        unknown_bytes: [0; 4],
        group_id: crate::ue::FGuid::nil(),
        trailing_bytes: [0; 4],
    };
    let mut value_properties = Properties::default();
    value_properties.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterData(character_data))),
    );
    let mut key_properties = Properties::default();
    key_properties.insert(
        "PlayerUId",
        guid_property("00000000-0000-0000-0000-000000000000"),
    );
    key_properties.insert("InstanceId", guid_property(instance_id));
    MapEntry {
        key: Property::Struct(StructValue::Struct(key_properties)),
        value: Property::Struct(StructValue::Struct(value_properties)),
    }
}

#[test]
fn test_malformed_entries_are_skipped_without_panicking() {
    // Neither a non-struct value nor a wrong-variant `RawData` may panic.
    let not_a_struct_at_all = MapEntry {
        key: guid_property(PLAYER_ONE),
        value: Property::Bool(true),
    };
    let mut wrong_raw_data_variant_value = Properties::default();
    wrong_raw_data_variant_value.insert("RawData", Property::Bool(false));
    let wrong_raw_data_variant = MapEntry {
        key: guid_property(PLAYER_ONE),
        value: Property::Struct(StructValue::Struct(wrong_raw_data_variant_value)),
    };
    let good_pal = well_formed_pal_entry(PLAYER_ONE, "aaaaaaaa-0000-0000-0000-000000000001");

    let entries = vec![not_a_struct_at_all, wrong_raw_data_variant, good_pal];

    assert!(save_parameter(&entries[0]).is_none());
    assert!(save_parameter(&entries[1]).is_none());
    assert!(collect_player_entries(&entries).is_empty());

    let owner_counts = build_pal_owner_counts(&entries);
    assert_eq!(
        1,
        owner_counts
            .get(&PLAYER_ONE.parse::<Uuid>().unwrap())
            .copied()
            .unwrap_or(0)
    );
}

#[test]
fn test_zero_ticks_yields_no_last_online_time() {
    let mut properties = Properties::default();
    properties.insert("Timestamp", Property::Struct(StructValue::DateTime(0)));
    assert!(last_online_time_from_root(&properties).is_none());
}

#[test]
fn test_nonzero_ticks_yields_a_last_online_time() {
    let mut properties = Properties::default();
    properties.insert(
        "Timestamp",
        Property::Struct(StructValue::DateTime(638400000000000000)),
    );
    assert!(last_online_time_from_root(&properties).is_some());
}

#[test]
fn test_missing_timestamp_yields_no_last_online_time() {
    assert!(last_online_time_from_root(&Properties::default()).is_none());
}

fn minimal_uesave_save(properties: crate::ue::Properties) -> crate::ue::Save {
    crate::ue::Save {
        header: crate::ue::Header {
            magic: 0,
            save_game_version: 0,
            package_version: crate::ue::PackageVersion { ue4: 0, ue5: None },
            engine_version_major: 0,
            engine_version_minor: 0,
            engine_version_patch: 0,
            engine_version_build: 0,
            engine_version: String::new(),
            custom_version: None,
        },
        schemas: crate::ue::PropertySchemas::default(),
        root: crate::ue::Root {
            save_game_type: String::new(),
            properties,
        },
        extra: Vec::new(),
    }
}

/// Empty but present required maps -- enough for `extract_summaries` to run end to end.
fn minimal_empty_session() -> SaveSession {
    let mut world_save_data = Properties::default();
    world_save_data.insert("CharacterSaveParameterMap", Property::Map(Vec::new()));
    world_save_data.insert("GroupSaveDataMap", Property::Map(Vec::new()));
    let mut root_properties = Properties::default();
    root_properties.insert(
        "worldSaveData",
        Property::Struct(StructValue::Struct(world_save_data)),
    );

    let mut session = SaveSession::new_for_tests(
        crate::session::SaveKind::InMemory,
        minimal_uesave_save(root_properties),
    );
    session.world_name = "Test".to_string();
    session.save_id = "test".to_string();
    session
}

#[test]
fn test_extract_summaries_emits_progress_messages_in_order_for_an_empty_save() {
    let mut session = minimal_empty_session();
    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let log_clone = Arc::clone(&log);
    let progress: ProgressSink = Arc::new(move |message: &str| {
        log_clone.lock().unwrap().push(message.to_string());
    });

    extract_summaries(&mut session, &progress).unwrap();

    assert!(session.player_summaries.is_empty());
    assert!(session.guild_summaries.is_empty());
    assert_eq!(
        vec![
            "Extracting player summaries...".to_string(),
            "Extracting guild summaries...".to_string(),
        ],
        *log.lock().unwrap()
    );
}

fn player_character_entry_with_file_ref(player_uid: &str, nickname: &str) -> MapEntry {
    let mut save_parameter = Properties::default();
    save_parameter.insert("IsPlayer", Property::Bool(true));
    save_parameter.insert("NickName", Property::Str(nickname.to_string()));
    let mut object = Properties::default();
    object.insert(
        "SaveParameter",
        Property::Struct(StructValue::Struct(save_parameter)),
    );
    let character_data = crate::ue::games::palworld::PalCharacterData {
        object,
        unknown_bytes: [0; 4],
        group_id: crate::ue::FGuid::nil(),
        trailing_bytes: [0; 4],
    };
    let mut value_properties = Properties::default();
    value_properties.insert(
        "RawData",
        Property::Struct(StructValue::Game(crate::ue::PalStruct::CharacterData(character_data))),
    );
    let mut key_properties = Properties::default();
    key_properties.insert("PlayerUId", guid_property(player_uid));
    key_properties.insert("InstanceId", guid_property(player_uid));
    MapEntry {
        key: Property::Struct(StructValue::Struct(key_properties)),
        value: Property::Struct(StructValue::Struct(value_properties)),
    }
}

/// The two players are laid out HIGH-then-LOW, deliberately the opposite of `Uuid`'s
/// `Ord`, so encounter order and sorted order differ and the assertions are non-vacuous.
#[test]
fn test_extract_summaries_records_gvas_insertion_order_not_uuid_sorted_order() {
    const HIGH_UUID: &str = "ffffffff-ffff-ffff-ffff-ffffffffffff";
    const LOW_UUID: &str = "00000000-0000-0000-0000-000000000001";
    let high: Uuid = HIGH_UUID.parse().unwrap();
    let low: Uuid = LOW_UUID.parse().unwrap();

    let mut world_save_data = Properties::default();
    world_save_data.insert(
        "CharacterSaveParameterMap",
        Property::Map(vec![
            player_character_entry_with_file_ref(HIGH_UUID, "High"),
            player_character_entry_with_file_ref(LOW_UUID, "Low"),
        ]),
    );
    world_save_data.insert("GroupSaveDataMap", Property::Map(Vec::new()));
    let mut root_properties = Properties::default();
    root_properties.insert(
        "worldSaveData",
        Property::Struct(StructValue::Struct(world_save_data)),
    );

    let mut player_file_refs = BTreeMap::new();
    player_file_refs.insert(
        high,
        crate::session::PlayerFileData::Bytes {
            sav: None,
            dps: None,
        },
    );
    player_file_refs.insert(
        low,
        crate::session::PlayerFileData::Bytes {
            sav: None,
            dps: None,
        },
    );

    let mut session = minimal_empty_session();
    session.level = minimal_uesave_save(root_properties);
    session.player_file_refs = player_file_refs;

    extract_summaries(&mut session, &crate::progress::null_progress()).unwrap();

    assert_eq!(
        vec![high, low],
        session.player_summary_order,
        "player_summary_order must preserve GVAS encounter order (HIGH before LOW)"
    );
    assert_eq!(
        vec![low, high],
        session.player_summaries.keys().copied().collect::<Vec<_>>(),
        "the BTreeMap itself must still be Uuid-sorted (LOW before HIGH) -- \
             this is what makes the check above non-vacuous"
    );
}
