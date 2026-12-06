use super::*;
use crate::gamepass::format::ContainerFileList;
use std::sync::Mutex;

/// Serializes tests that mutate process-global env vars so they can't race
/// tests reading production defaults (cargo runs tests in parallel threads).
static ENV_GUARD: Mutex<()> = Mutex::new(());

/// Writes a `container.<seq>` file list plus its blob at a caller-chosen seq;
/// `create_container` itself only ever writes `container.1`.
fn write_file_list_at_seq(blob_dir: &Path, seq: u32, name: &str, data: &[u8]) {
    std::fs::create_dir_all(blob_dir).unwrap();
    let file_uuid = uuid::Uuid::new_v4();
    let mut buffer = Vec::new();
    buffer.extend_from_slice(&CONTAINER_FILE_LIST_VERSION.to_le_bytes());
    buffer.extend_from_slice(&1u32.to_le_bytes()); // file count
    write_utf16_fixed_64(&mut buffer, name).unwrap();
    buffer.extend_from_slice(&[0u8; 16]); // cloud UUID
    buffer.extend_from_slice(file_uuid.as_bytes());
    std::fs::write(blob_dir.join(guid_file_name(&file_uuid)), data).unwrap();
    std::fs::write(blob_dir.join(format!("container.{seq}")), buffer).unwrap();
}

#[test]
fn wgs_dir_name_matcher_accepts_only_the_container_dir_shape() {
    assert!(is_wgs_container_dir_name(
        "000900000487F3B6_0000000000000000000000006B210A9C"
    ));
    assert!(!is_wgs_container_dir_name(
        "t_0000000000000000000000006B210A9C"
    ));
    assert!(!is_wgs_container_dir_name(
        "000900000487f3b6_0000000000000000000000006B210A9C" // lowercase
    ));
    assert!(!is_wgs_container_dir_name("containers.index"));
}

#[test]
fn find_container_dir_under_reports_each_missing_level_distinctly() {
    let missing = std::path::Path::new("Z:/definitely/not/here");
    let error = find_container_dir_under(missing).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Could not find Xbox Palworld installation"
    );

    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp.path().join("SystemAppData").join("wgs")).unwrap();
    let error = find_container_dir_under(temp.path()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Could not find container path. Try running the game once."
    );

    let wgs_leaf = temp
        .path()
        .join("SystemAppData")
        .join("wgs")
        .join("000900000487F3B6_0000000000000000000000006B210A9C");
    std::fs::create_dir_all(&wgs_leaf).unwrap();
    assert_eq!(find_container_dir_under(temp.path()).unwrap(), wgs_leaf);
}

#[test]
fn create_container_writes_list_blob_and_entry_and_reads_back() {
    let temp = tempfile::tempdir().unwrap();
    let entry = create_container(temp.path(), "AAAA", b"level-bytes", "Data", "Level").unwrap();
    assert_eq!(entry.container_name, "AAAA-Level");
    assert_eq!(entry.seq, 1);
    assert_eq!(entry.flag, 5);
    assert_eq!(entry.size, 11);

    let container_dir = temp.path().join(crate::gamepass::format::guid_file_name(
        &entry.container_uuid,
    ));
    let list = ContainerFileList::read_from_file(&container_dir.join("container.1")).unwrap();
    assert_eq!(list.seq, 1);
    assert_eq!(list.files.len(), 1);
    assert_eq!(list.files[0].name, "Data");
    assert_eq!(list.files[0].data, b"level-bytes");

    let blob = read_first_blob(temp.path(), &entry).unwrap();
    assert_eq!(blob, Some((1, b"level-bytes".to_vec())));
}

#[test]
fn read_first_blob_returns_none_for_missing_dir() {
    let temp = tempfile::tempdir().unwrap();
    let entry = create_container(temp.path(), "AAAA", b"x", "Data", "Level").unwrap();
    let ghost = crate::gamepass::format::ContainerEntry {
        container_uuid: uuid::Uuid::new_v4(),
        ..entry
    };
    assert_eq!(read_first_blob(temp.path(), &ghost).unwrap(), None);
}

