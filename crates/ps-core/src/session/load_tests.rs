use super::*;
use crate::progress::null_progress;

#[test]
fn test_load_real_steam_save() {
    let save_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/saves/v1_relics");
    let level_sav_bytes = std::fs::read(save_dir.join("Level.sav")).unwrap();
    let level_meta_bytes = std::fs::read(save_dir.join("LevelMeta.sav")).ok();

    let mut player_file_refs = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(save_dir.join("Players")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "sav") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let is_dps = stem.contains("_dps");
        let uid: uuid::Uuid = stem.replace("_dps", "").parse().unwrap();
        let file_ref = player_file_refs
            .entry(uid)
            .or_insert(PlayerFileData::Paths {
                sav: None,
                dps: None,
            });
        if let PlayerFileData::Paths { sav, dps } = file_ref {
            if is_dps {
                *dps = Some(path);
            } else {
                *sav = Some(path);
            }
        }
    }

    let progress_log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log_clone = progress_log.clone();
    let progress: crate::progress::ProgressSink = std::sync::Arc::new(move |message: &str| {
        log_clone.lock().unwrap().push(message.to_string());
    });

    let session = SaveSession::load(
        SaveKind::Steam {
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
        &progress,
    )
    .unwrap();

    assert_eq!(level_sav_bytes.len() as u64 + 33, session.size);
    assert!(!session.world_name.is_empty());
    assert!(!session.player_summaries.is_empty());
    assert!(!session.character_index.is_empty());
    assert!(session.character_map().unwrap().len() >= session.character_index.len());

    let logged = progress_log.lock().unwrap();
    assert_eq!("Loading Level.sav...", logged[0]);
    assert!(
        logged[1] == "Loading level meta..." || logged[1] == "No LevelMeta.sav found, skipped."
    );
    assert!(logged.contains(&"Extracting player summaries...".to_string()));
    assert!(logged.contains(&"Extracting guild summaries...".to_string()));
}

#[test]
fn test_load_rejects_garbage_bytes() {
    let result = SaveSession::load(
        SaveKind::InMemory,
        "bad".to_string(),
        "steam",
        b"this is not a save file at all",
        None,
        None,
        std::collections::BTreeMap::new(),
        None,
        true,
        &null_progress(),
    );
    assert!(result.is_err());
}

#[test]
fn test_invalidate_performance_caches_clears_every_field() {
    let level = minimal_uesave_save(crate::ue::Properties::default());
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, level);
    session.caches = WorldCaches {
        character_index: Some(std::collections::HashMap::from([(Uuid::nil(), 0)])),
        item_container_index: Some(std::collections::HashMap::from([(Uuid::nil(), 0)])),
        character_container_index: Some(std::collections::HashMap::from([(Uuid::nil(), 0)])),
        dynamic_item_index: Some(std::collections::HashMap::from([(Uuid::nil(), 0)])),
        pal_owner_counts: Some(std::collections::HashMap::from([(Uuid::nil(), 1)])),
        player_guild_map: Some(std::collections::HashMap::from([(
            Uuid::nil(),
            Uuid::nil(),
        )])),
    };

    session.invalidate_performance_caches();

    assert!(session.caches.character_index.is_none());
    assert!(session.caches.item_container_index.is_none());
    assert!(session.caches.character_container_index.is_none());
    assert!(session.caches.dynamic_item_index.is_none());
    assert!(session.caches.pal_owner_counts.is_none());
    assert!(session.caches.player_guild_map.is_none());
}

