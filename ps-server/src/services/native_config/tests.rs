use super::*;

fn native_record(install_path: &str) -> ps_db::servers::ServerRecord {
    let mut record = crate::services::docker::test_support::docker_record();
    record.server_type = "native".to_string();
    record.install_path = install_path.to_string();
    record.server_name = "My Native Server".to_string();
    record.server_description = "A server".to_string();
    record.admin_password = "hunter2".to_string();
    record.server_password = "guest".to_string();
    record.max_players = 24;
    record.game_port = 8311;
    record.rest_api_port = 8312;
    record.env_vars = serde_json::Map::new();
    record
}

#[test]
fn path_helpers_follow_the_dedicated_server_layout() {
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        saves_path("/srv/pal"),
        format!("/srv/pal{sep}Pal{sep}Saved")
    );
    assert_eq!(
        mods_path("/srv/pal"),
        format!("/srv/pal{sep}Pal{sep}Binaries{sep}Win64{sep}ue4ss{sep}Mods")
    );
    assert_eq!(
        logicmods_path("/srv/pal"),
        format!("/srv/pal{sep}Pal{sep}Content{sep}Paks{sep}LogicMods")
    );
    assert_eq!(
        nativemods_path("/srv/pal"),
        format!("/srv/pal{sep}Pal{sep}Binaries{sep}Win64{sep}NativeMods")
    );
}

#[test]
fn mods_path_for_import_prefers_the_legacy_mods_folder_when_only_it_exists() {
    let dir = tempfile::tempdir().unwrap();
    let install = dir.path().to_string_lossy().into_owned();
    std::fs::create_dir_all(dir.path().join("Pal/Binaries/Win64/Mods")).unwrap();

    let path = mods_path_for_import(&install);

    assert_eq!(
        std::path::Path::new(&path),
        dir.path().join("Pal/Binaries/Win64/Mods")
    );
}

#[test]
fn mods_path_for_import_prefers_ue4ss_mods_when_both_exist() {
    let dir = tempfile::tempdir().unwrap();
    let install = dir.path().to_string_lossy().into_owned();
    std::fs::create_dir_all(dir.path().join("Pal/Binaries/Win64/Mods")).unwrap();
    std::fs::create_dir_all(dir.path().join("Pal/Binaries/Win64/ue4ss/Mods")).unwrap();

    let path = mods_path_for_import(&install);

    assert_eq!(
        std::path::Path::new(&path),
        dir.path().join("Pal/Binaries/Win64/ue4ss/Mods")
    );
}

#[test]
fn mods_path_for_import_defaults_to_ue4ss_mods_when_neither_exists() {
    let dir = tempfile::tempdir().unwrap();
    let install = dir.path().to_string_lossy().into_owned();

    let path = mods_path_for_import(&install);

    assert_eq!(
        std::path::Path::new(&path),
        dir.path().join("Pal/Binaries/Win64/ue4ss/Mods")
    );
}

#[test]
fn paks_path_points_at_the_tilde_mods_directory() {
    let path = paks_path("D:/Palworld Server");
    assert!(path.ends_with("~mods"), "{path}");
    assert!(path.contains("Paks"), "{path}");
}

#[test]
fn env_to_ini_key_maps_known_keys_and_rejects_unknown() {
    assert_eq!(env_to_ini_key("EXP_RATE"), Some("ExpRate"));
    assert_eq!(env_to_ini_key("SERVER_NAME"), Some("ServerName"));
    assert_eq!(
        env_to_ini_key("CROSSPLAY_PLATFORMS"),
        Some("CrossplayPlatforms")
    );
    assert_eq!(env_to_ini_key("TOTALLY_UNKNOWN"), None);
    assert!(is_docker_only_key("UPDATE_ON_BOOT"));
    assert!(!is_docker_only_key("EXP_RATE"));
}

#[test]
fn format_ini_value_quotes_strings_and_normalizes_bools() {
    assert_eq!(format_ini_value("ServerName", "My Server"), "\"My Server\"");
    assert_eq!(format_ini_value("ServerName", "\"Already\""), "\"Already\"");
    assert_eq!(format_ini_value("bIsPvP", "true"), "True");
    assert_eq!(format_ini_value("bIsPvP", "0"), "False");
    assert_eq!(format_ini_value("ExpRate", "2.5"), "2.5");
    assert_eq!(
        format_ini_value("CrossplayPlatforms", "(Steam,Xbox)"),
        "(Steam,Xbox)"
    );
}