#[test]
fn backup_copies_whole_tree() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp
        .path()
        .join("000900000487F3B6_0000000000000000000000006B210A9C");
    std::fs::create_dir_all(source.join("SUB")).unwrap();
    std::fs::write(source.join("containers.index"), b"idx").unwrap();
    std::fs::write(source.join("SUB").join("blob"), b"data").unwrap();

    let backups = temp.path().join("backups").join("gamepass");
    let backup_path = backup_container_dir(&source, &backups).unwrap();
    assert!(backup_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("000900000487F3B6_0000000000000000000000006B210A9C_"));
    assert_eq!(
        std::fs::read(backup_path.join("containers.index")).unwrap(),
        b"idx"
    );
    assert_eq!(
        std::fs::read(backup_path.join("SUB").join("blob")).unwrap(),
        b"data"
    );
    assert!(source.join("containers.index").exists()); // source untouched
}

#[test]
fn read_first_blob_picks_numeric_latest_seq_not_lexicographic() {
    // container.10 is the true latest but sorts BEFORE container.2 as a string,
    // so a lexicographic visit order would keep .2's stale blob.
    let temp = tempfile::tempdir().unwrap();
    let entry = create_container(temp.path(), "AAAA", b"seq1", "Data", "Level").unwrap();
    let blob_dir = temp.path().join(crate::gamepass::format::guid_file_name(
        &entry.container_uuid,
    ));
    write_file_list_at_seq(&blob_dir, 2, "Data", b"seq2-blob");
    write_file_list_at_seq(&blob_dir, 10, "Data", b"seq10-blob");

    let blob = read_first_blob(temp.path(), &entry).unwrap();
    assert_eq!(blob, Some((10, b"seq10-blob".to_vec())));
}

#[test]
fn backups_root_honors_env_override() {
    let _guard = ENV_GUARD.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let override_path = temp.path().join("custom-backups");
    std::env::set_var("PS_BACKUPS_ROOT", &override_path);
    let resolved = backups_root();
    std::env::remove_var("PS_BACKUPS_ROOT");
    assert_eq!(resolved, override_path);
}

#[test]
fn find_container_dir_honors_packages_root_env_override() {
    let _guard = ENV_GUARD.lock().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let wgs_leaf = temp
        .path()
        .join("SystemAppData")
        .join("wgs")
        .join("000900000487F3B6_0000000000000000000000006B210A9C");
    std::fs::create_dir_all(&wgs_leaf).unwrap();

    std::env::set_var("PS_GAMEPASS_PACKAGES_ROOT", temp.path());
    let resolved = find_container_dir();
    std::env::remove_var("PS_GAMEPASS_PACKAGES_ROOT");
    assert_eq!(resolved.unwrap(), wgs_leaf);
}

#[test]
fn clean_container_file_name_strips_slot_and_trailing_counter() {
    assert_eq!(
        clean_container_file_name("AAAA-Slot1-Players-0123"),
        "AAAA-Players-0123"
    );
    assert_eq!(clean_container_file_name("AAAA-Level-01"), "AAAA-Level");
    assert_eq!(
        clean_container_file_name("AAAA-Level-123"),
        "AAAA-Level-123"
    ); // 3 digits: no match
    assert_eq!(clean_container_file_name("AAAA-Level"), "AAAA-Level");
    assert_eq!(clean_container_file_name("AAAA-Slot-Level"), "AAAA-Level"); // zero digits still matches
}