/// `new_for_tests` is the sole construction path, so pin every field it defaults.
#[test]
fn test_new_for_tests_sets_kind_and_level_and_defaults_everything_else() {
    let level = minimal_uesave_save(crate::ue::Properties::default());
    let session = SaveSession::new_for_tests(SaveKind::InMemory, level);

    assert!(matches!(session.kind, SaveKind::InMemory));
    assert_eq!("", session.world_name);
    assert_eq!("", session.save_id);
    assert_eq!("steam", session.save_type_label);
    assert_eq!(0, session.size);
    assert!(session.level_meta.is_none());
    assert!(session.world_option.is_none());
    assert!(!session.world_option_dirty);
    assert!(session.player_file_refs.is_empty());
    assert!(session.player_sav_cache.is_empty());
    assert!(session.player_summaries.is_empty());
    assert!(session.guild_summaries.is_empty());
    assert!(session.player_summary_order.is_empty());
    assert!(session.guild_summary_order.is_empty());
    assert!(session.character_index.is_empty());
    assert!(session.item_container_index.is_empty());
    assert!(session.character_container_index.is_empty());
    assert!(session.group_index.is_empty());
    assert!(session.guild_extra_index.is_empty());
    assert!(session.gps.file_path.is_none());
    assert!(!session.gps.loaded);
    assert!(session.loaded_players.is_empty());
    assert!(session.loaded_guilds.is_empty());
    assert!(session.caches.character_index.is_none());
    assert!(session.caches.item_container_index.is_none());
    assert!(session.caches.character_container_index.is_none());
    assert!(session.caches.dynamic_item_index.is_none());
    assert!(session.caches.pal_owner_counts.is_none());
    assert!(session.caches.player_guild_map.is_none());
}

#[test]
fn test_world_name_falls_back_to_unknown_when_save_data_absent() {
    assert_eq!(
        "Unknown",
        world_name_from_meta_properties(&crate::ue::Properties::default())
    );
}

#[test]
fn test_world_name_falls_back_to_unknown_when_world_name_absent() {
    let mut properties = crate::ue::Properties::default();
    properties.insert("SaveData", struct_property(crate::ue::Properties::default()));

    assert_eq!("Unknown", world_name_from_meta_properties(&properties));
}

#[test]
fn test_world_name_falls_back_to_unknown_when_world_name_empty() {
    let mut save_data = crate::ue::Properties::default();
    save_data.insert("WorldName", crate::ue::Property::Str(String::new()));
    let mut properties = crate::ue::Properties::default();
    properties.insert("SaveData", struct_property(save_data));

    assert_eq!("Unknown", world_name_from_meta_properties(&properties));
}

#[test]
fn test_world_name_uses_present_non_empty_value() {
    let mut save_data = crate::ue::Properties::default();
    save_data.insert("WorldName", crate::ue::Property::Str("My World".to_string()));
    let mut properties = crate::ue::Properties::default();
    properties.insert("SaveData", struct_property(save_data));

    assert_eq!("My World", world_name_from_meta_properties(&properties));
}

/// Header/schema fields only matter to the (de)serializer, untouched by these tests.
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

fn session_with_level_properties(root_properties: crate::ue::Properties) -> SaveSession {
    let mut session =
        SaveSession::new_for_tests(SaveKind::InMemory, minimal_uesave_save(root_properties));
    session.world_name = "Test".to_string();
    session.save_id = "test".to_string();
    session
}

fn struct_property(properties: crate::ue::Properties) -> crate::ue::Property {
    crate::ue::Property::Struct(crate::ue::StructValue::Struct(properties))
}

fn empty_map_property() -> crate::ue::Property {
    crate::ue::Property::Map(Vec::new())
}

#[test]
fn test_world_properties_missing_from_level_returns_parse_error() {
    let session = session_with_level_properties(crate::ue::Properties::default());

    match session.world_properties().unwrap_err() {
        CoreError::Parse(message) => {
            assert_eq!("worldSaveData missing from Level.sav", message)
        }
        other => panic!("expected CoreError::Parse, got {other:?}"),
    }
}

