use super::*;

use serde_json::Value;

#[tokio::test]
async fn list_servers_returns_empty_list() {
    let mut env = TestEnv::new().await;
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_list_servers(&services, &library, serde_json::Value::Null, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "list_servers");
    assert_eq!(messages[0]["data"], serde_json::json!({"servers": []}));
}

#[tokio::test]
async fn list_servers_includes_status_and_counts() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({"State": {"Status": "exited", "Running": false, "StartedAt": null}}),
    );
    let services = env.services.clone();
    let library = LibraryPaths::new(env._scratch.path());
    let mut ctx = env.ctx();
    handle_list_servers(&services, &library, serde_json::Value::Null, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    let servers = messages[0]["data"]["servers"].as_array().unwrap();
    assert_eq!(servers.len(), 1);
    let entry = &servers[0];
    assert_eq!(entry["id"], record.id);
    assert_eq!(entry["container_name"], "alpha");
    assert_eq!(entry["status"]["status"], "exited");
    assert_eq!(entry["total_players"], 0);
    assert_eq!(entry["player_count"], 0);
    assert_eq!(entry["version"], Value::Null);
    assert_eq!(entry["latest_version"], Value::Null);
    assert_eq!(entry["env_vars"], serde_json::json!({}));
    assert!(entry["created_at"].as_str().unwrap().contains('T'));
}

#[tokio::test]
async fn get_server_unknown_id_emits_business_error() {
    let mut env = TestEnv::new().await;
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_get_server(&services, ServerIdData { server_id: 999 }, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["type"], "error");
    assert_eq!(
        messages[0]["data"],
        serde_json::json!({"message": "Server not found"})
    );
}

#[tokio::test]
async fn get_server_reports_whether_a_relocation_is_pending() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({"State": {"Status": "exited", "Running": false, "StartedAt": null}}),
    );
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_get_server(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    assert_eq!(env.drain()[0]["data"]["relocation_pending"], false);

    set_pending_relocation(&env, record.id).await;
    let mut ctx = env.ctx();
    handle_get_server(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    assert_eq!(env.drain()[0]["data"]["relocation_pending"], true);
}

#[tokio::test]
async fn get_server_counts_players_from_saves_dir() {
    let mut env = TestEnv::new().await;
    // Build a saves tree: saves/SaveGames/0/WORLD/Players/{a.sav, b.sav, b_dps.sav}
    let saves_root = env._scratch.path().join("saves");
    let players_dir = saves_root
        .join("SaveGames")
        .join("0")
        .join("WORLDID")
        .join("Players");
    std::fs::create_dir_all(&players_dir).unwrap();
    std::fs::write(players_dir.join("a.sav"), b"x").unwrap();
    std::fs::write(players_dir.join("b.sav"), b"x").unwrap();
    std::fs::write(players_dir.join("b_dps.sav"), b"x").unwrap();
    let mut new_server = docker_new_server("beta");
    new_server.saves_path = saves_root.to_string_lossy().to_string();
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_get_server(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "get_server");
    assert_eq!(messages[0]["data"]["total_players"], 2); // _dps excluded
    assert_eq!(messages[0]["data"]["status"]["status"], "not_found");
    assert_eq!(messages[0]["data"]["player_count"], 0);
}

#[tokio::test]
async fn detect_workshop_dir_emits_workshop_dir_string() {
    let mut env = TestEnv::new().await;
    let mut ctx = env.ctx();
    handle_detect_workshop_dir(serde_json::Value::Null, &mut ctx)
        .await
        .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "detect_workshop_dir");
    assert!(messages[0]["data"]["workshop_dir"].is_string());
}

#[tokio::test]
async fn get_server_stats_returns_null_for_stopped_docker_server() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("gamma"))
        .await
        .unwrap();
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_get_server_stats(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "get_server_stats");
    assert_eq!(
        messages[0]["data"],
        serde_json::json!({"server_id": record.id, "stats": null})
    );
}