/// `CrossplayPlatforms=(...)` closes a paren mid-list, so scanning for the
/// first `)` truncates every setting declared after it — they then vanish
/// from the file the next time it is rewritten.
#[test]
fn parse_option_settings_ini_reads_past_nested_parens() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("PalWorldSettings.ini");
    std::fs::write(
        &path,
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(ExpRate=1.000000,\
             CrossplayPlatforms=(Steam,Xbox,PS5,Mac),ServerDescription=\"a) b\",\
             bEnableVoiceChat=True,DenyTechnologyList=)\n",
    )
    .unwrap();
    let pairs = parse_option_settings_ini(&path).unwrap();
    assert_eq!(
        pairs,
        vec![
            ("ExpRate".to_string(), "1.000000".to_string()),
            (
                "CrossplayPlatforms".to_string(),
                "(Steam,Xbox,PS5,Mac)".to_string()
            ),
            ("ServerDescription".to_string(), "\"a) b\"".to_string()),
            ("bEnableVoiceChat".to_string(), "True".to_string()),
            ("DenyTechnologyList".to_string(), String::new()),
        ]
    );
}

/// The shipped defaults are the source of truth for how many settings the
/// running build understands; parsing must not silently lose a chunk of them.
#[test]
fn parse_option_settings_ini_reads_every_shipped_default_key() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("DefaultPalWorldSettings.ini");
    let keys: Vec<String> = (0..40).map(|index| format!("Key{index}=0")).collect();
    std::fs::write(
        &path,
        format!(
            "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(CrossplayPlatforms=(Steam,Xbox),{})\n",
            keys.join(",")
        ),
    )
    .unwrap();
    assert_eq!(parse_option_settings_ini(&path).unwrap().len(), 41);
}

/// The fallback defaults are the inventory of settings PalStudio claims to know,
/// so every one of them has to be reachable from the settings UI.
#[test]
fn every_default_setting_has_an_env_mapping() {
    let unmapped: Vec<String> = hardcoded_defaults()
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| ini_to_env_key(key).is_none())
        .collect();
    assert!(
        unmapped.is_empty(),
        "settings with no env key: {unmapped:?}"
    );
}

/// Settings added since Palworld v1.0 — voice chat, the auto-transfer of an
/// inactive guild master, building name display, and friends.
#[test]
fn v1_settings_are_mapped_and_written() {
    let expected = [
        ("ENABLE_VOICE_CHAT", "bEnableVoiceChat", "true", "True"),
        (
            "VOICE_CHAT_MAX_VOLUME_DISTANCE",
            "VoiceChatMaxVolumeDistance",
            "3000.000000",
            "3000.000000",
        ),
        (
            "VOICE_CHAT_ZERO_VOLUME_DISTANCE",
            "VoiceChatZeroVolumeDistance",
            "15000.000000",
            "15000.000000",
        ),
        (
            "MONSTER_FARM_ACTION_SPEED_RATE",
            "MonsterFarmActionSpeedRate",
            "2.000000",
            "2.000000",
        ),
        (
            "ALLOW_ENEMY_CAMP_SPAWN_NEAR_BASE_CAMP",
            "bAllowEnemyCampSpawnNearBaseCamp",
            "false",
            "False",
        ),
        (
            "DENY_TECHNOLOGY_LIST",
            "DenyTechnologyList",
            "Ride_Direhowl",
            "(\"Ride_Direhowl\")",
        ),
        (
            "PHYSICS_ACTIVE_DROP_ITEM_MAX_NUM",
            "PhysicsActiveDropItemMaxNum",
            "-1",
            "-1",
        ),
        (
            "AUTO_TRANSFER_MASTER_CHECK_INTERVAL_SECONDS",
            "AutoTransferMasterCheckIntervalSeconds",
            "3600.000000",
            "3600.000000",
        ),
        (
            "AUTO_TRANSFER_MASTER_THRESHOLD_DAYS",
            "AutoTransferMasterThresholdDays",
            "14",
            "14",
        ),
        ("MAX_GUILDS_PER_FRAME", "MaxGuildsPerFrame", "10", "10"),
        (
            "ENABLE_BUILDING_PLAYER_UID_DISPLAY",
            "bEnableBuildingPlayerUIdDisplay",
            "true",
            "True",
        ),
        (
            "BUILDING_NAME_DISPLAY_CACHE_TTL_SECONDS",
            "BuildingNameDisplayCacheTTLSeconds",
            "60",
            "60",
        ),
        (
            "PLAYER_DATA_PAL_STORAGE_UPDATE_CHECK_TICK_INTERVAL",
            "PlayerDataPalStorageUpdateCheckTickInterval",
            "1.000000",
            "1.000000",
        ),
    ];

    let scratch = tempfile::tempdir().unwrap();
    let install = scratch.path().to_string_lossy().to_string();
    let mut record = native_record(&install);
    for (env_key, ini_key, env_value, _) in expected {
        assert_eq!(env_to_ini_key(env_key), Some(ini_key), "{env_key}");
        record
            .env_vars
            .insert(env_key.to_string(), serde_json::json!(env_value));
    }

    let content = build_palworld_settings_content(&record);
    for (_, ini_key, _, ini_value) in expected {
        assert!(
            content.contains(&format!("{ini_key}={ini_value}")),
            "missing {ini_key}={ini_value} in {content}"
        );
    }
    // DenyTechnologyList is a bare comma list, never a quoted string.
    assert!(!content.contains("DenyTechnologyList=\""));
}