#[test]
fn test_required_maps_missing_from_world_save_data_return_named_parse_errors() {
    let mut root_properties = crate::ue::Properties::default();
    root_properties.insert(
        "worldSaveData",
        struct_property(crate::ue::Properties::default()),
    );
    let session = session_with_level_properties(root_properties);

    let cases: [(Result<&[crate::ue::MapEntry], CoreError>, &str); 4] = [
        (session.character_map(), "CharacterSaveParameterMap"),
        (session.item_container_map(), "ItemContainerSaveData"),
        (
            session.character_container_map(),
            "CharacterContainerSaveData",
        ),
        (session.group_map(), "GroupSaveDataMap"),
    ];

    for (result, name) in cases {
        match result.unwrap_err() {
            CoreError::Parse(message) => {
                assert_eq!(format!("{name} missing from worldSaveData"), message)
            }
            other => panic!("expected CoreError::Parse for {name}, got {other:?}"),
        }
    }
}

#[test]
fn test_optional_maps_absent_from_world_save_data_return_none_not_error() {
    let mut root_properties = crate::ue::Properties::default();
    root_properties.insert(
        "worldSaveData",
        struct_property(crate::ue::Properties::default()),
    );
    let session = session_with_level_properties(root_properties);

    assert!(session.base_camp_map().is_none());
    assert!(session.guild_extra_map().is_none());
}

#[test]
fn test_optional_maps_present_in_world_save_data_return_their_entries() {
    let mut world_save_data = crate::ue::Properties::default();
    world_save_data.insert("BaseCampSaveData", empty_map_property());
    world_save_data.insert("GuildExtraSaveDataMap", empty_map_property());
    let mut root_properties = crate::ue::Properties::default();
    root_properties.insert("worldSaveData", struct_property(world_save_data));
    let session = session_with_level_properties(root_properties);

    assert!(session
        .base_camp_map()
        .is_some_and(|entries| entries.is_empty()));
    assert!(session
        .guild_extra_map()
        .is_some_and(|entries| entries.is_empty()));
}

/// Level.sav is untrusted input: a malformed compression header must produce a
/// clean error, never a panic.
#[test]
fn test_parse_palworld_save_rejects_unsupported_and_truncated_formats_cleanly() {
    // Non-CNK compression header: 4-byte uncompressed_len, 4-byte
    // compressed_len, 3-byte magic, 1-byte save_type, then payload.
    fn compression_header(magic: &[u8; 3]) -> Vec<u8> {
        let mut header = vec![0u8; 12];
        header[8..11].copy_from_slice(magic);
        header
    }

    // PlZ (zlib) and CNK (chunked zlib) are supported magics, so these fail
    // on their payloads instead: a bad zlib stream for PlZ, and a 12-byte
    // buffer where CNK needs 24 for its nested header.
    let plz_error = parse_palworld_save(&compression_header(b"PlZ")).unwrap_err();
    assert!(matches!(plz_error, CoreError::Parse(_)), "{plz_error}");

    let cnk_error = parse_palworld_save(&compression_header(b"CNK")).unwrap_err();
    assert!(matches!(cnk_error, CoreError::Parse(_)), "{cnk_error}");

    let unknown_error = parse_palworld_save(&compression_header(b"XYZ")).unwrap_err();
    assert!(
        matches!(unknown_error, CoreError::Parse(_)),
        "{unknown_error}"
    );

    // Fewer than the 12 bytes CompressionHeader::read needs before it can
    // even inspect a magic value.
    let truncated_error = parse_palworld_save(&[0u8; 4]).unwrap_err();
    assert!(matches!(truncated_error, CoreError::Parse(_)));
    assert!(truncated_error.to_string().contains("io error"));
}

fn load_world_option_fixture() -> Result<crate::ue::Save, CoreError> {
    let fixture_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/world_option/19804164.sav");
    let bytes = std::fs::read(&fixture_path)
        .map_err(|e| CoreError::Other(format!("Failed to read fixture: {e}")))?;
    let mut save = crate::savio::read_sav_bytes(&bytes)?;
    crate::domain::world_option::ensure_world_option_schemas(&mut save);
    Ok(save)
}

