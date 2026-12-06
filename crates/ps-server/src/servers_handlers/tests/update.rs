use super::*;

#[tokio::test]
async fn update_server_recreates_docker_container_when_identity_changes() {
    let mut env = TestEnv::new().await;
    let new_server = scratch_docker_server(&env, "alpha");
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let mut updates = serde_json::Map::new();
    updates.insert("server_name".to_string(), serde_json::json!("Renamed"));
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_update_server(
        &services,
        &library,
        UpdateServerData {
            server_id: record.id,
            updates,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "update_server");
    assert_eq!(messages[0]["data"]["server_name"], "Renamed");
    assert!(messages[0]["data"].get("player_count").is_none()); // update has no counts
    let calls = env.docker.calls.lock().unwrap().clone();
    assert!(calls.contains(&"stop:alpha".to_string()));
    assert!(calls.contains(&"remove_container:alpha".to_string()));
    assert!(!calls.contains(&"remove_volume:ps-alpha-data".to_string()));
    assert!(calls.contains(&"create_and_start:alpha".to_string()));
}

#[tokio::test]
async fn update_server_without_relevant_keys_skips_recreation() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    let mut updates = serde_json::Map::new();
    updates.insert("name".to_string(), serde_json::json!("Display Only"));
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_update_server(
        &services,
        &library,
        UpdateServerData {
            server_id: record.id,
            updates,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let calls = env.docker.calls.lock().unwrap().clone();
    assert!(!calls
        .iter()
        .any(|call| call.starts_with("create_and_start")));
}

#[tokio::test]
async fn update_unknown_server_emits_not_found() {
    let mut env = TestEnv::new().await;
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_update_server(
        &services,
        &library,
        UpdateServerData {
            server_id: 42,
            updates: serde_json::Map::new(),
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "error");
    assert_eq!(messages[0]["data"]["message"], "Server not found");
}
