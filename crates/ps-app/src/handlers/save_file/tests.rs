use super::*;

const PLAYER_ONE: &str = "11111111-1111-1111-1111-111111111111";

#[test]
fn test_parse_player_file_stem() {
    assert_eq!(
        Some((PLAYER_ONE.parse().unwrap(), false)),
        parse_player_file_stem(PLAYER_ONE)
    );
    assert_eq!(
        Some((PLAYER_ONE.parse().unwrap(), true)),
        parse_player_file_stem(&format!("{PLAYER_ONE}_dps"))
    );
    assert_eq!(None, parse_player_file_stem("not-a-uuid"));
    assert_eq!(None, parse_player_file_stem(""));
}

#[test]
fn test_validate_steam_save_directory_reports_missing_level_sav_first() {
    let temp_dir = tempfile::tempdir().unwrap();
    let level_sav_path = temp_dir.path().join("Level.sav");

    let error = validate_steam_save_directory(&level_sav_path.to_string_lossy())
        .unwrap_err()
        .to_string();
    assert_eq!("Level.sav file not found in the selected directory.", error);
}

#[test]
fn test_validate_steam_save_directory_reports_missing_players_directory() {
    let temp_dir = tempfile::tempdir().unwrap();
    std::fs::write(temp_dir.path().join("Level.sav"), b"x").unwrap();
    let level_sav_path = temp_dir.path().join("Level.sav");

    let error = validate_steam_save_directory(&level_sav_path.to_string_lossy())
        .unwrap_err()
        .to_string();
    assert_eq!(
        "Players directory not found in the selected directory.",
        error
    );
}

#[test]
fn test_validate_steam_save_directory_reports_no_player_saves() {
    let temp_dir = tempfile::tempdir().unwrap();
    std::fs::write(temp_dir.path().join("Level.sav"), b"x").unwrap();
    std::fs::create_dir(temp_dir.path().join("Players")).unwrap();
    let level_sav_path = temp_dir.path().join("Level.sav");

    let error = validate_steam_save_directory(&level_sav_path.to_string_lossy())
        .unwrap_err()
        .to_string();
    assert_eq!(
        "No player save files found in the Players directory.",
        error
    );
}

#[test]
fn test_validate_steam_save_directory_succeeds_without_optional_files() {
    let temp_dir = tempfile::tempdir().unwrap();
    std::fs::write(temp_dir.path().join("Level.sav"), b"x").unwrap();
    let players_dir = temp_dir.path().join("Players");
    std::fs::create_dir(&players_dir).unwrap();
    std::fs::write(players_dir.join(format!("{PLAYER_ONE}.sav")), b"x").unwrap();
    let level_sav_path = temp_dir.path().join("Level.sav");

    let layout = validate_steam_save_directory(&level_sav_path.to_string_lossy()).unwrap();
    assert!(layout.level_meta.is_none());
    assert!(layout.global_pal_storage_sav.is_none());
    assert_eq!(players_dir, layout.players_dir);
}

#[test]
fn test_validate_steam_save_directory_finds_optional_files_when_present() {
    // save_dir = temp_dir/world (so save_dir.parent() = temp_dir, a
    // location this test can safely write GlobalPalStorage.sav into
    // without touching anything outside its own sandbox).
    let temp_dir = tempfile::tempdir().unwrap();
    let save_dir = temp_dir.path().join("world");
    std::fs::create_dir(&save_dir).unwrap();
    std::fs::write(save_dir.join("Level.sav"), b"x").unwrap();
    std::fs::write(save_dir.join("LevelMeta.sav"), b"x").unwrap();
    let players_dir = save_dir.join("Players");
    std::fs::create_dir(&players_dir).unwrap();
    std::fs::write(players_dir.join(format!("{PLAYER_ONE}.sav")), b"x").unwrap();
    std::fs::write(temp_dir.path().join("GlobalPalStorage.sav"), b"x").unwrap();
    let level_sav_path = save_dir.join("Level.sav");

    let layout = validate_steam_save_directory(&level_sav_path.to_string_lossy()).unwrap();
    assert!(layout.level_meta.is_some());
    assert_eq!(
        temp_dir.path().join("GlobalPalStorage.sav"),
        layout.global_pal_storage_sav.unwrap()
    );
}