#[test]
fn copy_container_renames_and_replaces_player_data() {
    let temp = tempfile::tempdir().unwrap();
    let source_entry =
        create_container(temp.path(), "OLDID", b"player-old", "Data", "Players-ABCD").unwrap();
    let copied = copy_container(
        &source_entry,
        temp.path(),
        temp.path(),
        "NEWID",
        "Players-ABCD",
        "Ignored World",
        Some(b"player-new"),
    )
    .unwrap();
    assert_eq!(copied.container_name, "NEWID-Players-ABCD");
    assert_ne!(copied.container_uuid, source_entry.container_uuid);
    assert_eq!(copied.size, b"player-new".len() as u64);
    let (_, blob) = read_first_blob(temp.path(), &copied).unwrap().unwrap();
    assert_eq!(blob, b"player-new");
    let (_, source_blob) = read_first_blob(temp.path(), &source_entry)
        .unwrap()
        .unwrap();
    assert_eq!(source_blob, b"player-old");
}

#[test]
fn cleanup_removes_orphaned_and_empty_container_dirs() {
    let temp = tempfile::tempdir().unwrap();
    let keep = create_container(temp.path(), "AAAA", b"data", "Data", "Level").unwrap();
    let orphan = create_container(temp.path(), "AAAA", b"ghost", "Data", "LevelMeta").unwrap();
    let empty_dir = temp.path().join("00000000000000000000000000000000");
    std::fs::create_dir_all(&empty_dir).unwrap();

    let mut index = crate::gamepass::format::ContainerIndex {
        flag1: 0,
        package_name: String::new(),
        mtime: crate::gamepass::format::Filetime(0),
        flag2: 0,
        index_uuid: String::new(),
        unknown: 0,
        containers: vec![keep.clone()], // orphan is on disk but NOT in the index
    };
    cleanup_container_dir(&mut index, temp.path()).unwrap();

    assert_eq!(index.containers.len(), 1);
    assert!(temp
        .path()
        .join(crate::gamepass::format::guid_file_name(
            &keep.container_uuid
        ))
        .exists());
    assert!(!temp
        .path()
        .join(crate::gamepass::format::guid_file_name(
            &orphan.container_uuid
        ))
        .exists());
    assert!(!empty_dir.exists());
}