/// The game reads DenyTechnologyList as a parenthesised list of quoted ids
/// and silently ignores any other shape, so a plain comma list typed into
/// the settings field has to be reshaped on the way out.
#[test]
fn deny_technology_list_is_written_as_a_quoted_tuple() {
    assert_eq!(
        format_ini_value("DenyTechnologyList", "PALBOX,RepairBench"),
        "(\"PALBOX\",\"RepairBench\")"
    );
    assert_eq!(
        format_ini_value("DenyTechnologyList", " PALBOX , RepairBench , "),
        "(\"PALBOX\",\"RepairBench\")"
    );
    // Already-normalised input is left alone, so the value is idempotent.
    assert_eq!(
        format_ini_value("DenyTechnologyList", "(\"PALBOX\",\"RepairBench\")"),
        "(\"PALBOX\",\"RepairBench\")"
    );
    assert_eq!(format_ini_value("DenyTechnologyList", ""), "");
}

#[test]
fn deny_technology_list_reads_back_as_a_plain_comma_list() {
    assert_eq!(
        ini_value_to_env("DenyTechnologyList", "(\"PALBOX\", \"RepairBench\")"),
        "PALBOX,RepairBench"
    );
    assert_eq!(ini_value_to_env("DenyTechnologyList", ""), "");
}