#[test]
fn validate_steam_save_directory_finds_optional_world_option() {
    let temp_dir = tempfile::tempdir().unwrap();
    let save_dir = temp_dir.path().join("MyWorld");
    std::fs::create_dir_all(save_dir.join("Players")).unwrap();
    std::fs::write(save_dir.join("Level.sav"), b"L").unwrap();
    std::fs::write(
        save_dir.join("Players").join(format!("{PLAYER_ONE}.sav")),
        b"P",
    )
    .unwrap();
    std::fs::write(save_dir.join("WorldOption.sav"), b"W").unwrap();

    let level_sav_path = save_dir.join("Level.sav");
    let layout = validate_steam_save_directory(&level_sav_path.to_string_lossy()).unwrap();

    assert_eq!(Some(save_dir.join("WorldOption.sav")), layout.world_option);
}

#[test]
fn validate_steam_save_directory_tolerates_missing_world_option() {
    let temp_dir = tempfile::tempdir().unwrap();
    let save_dir = temp_dir.path().join("MyWorld");
    std::fs::create_dir_all(save_dir.join("Players")).unwrap();
    std::fs::write(save_dir.join("Level.sav"), b"L").unwrap();
    std::fs::write(
        save_dir.join("Players").join(format!("{PLAYER_ONE}.sav")),
        b"P",
    )
    .unwrap();

    let level_sav_path = save_dir.join("Level.sav");
    let layout = validate_steam_save_directory(&level_sav_path.to_string_lossy()).unwrap();

    assert_eq!(
        None, layout.world_option,
        "WorldOption is optional, like LevelMeta"
    );
}

#[test]
fn test_discover_player_file_refs_pairs_sav_and_dps_and_skips_invalid_names() {
    let temp_dir = tempfile::tempdir().unwrap();
    std::fs::write(temp_dir.path().join(format!("{PLAYER_ONE}.sav")), b"x").unwrap();
    std::fs::write(temp_dir.path().join(format!("{PLAYER_ONE}_dps.sav")), b"y").unwrap();
    std::fs::write(temp_dir.path().join("not-a-uuid.sav"), b"z").unwrap();
    std::fs::write(temp_dir.path().join("ignored.txt"), b"w").unwrap();

    let (refs, discovery_order) = discover_player_file_refs(temp_dir.path()).unwrap();
    assert_eq!(1, refs.len());
    let uid: Uuid = PLAYER_ONE.parse().unwrap();
    assert_eq!(vec![uid], discovery_order);
    match &refs[&uid] {
        PlayerFileData::Paths { sav, dps } => {
            assert!(sav.is_some());
            assert!(dps.is_some());
        }
        other => panic!("expected Paths variant, got {other:?}"),
    }
}

/// Real-filesystem companion to the synthetic test below: whatever order
/// `std::fs::read_dir` hands back on this platform, the discovery order must
/// match it. On NTFS that is name-sorted, which for UUID names coincides
/// with `Uuid`'s `Ord`, so this alone cannot catch a resort — see
/// `test_collect_player_file_refs_preserves_a_non_sorted_discovery_order`.
#[test]
fn test_discover_player_file_refs_discovery_order_matches_raw_read_dir_order() {
    let temp_dir = tempfile::tempdir().unwrap();
    let uuids = [
        "33333333-3333-3333-3333-333333333333",
        "11111111-1111-1111-1111-111111111111",
        "22222222-2222-2222-2222-222222222222",
    ];
    for uuid in uuids {
        std::fs::write(temp_dir.path().join(format!("{uuid}.sav")), b"x").unwrap();
    }

    let expected_order: Vec<Uuid> = std::fs::read_dir(temp_dir.path())
        .unwrap()
        .filter_map(|dir_entry| dir_entry.ok())
        .filter_map(|dir_entry| {
            dir_entry
                .path()
                .file_stem()
                .and_then(|stem| stem.to_string_lossy().parse::<Uuid>().ok())
        })
        .collect();

    let (_, discovery_order) = discover_player_file_refs(temp_dir.path()).unwrap();
    assert_eq!(expected_order, discovery_order);
}

