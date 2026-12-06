use super::*;

#[tokio::test]
async fn stop_docker_server_emits_progress_then_status_update() {
    let mut env = TestEnv::new().await;
    let record = ps_db::servers::create_server(&*env.app.driver, docker_new_server("alpha"))
        .await
        .unwrap();
    env.docker.statuses.lock().unwrap().insert(
        "alpha".to_string(),
        serde_json::json!({"State": {"Status": "running", "Running": true, "StartedAt": "x"}}),
    );
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_stop_server(
        &services,
        ServerIdData {
            server_id: record.id,
        },
        &mut ctx,
    )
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
            "server_creation_progress", // Stopping server "..."...
            "server_creation_progress", // Stopping Docker container...
            "server_creation_progress", // "" clear
            "server_status_update",
        ]
    );
    assert_eq!(
        messages[0]["data"]["message"],
        format!("Stopping server \"{}\"...", record.name)
    );
    assert_eq!(
        messages[1]["data"]["message"],
        "Stopping Docker container..."
    );
    assert_eq!(messages[3]["data"]["success"], true);
    assert_eq!(messages[3]["data"]["status"]["running"], false);
}

async fn spawn_players_stub() -> u16 {
    use axum::routing::get;
    let router = axum::Router::new().route(
        "/v1/api/players",
        get(|| async { axum::Json(serde_json::json!({"players": [{"name": "one"}]})) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    port
}

#[tokio::test]
async fn server_api_call_proxies_and_emits_server_api_response() {
    let mut env = TestEnv::new().await;
    let stub_port = spawn_players_stub().await;
    let mut new_server = docker_new_server("api");
    new_server.rest_api_port = stub_port as i64;
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_server_api_call(
        &services,
        ServerApiCallData {
            server_id: record.id,
            endpoint: "players".to_string(),
            method: "GET".to_string(),
            payload: None,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "server_api_response");
    assert_eq!(messages[0]["data"]["server_id"], record.id);
    assert_eq!(messages[0]["data"]["endpoint"], "players");
    assert_eq!(messages[0]["data"]["result"]["status_code"], 200);
    assert_eq!(
        messages[0]["data"]["result"]["data"]["players"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn server_api_call_failure_emits_api_call_failed() {
    let mut env = TestEnv::new().await;
    let mut new_server = docker_new_server("dead-api");
    new_server.rest_api_port = 1; // nothing listens here
    let record = ps_db::servers::create_server(&*env.app.driver, new_server)
        .await
        .unwrap();
    let services = env.services.clone();
    let mut ctx = env.ctx();
    handle_server_api_call(
        &services,
        ServerApiCallData {
            server_id: record.id,
            endpoint: "info".to_string(),
            method: "GET".to_string(),
            payload: None,
        },
        &mut ctx,
    )
    .await
    .unwrap();
    let messages = env.drain();
    assert_eq!(messages[0]["type"], "error");
    assert!(messages[0]["data"]["message"]
        .as_str()
        .unwrap()
        .starts_with("API call failed: "));
}
