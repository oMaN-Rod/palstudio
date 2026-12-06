use super::*;

#[tokio::test]
async fn create_docker_server_emits_progress_then_create_server() {
    let mut env = TestEnv::new().await;
    let data: CreateServerData = serde_json::from_value(serde_json::json!({
        "name": "My Server",
        "container_name": "alpha"
    }))
    .unwrap();
    assert_eq!(data.image_name, "omanrod/psp-palworld-server");
    assert_eq!(data.server_type, "docker");
    assert_eq!(data.game_port, 8211);
    assert_eq!(data.query_port, 27015);
    assert_eq!(data.rest_api_port, 8212);
    assert_eq!(data.server_name, "PalStudio Palworld Server");
    assert_eq!(data.admin_password, "admin");
    assert_eq!(data.max_players, 16);

    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_create_server(&services, data, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    let types: Vec<&str> = messages
        .iter()
        .map(|message| message["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        vec![
            "server_creation_progress", // Validating server configuration...
            "server_creation_progress", // Pulling Docker image ...
            "server_creation_progress", // Container started successfully
            "server_creation_progress", // "" (clear)
            "create_server",
        ]
    );
    assert_eq!(
        messages[0]["data"],
        serde_json::json!({"message": "Validating server configuration..."})
    );
    assert_eq!(
        messages[1]["data"],
        serde_json::json!({"message": "Pulling Docker image omanrod/psp-palworld-server..."})
    );
    assert_eq!(messages[3]["data"], serde_json::json!({"message": ""}));
    let created = &messages[4]["data"];
    assert_eq!(created["container_name"], "alpha");
    assert_eq!(created["data_volume_name"], "ps-alpha-data");
    assert_eq!(created["status"]["running"], true); // mock create starts it
    assert_eq!(created["player_count"], 0);
    assert!(created.get("total_players").is_none()); // create has no total_players
    let listed = ps_db::servers::list_servers(&*env.app.driver)
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    // Host mount dirs are under <cwd>/servers/alpha
    assert!(listed[0].saves_path.ends_with(&format!(
        "servers{0}alpha{0}saves",
        std::path::MAIN_SEPARATOR
    )));
}

#[tokio::test]
async fn create_server_rejects_allocated_ports() {
    let mut env = TestEnv::new().await;
    ps_db::servers::create_server(&*env.app.driver, docker_new_server("first"))
        .await
        .unwrap();
    let data: CreateServerData = serde_json::from_value(serde_json::json!({
        "name": "Second",
        "container_name": "second"
    }))
    .unwrap();
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_create_server(&services, data, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "error");
    assert_eq!(
        messages[0]["data"],
        serde_json::json!({"message": "Port 8211 is already allocated to another server"})
    );
}

#[tokio::test]
async fn create_native_server_without_install_path_errors() {
    let mut env = TestEnv::new().await;
    let data: CreateServerData = serde_json::from_value(serde_json::json!({
        "name": "Native",
        "container_name": "native1",
        "server_type": "native"
    }))
    .unwrap();
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_create_server(&services, data, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "error");
    assert_eq!(
        messages[0]["data"],
        serde_json::json!({"message": "Install path is required for native servers"})
    );
}