/// Feeds `collect_player_file_refs` a hand-built, deliberately
/// NON-ascending path sequence, bypassing `read_dir`'s platform-specific
/// enumeration order. This is the test that catches a regression to
/// emitting `player_file_refs.keys()` (UUID-sorted) as the wire order.
#[test]
fn test_collect_player_file_refs_preserves_a_non_sorted_discovery_order() {
    let highest: Uuid = "ffffffff-ffff-ffff-ffff-ffffffffffff".parse().unwrap();
    let lowest: Uuid = "00000000-0000-0000-0000-000000000000".parse().unwrap();
    let middle: Uuid = "77777777-7777-7777-7777-777777777777".parse().unwrap();
    // Descending: the opposite of BTreeMap<Uuid, _>'s iteration order, so a
    // resort anywhere in the pipeline is visible.
    let paths = vec![
        PathBuf::from(format!("{highest}.sav")),
        PathBuf::from(format!("{middle}.sav")),
        PathBuf::from(format!("{lowest}.sav")),
    ];

    let (refs, discovery_order) = collect_player_file_refs(paths);

    assert_eq!(vec![highest, middle, lowest], discovery_order);
    // Sanity: the map itself is still UUID-sorted, proving the two are
    // genuinely different orderings and this isn't a vacuous check.
    assert_eq!(
        vec![lowest, middle, highest],
        refs.keys().copied().collect::<Vec<_>>()
    );
}

#[test]
fn test_ensure_entry_count_within_limit() {
    assert!(ensure_entry_count_within_limit(10, 10).is_ok());
    let error = ensure_entry_count_within_limit(11, 10)
        .unwrap_err()
        .to_string();
    assert!(error.contains("11 entries"));
    assert!(error.contains("exceeding the 10-entry limit"));
}

#[test]
fn test_ensure_entry_size_within_limit() {
    assert!(ensure_entry_size_within_limit("Level.sav", 10, 10).is_ok());
    let error = ensure_entry_size_within_limit("Level.sav", 11, 10)
        .unwrap_err()
        .to_string();
    assert!(error.contains("'Level.sav'"));
    assert!(error.contains("exceeds the 10-byte decompression limit"));
}

#[test]
fn test_resolve_zip_layout_flat_zip_uses_uploaded_save_as_id() {
    let file_list = vec!["Level.sav".to_string(), "Players/x.sav".to_string()];
    let layout = resolve_zip_layout(&file_list);
    assert_eq!("uploaded_save", layout.save_id);
    assert_eq!("Level.sav", layout.level_sav_name);
    assert_eq!("Players/", layout.players_folder);
    assert_eq!("GlobalPalStorage.sav", layout.gps_name);
}

#[test]
fn test_resolve_zip_layout_nested_zip_uses_top_level_folder_as_id() {
    let file_list = vec![
        "MyWorld/Level.sav".to_string(),
        "MyWorld/Players/x.sav".to_string(),
    ];
    let layout = resolve_zip_layout(&file_list);
    assert_eq!("MyWorld", layout.save_id);
    assert_eq!("MyWorld/Level.sav", layout.level_sav_name);
    assert_eq!("MyWorld/Players/", layout.players_folder);
}

#[test]
fn resolve_zip_layout_names_world_option_for_flat_and_nested() {
    let flat = resolve_zip_layout(&["Level.sav".to_string(), "Players/x.sav".to_string()]);
    assert_eq!("WorldOption.sav", flat.world_option_name);

    let nested = resolve_zip_layout(&[
        "MySave/Level.sav".to_string(),
        "MySave/Players/x.sav".to_string(),
    ]);
    assert_eq!("MySave/WorldOption.sav", nested.world_option_name);
}

/// Security-critical: a traversal-shaped top-level entry name can never
/// leave `save_id` holding a '/'. That is what makes `zip_gps_temp_path`
/// safe, and it breaks the moment `resolve_zip_layout` takes more than the
/// first path segment.
#[test]
fn test_resolve_zip_layout_save_id_never_contains_a_path_separator() {
    for first_entry in [
        "../../evil/Level.sav",
        "/etc/passwd/Level.sav",
        "..\\windows\\Level.sav", // backslash is not '/' -- stays in one segment
        "Level.sav",
    ] {
        let layout = resolve_zip_layout(&[first_entry.to_string()]);
        assert!(
            !layout.save_id.contains('/'),
            "save_id must never contain '/', got {:?} from {first_entry:?}",
            layout.save_id
        );
    }
}

/// A hostile `save_id` cannot make the GPS temp file escape the OS temp
/// directory: `Path::join` only escapes its base via a `/`-separated `..`
/// component, and `save_id` can never contain `/` (test above).
#[test]
fn test_zip_gps_temp_path_never_escapes_the_temp_directory() {
    for save_id in ["..", "...", "normal_id", "", "%2e%2e"] {
        let path = zip_gps_temp_path(save_id);
        assert_eq!(std::env::temp_dir(), path.parent().unwrap());
    }
}