#[test]
fn apply_world_option_patch_sets_dirty_only_on_real_change() {
    let world_option = load_world_option_fixture().unwrap();
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, minimal_uesave_save(crate::ue::Properties::default()));
    session.world_option = Some(world_option);
    session.world_option_dirty = false;

    assert!(!session.world_option_dirty);

    let current_settings = crate::domain::world_option::read_settings(
        session.world_option.as_ref().unwrap(),
    );
    assert!(!current_settings.is_empty(), "fixture must have at least one setting");
    let first_setting = &current_settings[0];
    let original_value = first_setting.value.clone();

    let different_value = match first_setting.kind {
        crate::domain::world_option::WoKind::Bool => serde_json::json!(!original_value.as_bool().unwrap()),
        crate::domain::world_option::WoKind::Int => {
            let current = original_value.as_i64().unwrap_or(0);
            serde_json::json!(current + 1)
        }
        crate::domain::world_option::WoKind::Float => {
            let current = original_value.as_f64().unwrap_or(0.0);
            serde_json::json!(current + 1.0)
        }
        crate::domain::world_option::WoKind::Str => serde_json::json!("different_value"),
        crate::domain::world_option::WoKind::Name => serde_json::json!("different_name"),
        crate::domain::world_option::WoKind::Enum(name) => {
            let current_str = original_value.as_str().unwrap_or("");
            let new_variant = if current_str.contains("Custom") { "Easy" } else { "Custom" };
            serde_json::json!(format!("{}::{}", name, new_variant))
        }
        crate::domain::world_option::WoKind::EnumArray => serde_json::json!(["SomeValue"]),
        crate::domain::world_option::WoKind::NameArray => serde_json::json!(["SomeName"]),
    };

    let patch = crate::domain::world_option::WorldOptionPatch {
        key: first_setting.key.clone(),
        value: different_value,
    };
    let result = session.apply_world_option_patch(&[patch]);
    assert!(result.is_ok(), "patch should succeed: {result:?}");
    assert!(session.world_option_dirty, "dirty should be true after real change");

    let world_option = load_world_option_fixture().unwrap();
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, minimal_uesave_save(crate::ue::Properties::default()));
    session.world_option = Some(world_option);
    session.world_option_dirty = false;

    let patch = crate::domain::world_option::WorldOptionPatch {
        key: first_setting.key.clone(),
        value: original_value,
    };
    let result = session.apply_world_option_patch(&[patch]);
    assert!(result.is_ok(), "no-op patch should succeed");
    assert!(!session.world_option_dirty, "dirty should remain false on no-op change");
}

#[test]
fn apply_world_option_patch_errors_when_no_world_option_loaded() {
    let mut session = SaveSession::new_for_tests(SaveKind::InMemory, minimal_uesave_save(crate::ue::Properties::default()));
    session.world_option = None;

    let patch = crate::domain::world_option::WorldOptionPatch {
        key: "ExpRate".to_string(),
        value: serde_json::json!(1.0),
    };
    let result = session.apply_world_option_patch(&[patch]);
    assert!(result.is_err(), "should error when world_option is None");
    match result.unwrap_err() {
        CoreError::Other(msg) => {
            assert!(msg.contains("No WorldOption.sav loaded"));
        }
        other => panic!("expected CoreError::Other, got {other:?}"),
    }
}

#[test]
fn load_degrades_gracefully_on_corrupt_world_option() {
    let level_fixture_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/saves/v1_relics/Level.sav");
    let valid_level_bytes = std::fs::read(&level_fixture_path)
        .expect("failed to read Level.sav fixture");

    let corrupt_world_option_bytes = b"not a real sav";

    let session = SaveSession::load(
        SaveKind::InMemory,
        "test_corrupt".to_string(),
        "steam",
        &valid_level_bytes,
        None,
        Some(corrupt_world_option_bytes),
        std::collections::BTreeMap::new(),
        None,
        false,
        &null_progress(),
    );

    assert!(session.is_ok(), "load should succeed despite corrupt WorldOption");

    let session = session.unwrap();
    assert!(session.world_option.is_none(), "corrupted WorldOption should be degraded to None");
}