#[test]
fn save_modified_gamepass_creates_new_containers_and_rewrites_index() {
    use crate::gamepass::PlayerSavBytes;
    let testdata = crate::gamepass::fixture::reference_saves_dir();
    let meta_bytes = std::fs::read(testdata.join("LevelMeta.sav")).unwrap();

    let temp = tempfile::tempdir().unwrap();
    let player_id = uuid::Uuid::new_v4();
    let player_hex = player_id.as_simple().to_string().to_uppercase();
    let save = crate::gamepass::fixture::SyntheticSave {
        save_id: "OLDID000OLDID000OLDID000OLDID000".to_string(),
        level_sav: b"OLD-LEVEL".to_vec(),
        level_meta: Some(meta_bytes),
        local_data: None,
        world_option: None,
        players: vec![crate::gamepass::fixture::SyntheticPlayer {
            id: player_id,
            sav: b"OLD-PLAYER".to_vec(),
            dps: None,
        }],
    };
    let container_dir = crate::gamepass::fixture::build_wgs_tree(temp.path(), &[save]).unwrap();

    let mut index =
        crate::gamepass::format::ContainerIndex::read_from_dir(&container_dir).unwrap();
    let originals =
        index.latest_save_containers("OLDID000OLDID000OLDID000OLDID000", &container_dir);
    let mut player_data = std::collections::HashMap::new();
    player_data.insert(
        player_id,
        PlayerSavBytes {
            sav: Some(b"NEW-PLAYER".to_vec()),
            dps: None,
        },
    );

    save_modified_gamepass(
        &mut index,
        &container_dir,
        "NEWID000NEWID000NEWID000NEWID000",
        b"NEW-LEVEL",
        &player_data,
        &originals,
        "Renamed World",
        None,
    )
    .unwrap();

    let reloaded =
        crate::gamepass::format::ContainerIndex::read_from_dir(&container_dir).unwrap();
    let new_latest =
        reloaded.latest_save_containers("NEWID000NEWID000NEWID000NEWID000", &container_dir);
    assert_eq!(new_latest.len(), 3); // Level, LevelMeta, player

    let (_, level_blob) = read_first_blob(&container_dir, new_latest.get("Level").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(level_blob, b"NEW-LEVEL");

    let (_, player_blob) = read_first_blob(
        &container_dir,
        new_latest.get(&format!("Players-{player_hex}")).unwrap(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(player_blob, b"NEW-PLAYER");

    let (_, meta_blob) = read_first_blob(&container_dir, new_latest.get("LevelMeta").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        crate::gamepass::scan::world_name_from_level_meta(&meta_blob).unwrap(),
        "Renamed World"
    );
    assert!(!reloaded
        .latest_save_containers("OLDID000OLDID000OLDID000OLDID000", &container_dir)
        .is_empty());
}

/// A uid swap moves the only `_dps.sav` to the other player: the giver's old `_dps`
/// container is stale, and the taker had none for the moved storage to be copied into.
#[test]
fn save_modified_gamepass_follows_dps_that_moved_between_players() {
    use crate::gamepass::PlayerSavBytes;
    let testdata = crate::gamepass::fixture::reference_saves_dir();
    let meta_bytes = std::fs::read(testdata.join("LevelMeta.sav")).unwrap();

    let temp = tempfile::tempdir().unwrap();
    let giver = uuid::Uuid::new_v4();
    let taker = uuid::Uuid::new_v4();
    let hex = |id: uuid::Uuid| id.as_simple().to_string().to_uppercase();
    let save = crate::gamepass::fixture::SyntheticSave {
        save_id: "OLDID000OLDID000OLDID000OLDID000".to_string(),
        level_sav: b"OLD-LEVEL".to_vec(),
        level_meta: Some(meta_bytes),
        local_data: None,
        world_option: None,
        players: vec![
            crate::gamepass::fixture::SyntheticPlayer {
                id: giver,
                sav: b"GIVER".to_vec(),
                dps: Some(b"OLD-DPS".to_vec()),
            },
            crate::gamepass::fixture::SyntheticPlayer {
                id: taker,
                sav: b"TAKER".to_vec(),
                dps: None,
            },
        ],
    };
    let container_dir = crate::gamepass::fixture::build_wgs_tree(temp.path(), &[save]).unwrap();

    let mut index =
        crate::gamepass::format::ContainerIndex::read_from_dir(&container_dir).unwrap();
    let originals = index.latest_save_containers("OLDID000OLDID000OLDID000OLDID000", &container_dir);
    let mut player_data = std::collections::HashMap::new();
    player_data.insert(
        giver,
        PlayerSavBytes {
            sav: Some(b"GIVER-NEW".to_vec()),
            dps: None,
        },
    );
    player_data.insert(
        taker,
        PlayerSavBytes {
            sav: Some(b"TAKER-NEW".to_vec()),
            dps: Some(b"MOVED-DPS".to_vec()),
        },
    );

    save_modified_gamepass(
        &mut index,
        &container_dir,
        "NEWID000NEWID000NEWID000NEWID000",
        b"NEW-LEVEL",
        &player_data,
        &originals,
        "World",
        None,
    )
    .unwrap();

    let reloaded =
        crate::gamepass::format::ContainerIndex::read_from_dir(&container_dir).unwrap();
    let new_latest = reloaded.latest_save_containers("NEWID000NEWID000NEWID000NEWID000", &container_dir);
    assert!(new_latest.get(&format!("Players-{}_dps", hex(giver))).is_none());
    let taker_dps = new_latest
        .get(&format!("Players-{}_dps", hex(taker)))
        .expect("the taker's moved dps gets a container");
    let (_, blob) = read_first_blob(&container_dir, taker_dps).unwrap().unwrap();
    assert_eq!(blob, b"MOVED-DPS");
}

#[test]
fn delete_save_containers_removes_all_and_reports_count() {
    let temp = tempfile::tempdir().unwrap();
    let player_id = uuid::Uuid::new_v4();
    let doomed = crate::gamepass::fixture::SyntheticSave {
        save_id: "DEAD0000DEAD0000DEAD0000DEAD0000".to_string(),
        level_sav: b"L".to_vec(),
        level_meta: Some(b"M".to_vec()),
        local_data: None,
        world_option: None,
        players: vec![crate::gamepass::fixture::SyntheticPlayer {
            id: player_id,
            sav: b"P".to_vec(),
            dps: Some(b"D".to_vec()),
        }],
    };
    let survivor = crate::gamepass::fixture::SyntheticSave {
        save_id: "A11FE000A11FE000A11FE000A11FE000".to_string(),
        level_sav: b"L2".to_vec(),
        level_meta: Some(b"M2".to_vec()),
        local_data: None,
        world_option: None,
        players: vec![],
    };
    let container_dir =
        crate::gamepass::fixture::build_wgs_tree(temp.path(), &[doomed, survivor]).unwrap();
    let backups = temp.path().join("backups");

    let removed =
        delete_save_containers(&container_dir, "DEAD0000DEAD0000DEAD0000DEAD0000", &backups)
            .unwrap();
    assert_eq!(removed, 4);

    let index = crate::gamepass::format::ContainerIndex::read_from_dir(&container_dir).unwrap();
    assert_eq!(index.containers.len(), 2); // survivor's Level + LevelMeta
    assert!(index
        .containers
        .iter()
        .all(|entry| entry.container_name.starts_with("A11FE000")));
    assert!(backups.read_dir().unwrap().next().is_some()); // backup was taken

    let removed =
        delete_save_containers(&container_dir, "0000000000000000000000000000BEEF", &backups)
            .unwrap();
    assert_eq!(removed, 0);
}

#[test]
fn save_modified_gamepass_substitutes_world_option_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let save_id = "0123456789ABCDEF0123456789ABCDEF";
    let synthetic = crate::gamepass::fixture::SyntheticSave {
        save_id: save_id.to_string(),
        level_sav: b"LEVEL".to_vec(),
        // None, not fake bytes: a LevelMeta container is rewritten via a real GVAS
        // parse (set_world_name_in_level_meta) that fake bytes can't survive.
        level_meta: None,
        local_data: None,
        world_option: Some(b"OLD_WORLD_OPTION".to_vec()),
        players: vec![],
    };
    let container_dir =
        crate::gamepass::fixture::build_wgs_tree(temp.path(), &[synthetic]).unwrap();
    let mut index = ContainerIndex::read_from_dir(&container_dir).unwrap();
    let originals = index.latest_save_containers(save_id, &container_dir);

    save_modified_gamepass(
        &mut index,
        &container_dir,
        save_id,
        b"NEW_LEVEL",
        &HashMap::new(),
        &originals,
        "MyWorld",
        Some(b"NEW_WORLD_OPTION"),
    )
    .unwrap();

    let latest = index.latest_save_containers(save_id, &container_dir);
    let entry = latest.get("WorldOption").unwrap();
    let (_seq, blob) = read_first_blob(&container_dir, entry).unwrap().unwrap();
    assert_eq!(blob, b"NEW_WORLD_OPTION");
}

/// Regression: a real Game Pass index lists containers Xbox keeps only in the
/// cloud. `copy_container` reads their blob dir unconditionally, so one of these
/// in the original set made every save of that world fail with an OS "path not
/// found" rather than writing the containers that do exist.
#[test]
fn save_modified_gamepass_skips_a_container_with_no_local_blob_dir() {
    let temp = tempfile::tempdir().unwrap();
    let save_id = "0123456789ABCDEF0123456789ABCDEF";
    let synthetic = crate::gamepass::fixture::SyntheticSave {
        save_id: save_id.to_string(),
        level_sav: b"LEVEL".to_vec(),
        level_meta: None,
        local_data: None,
        world_option: None,
        players: vec![],
    };
    let container_dir =
        crate::gamepass::fixture::build_wgs_tree(temp.path(), &[synthetic]).unwrap();
    let mut index = ContainerIndex::read_from_dir(&container_dir).unwrap();

    let mut originals = index.latest_save_containers(save_id, &container_dir);
    originals.insert(
        "WorldOption".to_string(),
        ContainerEntry {
            container_name: format!("{save_id}-WorldOption"),
            cloud_id: String::new(),
            seq: 4,
            flag: 5,
            container_uuid: uuid::Uuid::new_v4(), // never written to disk
            mtime: Filetime::now(),
            size: 4498,
        },
    );

    save_modified_gamepass(
        &mut index,
        &container_dir,
        save_id,
        b"NEW_LEVEL",
        &HashMap::new(),
        &originals,
        "MyWorld",
        None,
    )
    .unwrap();

    let latest = index.latest_save_containers(save_id, &container_dir);
    let (_seq, level) = read_first_blob(&container_dir, latest.get("Level").unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(level, b"NEW_LEVEL");
}

#[test]
fn save_modified_gamepass_passes_world_option_through_when_not_modified() {
    let temp = tempfile::tempdir().unwrap();
    let save_id = "0123456789ABCDEF0123456789ABCDEF";
    let synthetic = crate::gamepass::fixture::SyntheticSave {
        save_id: save_id.to_string(),
        level_sav: b"LEVEL".to_vec(),
        // Fake LevelMeta bytes can't survive save_modified_gamepass's real GVAS rewrite.
        level_meta: None,
        local_data: None,
        world_option: Some(b"ORIGINAL".to_vec()),
        players: vec![],
    };
    let container_dir =
        crate::gamepass::fixture::build_wgs_tree(temp.path(), &[synthetic]).unwrap();
    let mut index = ContainerIndex::read_from_dir(&container_dir).unwrap();
    let originals = index.latest_save_containers(save_id, &container_dir);

    save_modified_gamepass(
        &mut index,
        &container_dir,
        save_id,
        b"NEW_LEVEL",
        &HashMap::new(),
        &originals,
        "MyWorld",
        None,
    )
    .unwrap();

    let latest = index.latest_save_containers(save_id, &container_dir);
    let entry = latest.get("WorldOption").unwrap();
    let (_seq, blob) = read_first_blob(&container_dir, entry).unwrap().unwrap();
    assert_eq!(
        blob, b"ORIGINAL",
        "an unmodified WorldOption must survive untouched"
    );
}

#[test]
fn delete_player_containers_removes_sav_and_dps_only() {
    let temp = tempfile::tempdir().unwrap();
    let victim = uuid::Uuid::new_v4();
    let bystander = uuid::Uuid::new_v4();
    let save = crate::gamepass::fixture::SyntheticSave {
        save_id: "CAFE0000CAFE0000CAFE0000CAFE0000".to_string(),
        level_sav: b"L".to_vec(),
        level_meta: Some(b"M".to_vec()),
        local_data: None,
        world_option: None,
        players: vec![
            crate::gamepass::fixture::SyntheticPlayer {
                id: victim,
                sav: b"P1".to_vec(),
                dps: Some(b"D1".to_vec()),
            },
            crate::gamepass::fixture::SyntheticPlayer {
                id: bystander,
                sav: b"P2".to_vec(),
                dps: None,
            },
        ],
    };
    let container_dir = crate::gamepass::fixture::build_wgs_tree(temp.path(), &[save]).unwrap();
    let backups = temp.path().join("backups");

    let victim_hex = victim.as_simple().to_string().to_uppercase();
    let removed = delete_player_containers(
        &container_dir,
        "CAFE0000CAFE0000CAFE0000CAFE0000",
        &victim_hex,
        &backups,
    )
    .unwrap();
    assert_eq!(removed, 2); // sav + dps

    let index = crate::gamepass::format::ContainerIndex::read_from_dir(&container_dir).unwrap();
    assert_eq!(index.containers.len(), 3); // Level, LevelMeta, bystander
    assert!(!index
        .containers
        .iter()
        .any(|entry| entry.container_name.contains(&victim_hex)));
}
