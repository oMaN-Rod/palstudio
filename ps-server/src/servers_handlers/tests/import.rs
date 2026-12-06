use super::*;

use crate::servers_handlers::import::reassign_import_ports;

fn write_importable_install(root: &std::path::Path, option_settings: &str) -> String {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(root.join("PalServer.exe"), b"x").unwrap();
    let cfg = root
        .join("Pal")
        .join("Saved")
        .join("Config")
        .join("WindowsServer");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("PalWorldSettings.ini"),
        format!("[/Script/Pal.PalGameWorldSettings]\nOptionSettings=({option_settings})\n"),
    )
    .unwrap();
    root.to_string_lossy().into_owned()
}

#[tokio::test]
async fn import_server_inserts_native_row_non_destructively() {
    let mut env = TestEnv::new().await;
    let install_dir = env._scratch.path().join("MyServer");
    let install = write_importable_install(
        &install_dir,
        "ServerName=\"Imported\",PublicPort=9911,RESTAPIPort=9912,ServerPlayerMaxNum=20,ExpRate=2.000000,MyCustomKey=42",
    );

    let data = ImportServerData {
        install_path: install.clone(),
        name: String::new(),
        query_port: None,
        launch_args: None,
        workshop_dir: Some(String::new()),
    };
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_import_server(&services, data, &mut ctx)
        .await
        .unwrap();

    let messages = env.drain();
    let imported = messages
        .iter()
        .find(|m| m["type"] == "import_server")
        .expect("import_server frame");
    let d = &imported["data"];
    assert_eq!(d["server_type"], "native");
    assert_eq!(d["name"], "Imported");
    assert_eq!(d["server_name"], "Imported");
    assert_eq!(d["game_port"], 9911);
    assert_eq!(d["rest_api_port"], 9912);
    assert_eq!(d["max_players"], 20);
    assert!(d["pid"].is_null());
    assert_eq!(d["env_vars"]["EXP_RATE"], "2.000000");
    assert_eq!(d["notifications"], serde_json::json!([]));

    // Non-destructive: we did not rewrite the ini (custom key + original port intact).
    let ini = std::fs::read_to_string(
        install_dir
            .join("Pal")
            .join("Saved")
            .join("Config")
            .join("WindowsServer")
            .join("PalWorldSettings.ini"),
    )
    .unwrap();
    assert!(ini.contains("MyCustomKey=42"));
    assert!(ini.contains("PublicPort=9911"));

    let listed = ps_db::servers::list_servers(&*env.app.driver)
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].server_type, "native");
    assert!(listed[0].pid.is_none());
}

#[tokio::test]
async fn import_server_missing_exe_errors() {
    let mut env = TestEnv::new().await;
    let empty = env._scratch.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let data = ImportServerData {
        install_path: empty.to_string_lossy().into_owned(),
        name: String::new(),
        query_port: None,
        launch_args: None,
        workshop_dir: Some(String::new()),
    };
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_import_server(&services, data, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "error");
    assert_eq!(
        messages[0]["data"]["message"],
        "PalServer.exe not found in the selected folder"
    );
}

#[tokio::test]
async fn import_server_duplicate_install_path_errors() {
    let mut env = TestEnv::new().await;
    let install_dir = env._scratch.path().join("Dup");
    let install = write_importable_install(
        &install_dir,
        "ServerName=\"Dup\",PublicPort=9921,RESTAPIPort=9922",
    );
    let mut existing = docker_new_server("dup");
    existing.server_type = "native".to_string();
    existing.install_path = install.clone();
    ps_db::servers::create_server(&*env.app.driver, existing)
        .await
        .unwrap();

    let data = ImportServerData {
        install_path: install.clone(),
        name: String::new(),
        query_port: None,
        launch_args: None,
        workshop_dir: Some(String::new()),
    };
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_import_server(&services, data, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "error");
    assert_eq!(
        messages[0]["data"]["message"],
        "This server is already registered"
    );
}

#[tokio::test]
async fn import_reassigns_conflicting_ports_and_leaves_ini_untouched() {
    let mut env = TestEnv::new().await;
    let mut occupant = docker_new_server("occupant");
    occupant.game_port = 9911;
    occupant.query_port = 27015;
    occupant.rest_api_port = 9912;
    ps_db::servers::create_server(&*env.app.driver, occupant)
        .await
        .unwrap();

    let install_dir = env._scratch.path().join("Conflict");
    let install = write_importable_install(
        &install_dir,
        "ServerName=\"Conflict\",PublicPort=9911,RESTAPIPort=9912,MyCustomKey=7",
    );
    let data = ImportServerData {
        install_path: install.clone(),
        name: String::new(),
        query_port: Some(27015), // also conflicts with occupant's query port
        launch_args: None,
        workshop_dir: Some(String::new()),
    };
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_import_server(&services, data, &mut ctx)
        .await
        .unwrap();

    let messages = env.drain();
    let d = &messages
        .iter()
        .find(|m| m["type"] == "import_server")
        .unwrap()["data"];
    assert_ne!(d["game_port"], 9911);
    assert_ne!(d["rest_api_port"], 9912);
    assert_ne!(d["query_port"], 27015);
    let notes = d["notifications"].as_array().unwrap();
    assert_eq!(notes.len(), 3);

    // The ini on disk still holds the ORIGINAL ports (import wrote nothing).
    let ini = std::fs::read_to_string(
        install_dir
            .join("Pal")
            .join("Saved")
            .join("Config")
            .join("WindowsServer")
            .join("PalWorldSettings.ini"),
    )
    .unwrap();
    assert!(ini.contains("PublicPort=9911"));
    assert!(ini.contains("MyCustomKey=7"));
}

#[tokio::test]
async fn import_resolves_select_sentinel_via_folder_dialog() {
    let scratch = tempfile::tempdir().unwrap();
    let install_dir = scratch.path().join("Picked");
    let install = write_importable_install(
        &install_dir,
        "ServerName=\"Picked\",PublicPort=9931,RESTAPIPort=9932",
    );

    let mut env = TestEnv::new_desktop_with_folders(vec![Some(install_dir.clone())]).await;
    let data = ImportServerData {
        install_path: "__select__".to_string(),
        name: "Chosen Name".to_string(),
        query_port: None,
        launch_args: None,
        workshop_dir: Some(String::new()),
    };
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_import_server(&services, data, &mut ctx)
        .await
        .unwrap();

    let messages = env.drain();
    let d = &messages
        .iter()
        .find(|m| m["type"] == "import_server")
        .unwrap()["data"];
    assert_eq!(d["install_path"], install);
    assert_eq!(d["name"], "Chosen Name");
    assert_eq!(d["game_port"], 9931);
}

#[test]
fn reassign_import_ports_leaves_free_ports_unchanged() {
    let allocated: std::collections::HashSet<u16> = [8211u16].into_iter().collect();
    let ((game, query, rest), notes) = reassign_import_ports(9000, 9001, 9002, &allocated);
    assert_eq!((game, query, rest), (9000, 9001, 9002));
    assert!(notes.is_empty());
}