/// An empty value normally means "leave the ini alone", but for the deny
/// list that would make a blocked technology impossible to unblock again.
#[test]
fn clearing_deny_technology_list_unblocks_the_technologies() {
    let scratch = tempfile::tempdir().unwrap();
    let install = scratch.path().to_string_lossy().to_string();
    let cfg = config_dir(&install);
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("PalWorldSettings.ini"),
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(ExpRate=1.000000,\
             DenyTechnologyList=(\"PALBOX\"))\n",
    )
    .unwrap();
    let mut record = native_record(&install);
    record
        .env_vars
        .insert("DENY_TECHNOLOGY_LIST".to_string(), serde_json::json!(""));
    let content = build_palworld_settings_content(&record);
    assert!(
        content.contains("DenyTechnologyList=,") || content.ends_with("DenyTechnologyList=)\n")
    );
    assert!(!content.contains("PALBOX"));
}

/// PalStudio 1.3.3 and earlier truncated the list at the first `)`, so every ini
/// they wrote back ends up with `CrossplayPlatforms=(` never closed and the
/// real terminator doubling as its closer. Every setting after it has to
/// still be readable, or importing such a server yields nothing but defaults.
#[test]
fn parse_option_settings_ini_recovers_from_an_unclosed_tuple() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("PalWorldSettings.ini");
    std::fs::write(
        &path,
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(ExpRate=1.000000,\
             CrossplayPlatforms=(Steam,Xbox,PS5,Mac,ServerName=\"Briar Feetpics\",\
             ServerPlayerMaxNum=4,PublicPort=8211)\n",
    )
    .unwrap();
    let pairs = parse_option_settings_ini(&path).unwrap();
    assert_eq!(
        pairs,
        vec![
            ("ExpRate".to_string(), "1.000000".to_string()),
            (
                "CrossplayPlatforms".to_string(),
                "(Steam,Xbox,PS5,Mac)".to_string()
            ),
            ("ServerName".to_string(), "\"Briar Feetpics\"".to_string()),
            ("ServerPlayerMaxNum".to_string(), "4".to_string()),
            ("PublicPort".to_string(), "8211".to_string()),
        ]
    );
}

/// The end of the reported 1.4.0 import regression: a server whose ini PalStudio
/// itself mangled came in with a blank name and stock player count.
#[test]
fn import_reads_an_ini_written_by_an_older_ps() {
    let scratch = tempfile::tempdir().unwrap();
    let install = scratch.path().to_string_lossy().to_string();
    let cfg = config_dir(&install);
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("PalWorldSettings.ini"),
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(ExpRate=2.000000,\
             CrossplayPlatforms=(Steam,Xbox,PS5,Mac,ServerName=\"Briar Feetpics\",\
             ServerDescription=\"Feet first\",ServerPlayerMaxNum=4,PublicPort=8211,\
             RESTAPIPort=8212)\n",
    )
    .unwrap();
    let parsed = parse_server_config_from_ini(&install);
    assert_eq!(parsed.server_name, "Briar Feetpics");
    assert_eq!(parsed.server_description, "Feet first");
    assert_eq!(parsed.max_players, 4);
    assert_eq!(parsed.game_port, 8211);
    assert_eq!(parsed.rest_api_port, 8212);
    assert_eq!(parsed.env_vars["EXP_RATE"], "2.000000");
    assert_eq!(
        parsed.env_vars["CROSSPLAY_PLATFORMS"],
        "(Steam,Xbox,PS5,Mac)"
    );
}

/// Reading a mangled ini has to heal it, or the next write hands the game
/// back the same list it cannot parse either.
#[test]
fn build_content_closes_a_tuple_an_older_ps_left_open() {
    let scratch = tempfile::tempdir().unwrap();
    let install = scratch.path().to_string_lossy().to_string();
    let cfg = config_dir(&install);
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("PalWorldSettings.ini"),
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(ExpRate=1.000000,\
             CrossplayPlatforms=(Steam,Xbox,PS5,Mac,MyCustomKey=42)\n",
    )
    .unwrap();
    let content = build_palworld_settings_content(&native_record(&install));
    assert!(
        content.contains("CrossplayPlatforms=(Steam,Xbox,PS5,Mac),"),
        "tuple left open in {content}"
    );
    assert!(content.contains("MyCustomKey=42"));
    assert!(content.contains("ServerName=\"My Native Server\""));
}

#[test]
fn split_option_settings_recovers_at_the_next_key_when_a_tuple_is_open() {
    assert_eq!(
        split_option_settings("A=1,CrossplayPlatforms=(Steam,Xbox,B=\"x, y\",C=2"),
        vec!["A=1", "CrossplayPlatforms=(Steam,Xbox", "B=\"x, y\"", "C=2"]
    );
}

#[test]
fn split_option_settings_respects_quotes_and_parens() {
    let split =
        split_option_settings("A=1,B=\"x, y\",CrossplayPlatforms=(Steam,Xbox,PS5,Mac),C=2");
    assert_eq!(
        split,
        vec![
            "A=1",
            "B=\"x, y\"",
            "CrossplayPlatforms=(Steam,Xbox,PS5,Mac)",
            "C=2"
        ]
    );
}

#[test]
fn build_content_uses_default_ini_when_present_and_applies_overrides() {
    let scratch = tempfile::tempdir().unwrap();
    let install = scratch.path().to_string_lossy().to_string();
    std::fs::write(
        scratch.path().join("DefaultPalWorldSettings.ini"),
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(Difficulty=None,ExpRate=1.000000,ServerName=\"Default Palworld Server\")\n",
    )
    .unwrap();
    let mut record = native_record(&install);
    record
        .env_vars
        .insert("EXP_RATE".to_string(), serde_json::json!("3.0"));
    record
        .env_vars
        .insert("UPDATE_ON_BOOT".to_string(), serde_json::json!("true")); // docker-only, skipped
    let content = build_palworld_settings_content(&record);
    assert!(content.starts_with("[/Script/Pal.PalGameWorldSettings]\nOptionSettings=("));
    assert!(content.contains("ExpRate=3.0"));
    assert!(content.contains("ServerName=\"My Native Server\""));
    assert!(content.contains("ServerDescription=\"A server\""));
    assert!(content.contains("AdminPassword=\"hunter2\""));
    assert!(content.contains("ServerPlayerMaxNum=24"));
    assert!(content.contains("PublicPort=8311"));
    assert!(content.contains("RESTAPIEnabled=True"));
    assert!(content.contains("RESTAPIPort=8312"));
    assert!(content.contains("ServerPassword=\"guest\""));
    assert!(!content.contains("UpdateOnBoot"));
}

#[test]
fn build_content_preserves_unknown_keys_from_active_ini() {
    let scratch = tempfile::tempdir().unwrap();
    let install = scratch.path().to_string_lossy().to_string();
    let cfg = config_dir(&install);
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("PalWorldSettings.ini"),
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(ServerName=\"Old\",ExpRate=1.000000,MyCustomKey=42)\n",
    )
    .unwrap();

    let record = native_record(&install);
    let content = build_palworld_settings_content(&record);
    assert!(content.contains("MyCustomKey=42"));
    assert!(content.contains("ServerName=\"My Native Server\""));
}

#[test]
fn build_content_falls_back_to_hardcoded_defaults() {
    let scratch = tempfile::tempdir().unwrap();
    let mut record = native_record(&scratch.path().to_string_lossy());
    record.server_password = String::new();
    let content = build_palworld_settings_content(&record);
    assert!(content.contains("Difficulty=None"));
    assert!(content.contains("BanListURL=\"https://b.palworldgame.com/api/banlist.txt\""));
    assert!(content.contains("CrossplayPlatforms=(Steam,Xbox,PS5,Mac)"));
    assert!(content.contains("ServerPassword=\"\""));
}

#[test]
fn ini_to_env_key_inverts_known_keys() {
    assert_eq!(ini_to_env_key("ExpRate"), Some("EXP_RATE"));
    assert_eq!(ini_to_env_key("ServerName"), Some("SERVER_NAME"));
    assert_eq!(ini_to_env_key("TotallyUnknown"), None);
}

#[test]
fn parse_server_config_reads_explicit_fields_ports_and_env() {
    let scratch = tempfile::tempdir().unwrap();
    let install = scratch.path().to_string_lossy().to_string();
    let cfg = config_dir(&install);
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("PalWorldSettings.ini"),
        "[/Script/Pal.PalGameWorldSettings]\nOptionSettings=(ServerName=\"My Imported\",ServerDescription=\"Desc\",AdminPassword=\"pw\",ServerPassword=\"guest\",ServerPlayerMaxNum=24,PublicPort=9911,RESTAPIPort=9912,ExpRate=3.000000,bIsPvP=True,MyCustomKey=42)\n",
    )
    .unwrap();

    let parsed = parse_server_config_from_ini(&install);
    assert_eq!(parsed.server_name, "My Imported");
    assert_eq!(parsed.server_description, "Desc");
    assert_eq!(parsed.admin_password, "pw");
    assert_eq!(parsed.server_password, "guest");
    assert_eq!(parsed.max_players, 24);
    assert_eq!(parsed.game_port, 9911);
    assert_eq!(parsed.rest_api_port, 9912);
    // known keys reverse-mapped and normalized (quotes stripped, bools lowercased)
    assert_eq!(parsed.env_vars.get("EXP_RATE").unwrap(), "3.000000");
    assert_eq!(parsed.env_vars.get("IS_PVP").unwrap(), "true");
    assert!(!parsed.env_vars.values().any(|v| v == "42"));
}

#[test]
fn parse_server_config_uses_defaults_when_ini_missing() {
    let scratch = tempfile::tempdir().unwrap();
    let parsed = parse_server_config_from_ini(&scratch.path().to_string_lossy());
    assert_eq!(parsed.game_port, 8211);
    assert_eq!(parsed.rest_api_port, 8212);
    assert_eq!(parsed.max_players, 16);
    assert!(parsed.server_name.is_empty());
}

#[test]
fn write_palworld_settings_creates_config_file() {
    let scratch = tempfile::tempdir().unwrap();
    let record = native_record(&scratch.path().to_string_lossy());
    write_palworld_settings(&record).unwrap();
    let ini_path = scratch
        .path()
        .join("Pal")
        .join("Saved")
        .join("Config")
        .join("WindowsServer")
        .join("PalWorldSettings.ini");
    let contents = std::fs::read_to_string(ini_path).unwrap();
    assert!(contents.ends_with(")\n"));
}
