use super::*;

#[test]
fn server_wire_json_carries_paks_path() {
    let record = crate::services::docker::test_support::docker_record();
    assert_eq!(server_to_wire_json(&record)["paks_path"], "/srv/alpha/paks");
}

#[test]
fn public_projection_carries_no_secrets_or_paths() {
    let mut env_vars = serde_json::Map::new();
    env_vars.insert(
        "SECRET_KEY".to_string(),
        serde_json::Value::String("secret_value".to_string()),
    );

    let record = ServerRecord {
        id: 42,
        name: "test-server".to_string(),
        container_name: "test-container".to_string(),
        image_name: "test-image".to_string(),
        server_type: "docker".to_string(),
        game_port: 8211,
        query_port: 27015,
        rest_api_port: 8212,
        data_volume_name: "test-volume".to_string(),
        saves_path: "C:/Users/serveradmin/Saved/SaveGames".to_string(),
        mods_path: "C:/srv/mods".to_string(),
        logicmods_path: "C:/srv/logicmods".to_string(),
        nativemods_path: "C:/srv/nativemods".to_string(),
        paks_path: "C:/srv/paks".to_string(),
        install_path: "C:/srv".to_string(),
        steamcmd_path: "/usr/steamcmd".to_string(),
        pid: Some(1234),
        launch_args: "-arg1 -arg2".to_string(),
        workshop_dir: "/workshop".to_string(),
        server_name: "My Server".to_string(),
        server_description: "Test server".to_string(),
        server_password: "hunter2".to_string(),
        admin_password: "hunter2".to_string(),
        max_players: 32,
        env_vars,
        pending_relocation: None,
        created_at: "2026-01-01T00:00:00Z".to_string(),
        updated_at: "2026-01-02T00:00:00Z".to_string(),
    };

    let v = server_public_wire_json(&record);
    let s = v.to_string();

    for banned in &[
        "admin_password",
        "server_password",
        "hunter2",
        "install_path",
        "C:/srv",
        "C:/Users",
        "serveradmin",
        "env_vars",
        "launch_args",
        "pid",
        "steamcmd",
        "workshop",
        "saves_path",
        "mods_path",
        "logicmods_path",
        "nativemods_path",
        "SECRET_KEY",
        "secret_value",
    ] {
        assert!(!s.contains(banned), "leaked: {}", banned);
    }

    assert!(v.get("name").is_some());
    assert!(v.get("server_type").is_some());
    assert!(v.get("server_name").is_some());
    assert_eq!(v["id"], 42);
    assert_eq!(v["max_players"], 32);
}