/// The download zip uses LOWERCASE hex, no dashes.
#[test]
fn download_player_stem_is_lowercase() {
    let uid: Uuid = "ABCDEF12-3456-7890-ABCD-EF1234567890".parse().unwrap();
    assert_eq!(
        "abcdef1234567890abcdef1234567890",
        download_player_stem(&uid)
    );
}

/// The on-disk Steam write uses UPPERCASE hex, no dashes — the exact
/// opposite casing from `download_player_stem`. The two must never be
/// collapsed into one helper.
#[test]
fn save_modded_player_stem_is_uppercase() {
    let uid: Uuid = "abcdef12-3456-7890-abcd-ef1234567890".parse().unwrap();
    assert_eq!(
        "ABCDEF1234567890ABCDEF1234567890",
        save_modded_player_stem(&uid)
    );
    // Guard the divergence directly: same uuid, opposite case.
    assert_ne!(save_modded_player_stem(&uid), download_player_stem(&uid));
}

#[test]
fn is_player_save_file_accepts_uuid_saves_and_rejects_junk() {
    assert!(is_player_save_file(
        "00000000000000000000000000000001.sav"
    ));
    assert!(is_player_save_file(
        "0123456789ABCDEFfedcba9876543210.sav"
    ));
    assert!(is_player_save_file(
        "00000000000000000000000000000001_dps.sav"
    ));

    assert!(!is_player_save_file("notes.sav")); // non-hex stem
    assert!(!is_player_save_file("0000.sav")); // too short
    assert!(!is_player_save_file(
        "00000000000000000000000000000001.txt"
    )); // wrong extension
    assert!(!is_player_save_file(
        "0000000000000000000000000000000G.sav"
    )); // non-hex digit
    assert!(!is_player_save_file(
        "00000000000000000000000000000001"
    )); // no extension
    assert!(!is_player_save_file("_dps.sav")); // empty hex stem
}

/// `OrderedMap<i32, _>` must round-trip the string-keyed JSON objects the
/// wire uses for `modified_dps_pals`/`modified_gps_pals`. Parsed from raw
/// text, not `json!`, so the key genuinely flows through serde_json's
/// map-key coercion (`"7"` → `7i32`).
#[test]
fn int_keyed_ordered_map_deserializes_from_string_keys() {
    let map: OrderedMap<i32, i64> = serde_json::from_str(r#"{"7": 70, "3": 30}"#).unwrap();
    let entries: Vec<(i32, i64)> = map.into_iter().collect();
    assert_eq!(vec![(7, 70), (3, 30)], entries);
}

#[test]
fn copy_dir_recursive_mirrors_nested_tree() {
    let temp_dir = tempfile::tempdir().unwrap();
    let src = temp_dir.path().join("src");
    let nested = src.join("Players");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(src.join("Level.sav"), b"level-bytes").unwrap();
    std::fs::write(nested.join("PLAYER.sav"), b"player-bytes").unwrap();

    let dst = temp_dir.path().join("dst");
    copy_dir_recursive(&src, &dst).unwrap();

    assert_eq!(
        b"level-bytes".to_vec(),
        std::fs::read(dst.join("Level.sav")).unwrap()
    );
    assert_eq!(
        b"player-bytes".to_vec(),
        std::fs::read(dst.join("Players/PLAYER.sav")).unwrap()
    );
}

/// A missing `save_dir` must copy nothing and report "skipping backup".
#[test]
fn backup_save_directory_skips_and_reports_a_missing_directory() {
    let temp_dir = tempfile::tempdir().unwrap();
    let backup_base = temp_dir.path().join("backups/steam");
    let absent_save_dir = temp_dir.path().join("does_not_exist");

    let recorded: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded_for_sink = recorded.clone();
    let progress: ProgressSink = std::sync::Arc::new(move |message: &str| {
        recorded_for_sink.lock().unwrap().push(message.to_string());
    });

    backup_save_directory(&absent_save_dir, &backup_base, &progress).unwrap();

    let messages = recorded.lock().unwrap();
    assert!(messages
        .iter()
        .any(|m| m == "Backing up save directory... 🤓"));
    assert!(messages.iter().any(|m| m
        == &format!(
            "Save directory {} not found, skipping backup",
            absent_save_dir.display()
        )));
    // Nothing was copied: backup_base holds no per-save subdirectory.
    let created: Vec<_> = std::fs::read_dir(&backup_base).unwrap().collect();
    assert!(created.is_empty(), "no backup dir should be created");
}

/// Only whitelisted files reach the backup; stray root files, unknown
/// subfolders, and non-UUID `Players/` entries are excluded.
#[test]
fn backup_save_directory_copies_only_whitelisted_files() {
    let temp_dir = tempfile::tempdir().unwrap();
    let save_dir = temp_dir.path().join("world");
    let players_dir = save_dir.join("Players");
    std::fs::create_dir_all(&players_dir).unwrap();

    // Whitelisted contents.
    std::fs::write(save_dir.join("Level.sav"), b"level").unwrap();
    std::fs::write(save_dir.join("LevelMeta.sav"), b"meta").unwrap();
    std::fs::write(save_dir.join("LocalData.sav"), b"local").unwrap();
    std::fs::write(save_dir.join("WorldOption.sav"), b"option").unwrap();
    let player = "00000000000000000000000000000001.sav";
    let player_dps = "00000000000000000000000000000001_dps.sav";
    std::fs::write(players_dir.join(player), b"p").unwrap();
    std::fs::write(players_dir.join(player_dps), b"pd").unwrap();

    // Decoys that must NOT be backed up.
    std::fs::write(save_dir.join("readme.txt"), b"junk").unwrap();
    std::fs::create_dir_all(save_dir.join("mods")).unwrap();
    std::fs::write(save_dir.join("mods/foo.pak"), b"pak").unwrap();
    std::fs::write(players_dir.join("notes.sav"), b"junk").unwrap();
    std::fs::create_dir_all(players_dir.join("junk")).unwrap();
    std::fs::write(players_dir.join("junk/inner.sav"), b"junk").unwrap();

    let backup_base = temp_dir.path().join("backups/steam");
    backup_save_directory(
        &save_dir,
        &backup_base,
        &ps_core::progress::null_progress(),
    )
    .unwrap();

    let backup_dirs: Vec<PathBuf> = std::fs::read_dir(&backup_base)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    assert_eq!(1, backup_dirs.len(), "one backup dir expected");
    let backup = &backup_dirs[0];

    // Whitelist present.
    assert!(backup.join("Level.sav").is_file());
    assert!(backup.join("LevelMeta.sav").is_file());
    assert!(backup.join("LocalData.sav").is_file());
    assert!(backup.join("WorldOption.sav").is_file());
    assert!(backup.join("Players").join(player).is_file());
    assert!(backup.join("Players").join(player_dps).is_file());

    // Decoys absent.
    assert!(!backup.join("readme.txt").exists());
    assert!(!backup.join("mods").exists());
    assert!(!backup.join("Players").join("notes.sav").exists());
    assert!(!backup.join("Players").join("junk").exists());
}

/// Hermetic full write-path test: the `world1` fixture is copied into a
/// `TempDir` and the session level_path points at that copy, so nothing can
/// touch the user's real saves, the committed fixtures, or the process CWD.
#[test]
fn write_steam_modded_save_backs_up_and_writes_into_a_temp_dir() {
    let fixture = fixture_world1_dir();
    let temp_dir = tempfile::tempdir().unwrap();
    let save_dir = temp_dir.path().join("world");
    copy_dir_recursive(&fixture, &save_dir).unwrap();

    let level_path = save_dir.join("Level.sav");
    let level_bytes = std::fs::read(&level_path).unwrap();
    let meta_bytes = std::fs::read(save_dir.join("LevelMeta.sav")).unwrap();

    let session = SaveSession::load(
        SaveKind::Steam {
            level_path: level_path.clone(),
        },
        level_path.to_string_lossy().into_owned(),
        "steam",
        &level_bytes,
        Some(&meta_bytes),
        None,
        BTreeMap::new(),
        None,
        true,
        &ps_core::progress::null_progress(),
    )
    .unwrap();

    // Overwrite Level.sav/LevelMeta.sav with sentinels first, so a
    // successful write is observable as their disappearance.
    std::fs::write(&level_path, b"STALE").unwrap();
    std::fs::write(save_dir.join("LevelMeta.sav"), b"STALE").unwrap();

    let backup_base = temp_dir.path().join("backups/steam");
    write_steam_modded_save(
        &session,
        &level_path,
        &backup_base,
        &ps_core::progress::null_progress(),
    )
    .unwrap();

    // Both files were re-serialized: the STALE sentinels are gone.
    let written_level = std::fs::read(&level_path).unwrap();
    let written_meta = std::fs::read(save_dir.join("LevelMeta.sav")).unwrap();
    assert_ne!(b"STALE".to_vec(), written_level);
    assert_ne!(b"STALE".to_vec(), written_meta);
    assert!(!written_level.is_empty());
    assert!(!written_meta.is_empty());

    // Exactly one timestamped backup dir, and it captured the pre-write
    // (STALE) Level.sav — proving the backup ran BEFORE the overwrite.
    let backup_dirs: Vec<PathBuf> = std::fs::read_dir(&backup_base)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    assert_eq!(1, backup_dirs.len(), "one backup dir expected");
    assert_eq!(
        b"STALE".to_vec(),
        std::fs::read(backup_dirs[0].join("Level.sav")).unwrap(),
        "backup must contain the pre-overwrite Level.sav"
    );
}

/// A swap that moves the only `_dps.sav` to the other player leaves the file under the
/// old uid stale, and the game would hand that player a duplicate of the moved storage.
#[test]
fn write_steam_modded_save_removes_a_dps_file_the_player_no_longer_has() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/saves/v1_stats");
    let temp_dir = tempfile::tempdir().unwrap();
    let save_dir = temp_dir.path().join("world");
    copy_dir_recursive(&fixture, &save_dir).unwrap();
    let players_dir = save_dir.join("Players");
    let host_dps = players_dir.join("00000000000000000000000000000001_dps.sav");
    let guest_dps = players_dir.join("5DE00645000000000000000000000000_dps.sav");
    assert!(host_dps.is_file());
    assert!(!guest_dps.exists());

    let level_path = save_dir.join("Level.sav");
    let level_bytes = std::fs::read(&level_path).unwrap();
    let meta_bytes = std::fs::read(save_dir.join("LevelMeta.sav")).unwrap();
    let (player_file_refs, _) = discover_player_file_refs(&players_dir).unwrap();
    let mut session = SaveSession::load(
        SaveKind::Steam {
            level_path: level_path.clone(),
        },
        level_path.to_string_lossy().into_owned(),
        "steam",
        &level_bytes,
        Some(&meta_bytes),
        None,
        player_file_refs,
        None,
        true,
        &ps_core::progress::null_progress(),
    )
    .unwrap();
    session
        .swap_player_uids(
            "00000000-0000-0000-0000-000000000001".parse().unwrap(),
            "5de00645-0000-0000-0000-000000000000".parse().unwrap(),
            &ps_core::progress::null_progress(),
        )
        .unwrap();

    write_steam_modded_save(
        &session,
        &level_path,
        &temp_dir.path().join("backups/steam"),
        &ps_core::progress::null_progress(),
    )
    .unwrap();

    assert!(guest_dps.is_file());
    assert!(!host_dps.exists());
}

#[test]
fn write_steam_modded_save_backs_up_gps_only_under_the_backup_base() {
    let temp_dir = tempfile::tempdir().unwrap();
    let save_dir = temp_dir.path().join("world");
    copy_dir_recursive(&fixture_world1_dir(), &save_dir).unwrap();
    let gps_path = temp_dir.path().join("GlobalPalStorage.sav");
    let gps_bytes = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/saves/GlobalPalStorage.sav"),
    )
    .unwrap();
    std::fs::write(&gps_path, &gps_bytes).unwrap();

    let level_path = save_dir.join("Level.sav");
    let mut session = SaveSession::load(
        SaveKind::Steam {
            level_path: level_path.clone(),
        },
        level_path.to_string_lossy().into_owned(),
        "steam",
        &std::fs::read(&level_path).unwrap(),
        Some(&std::fs::read(save_dir.join("LevelMeta.sav")).unwrap()),
        None,
        BTreeMap::new(),
        Some(gps_path.clone()),
        true,
        &ps_core::progress::null_progress(),
    )
    .unwrap();
    session.gps.save = Some(ps_core::savio::read_sav_bytes(&gps_bytes).unwrap());

    let backup_base = temp_dir.path().join("backups/steam");
    write_steam_modded_save(
        &session,
        &level_path,
        &backup_base,
        &ps_core::progress::null_progress(),
    )
    .unwrap();

    let beside_gps: Vec<String> = std::fs::read_dir(temp_dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("GlobalPalStorage"))
        .collect();
    assert_eq!(beside_gps, ["GlobalPalStorage.sav"]);

    let backups: Vec<PathBuf> = std::fs::read_dir(&backup_base)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read(&backups[0]).unwrap(), gps_bytes);
}

fn fixture_world1_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/saves/world1")
}
